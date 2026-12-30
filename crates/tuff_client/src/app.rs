use std::collections::{HashMap, HashSet};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};
use tuff_assets::{BlockAtlas, CoreAssets, ResourcePackEntry, RgbaTexture, SoundLibrary, list_resource_packs};
use tuff_auth::AuthError;
use tuff_auth::assets_downloader::{DownloadProgress, assets_ready, ensure_1_8_9_assets};
use tuff_auth::microsoft::{
    AccountSession, DeviceCodePrompt, download_texture_png, load_account,
    login_via_browser_localhost, poll_device_code, random_offline_name, refresh_microsoft_session,
    save_account, start_device_code,
};
use tuff_auth::paths::TuffPaths;
use tuff_math::physics::PlayerPhysics;
use tuff_protocol::connection::{
    MinecraftConnection, ServerPingInfo, login_to_server, ping_server,
};
use tuff_protocol::packets::{encode_chat_message, encode_held_item_change};
use tuff_render::TuffRenderer;
use tuff_world::chunk::World;
use tuff_world::player_state::ClientState;
use tuff_world::server_list::{ServerEntry, load_servers, parse_host_port, save_servers};
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, ElementState, MouseButton, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, KeyCode, NamedKey, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

use crate::audio::SoundEngine;
use crate::game_loop::{handle_left_click_in_game, handle_right_click_in_game, tick_in_game};
use crate::options::{GameOptions, load_options, save_options};
use crate::screens::{Rect, multiplayer_layout, options_layout, render_screen, title_layout, ui_scale};

pub enum BgEvent {
    DownloadProgress(DownloadProgress),
    DownloadFinished(Result<(), String>),
    DeviceCodeReady(DeviceCodePrompt),
    AuthFinished(Result<AccountSession, String>),
    SkinLoaded(Option<RgbaTexture>, Option<RgbaTexture>),
    ServerPinged(usize, Result<ServerPingInfo, String>),
    ServerConnected(Result<MinecraftConnection, String>),
}

#[derive(PartialEq, Eq)]
pub enum ScreenState {
    Downloading,
    Title,
    Multiplayer,
    ResourcePacks,
    Options,
    InGame,
}

pub struct TuffApp {
    pub paths: TuffPaths,
    pub window: Option<Arc<Window>>,
    pub renderer: Option<TuffRenderer>,
    pub screen: ScreenState,
    pub account: AccountSession,
    pub core_assets: Option<CoreAssets>,
    pub block_atlas: Option<BlockAtlas>,
    pub sound_library: Option<SoundLibrary>,
    pub sound_engine: SoundEngine,
    pub options: GameOptions,

    rx: mpsc::Receiver<BgEvent>,
    tx: mpsc::Sender<BgEvent>,

    pub download_stage: String,
    pub download_ratio: f32,
    pub download_error: Option<String>,

    pub cursor_pos: [f32; 2],
    pub dragging_skin: bool,
    pub last_drag_x: f32,
    pub body_yaw: f32,
    pub start_time: Instant,

    pub editing_name: bool,
    pub name_buffer: String,
    pub auth_status: Option<String>,
    pub device_prompt: Option<DeviceCodePrompt>,
    pub auth_in_progress: bool,

    pub available_packs: Vec<ResourcePackEntry>,
    pub active_pack: Option<usize>,

    pub servers: Vec<ServerEntry>,
    pub server_pings: HashMap<usize, Result<ServerPingInfo, String>>,
    pub selected_server: Option<usize>,
    pub direct_addr: String,
    pub editing_direct_addr: bool,
    pub mp_status: Option<String>,

    pub conn: Option<MinecraftConnection>,
    pub world: World,
    pub client_state: ClientState,
    pub physics: PlayerPhysics,
    pub last_tick_time: Instant,
    pub tick_accum: Duration,
    pub pressed_keys: HashSet<KeyCode>,
    pub has_spawned: bool,
    pub chat_open: bool,
    pub chat_buffer: String,
}

impl TuffApp {
    pub fn new(paths: TuffPaths) -> Self {
        let (tx, rx) = mpsc::channel();
        let account = load_account(&paths.accounts_file);
        let name_buffer = account.username().to_string();
        let needs_download = !assets_ready(&paths);
        let servers = load_servers(&paths.root.join("servers.json"));
        let available_packs = list_resource_packs(&paths.resourcepacks_dir);
        let options = load_options(&paths.options_file);

        let app = Self {
            paths,
            window: None,
            renderer: None,
            screen: if needs_download {
                ScreenState::Downloading
            } else {
                ScreenState::Title
            },
            account,
            core_assets: None,
            block_atlas: None,
            sound_library: None,
            sound_engine: SoundEngine::new(),
            options,
            rx,
            tx,
            download_stage: "Checking 1.8.9 assets...".to_string(),
            download_ratio: 0.0,
            download_error: None,
            cursor_pos: [640.0, 360.0],
            dragging_skin: false,
            last_drag_x: 0.0,
            body_yaw: 0.25,
            start_time: Instant::now(),
            editing_name: false,
            name_buffer,
            auth_status: None,
            device_prompt: None,
            auth_in_progress: false,
            available_packs,
            active_pack: None,
            servers,
            server_pings: HashMap::new(),
            selected_server: Some(0),
            direct_addr: "127.0.0.1:25565".to_string(),
            editing_direct_addr: false,
            mp_status: None,
            conn: None,
            world: World::new(),
            client_state: ClientState::default(),
            physics: PlayerPhysics::default(),
            last_tick_time: Instant::now(),
            tick_accum: Duration::ZERO,
            pressed_keys: HashSet::new(),
            has_spawned: false,
            chat_open: false,
            chat_buffer: String::new(),
        };

        if needs_download {
            app.spawn_asset_download();
        }
        app.spawn_initial_account_refresh();
        app
    }

    fn spawn_asset_download(&self) {
        let paths = self.paths.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let res = ensure_1_8_9_assets(&paths, |p| {
                let _ = tx.send(BgEvent::DownloadProgress(p));
            });
            let _ = tx.send(BgEvent::DownloadFinished(res.map_err(|e| e.to_string())));
        });
    }

    fn spawn_initial_account_refresh(&self) {
        if let AccountSession::Microsoft {
            refresh_token,
            skin_url,
            cape_url,
            ..
        } = &self.account
        {
            let refresh = refresh_token.clone();
            let fallback_skin = skin_url.clone();
            let fallback_cape = cape_url.clone();
            let tx = self.tx.clone();
            std::thread::spawn(move || match refresh_microsoft_session(&refresh) {
                Ok(session) => {
                    fetch_and_send_skin(&tx, &session);
                    let _ = tx.send(BgEvent::AuthFinished(Ok(session)));
                }
                Err(_) => {
                    let skin = fallback_skin
                        .as_deref()
                        .and_then(|u| download_texture_png(u).ok())
                        .and_then(|b| RgbaTexture::from_png_bytes(&b).ok());
                    let cape = fallback_cape
                        .as_deref()
                        .and_then(|u| download_texture_png(u).ok())
                        .and_then(|b| RgbaTexture::from_png_bytes(&b).ok());
                    let _ = tx.send(BgEvent::SkinLoaded(skin, cape));
                }
            });
        }
    }

    fn spawn_microsoft_login(&mut self) {
        if self.auth_in_progress {
            return;
        }
        self.auth_in_progress = true;
        self.auth_status = Some("Requesting Microsoft device code...".to_string());
        self.device_prompt = None;

        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let prompt = match start_device_code() {
                Ok(p) => p,
                Err(_) => {
                    match login_via_browser_localhost() {
                        Ok(session) => {
                            fetch_and_send_skin(&tx, &session);
                            let _ = tx.send(BgEvent::AuthFinished(Ok(session)));
                        }
                        Err(e) => {
                            let _ = tx.send(BgEvent::AuthFinished(Err(e.to_string())));
                        }
                    }
                    return;
                }
            };

            let _ = tx.send(BgEvent::DeviceCodeReady(prompt.clone()));
            let interval = Duration::from_secs(prompt.interval_secs);

            loop {
                std::thread::sleep(interval);
                match poll_device_code(&prompt) {
                    Ok(session) => {
                        fetch_and_send_skin(&tx, &session);
                        let _ = tx.send(BgEvent::AuthFinished(Ok(session)));
                        break;
                    }
                    Err(AuthError::OAuthPending) => continue,
                    Err(AuthError::ClientIdRestricted) => {
                        match login_via_browser_localhost() {
                            Ok(session) => {
                                fetch_and_send_skin(&tx, &session);
                                let _ = tx.send(BgEvent::AuthFinished(Ok(session)));
                            }
                            Err(e) => {
                                let _ = tx.send(BgEvent::AuthFinished(Err(e.to_string())));
                            }
                        }
                        break;
                    }
                    Err(e) => {
                        let _ = tx.send(BgEvent::AuthFinished(Err(e.to_string())));
                        break;
                    }
                }
            }
        });
    }

    fn ping_all_servers(&mut self) {
        self.server_pings.clear();
        for (idx, srv) in self.servers.iter().enumerate() {
            let (host, port) = parse_host_port(&srv.address);
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(BgEvent::ServerPinged(idx, ping_server(&host, port)));
            });
        }
    }

    fn connect_to_address(&mut self, addr: &str) {
        let (host, port) = parse_host_port(addr);
        self.mp_status = Some(format!("Connecting to {host}:{port}..."));
        let username = self.account.username().to_string();
        let online_auth = match &self.account {
            AccountSession::Microsoft { uuid, access_token, .. } => {
                Some((uuid.clone(), access_token.clone()))
            }
            AccountSession::Offline { .. } => None,
        };
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let auth_ref = online_auth.as_ref().map(|(u, t)| (u.as_str(), t.as_str()));
            let _ = tx.send(BgEvent::ServerConnected(login_to_server(
                &host, port, &username, auth_ref,
            )));
        });
    }

    fn set_cursor_locked(&self, locked: bool) {
        if let Some(w) = &self.window {
            if locked {
                let _ = w
                    .set_cursor_grab(CursorGrabMode::Locked)
                    .or_else(|_| w.set_cursor_grab(CursorGrabMode::Confined));
                w.set_cursor_visible(false);
            } else {
                let _ = w.set_cursor_grab(CursorGrabMode::None);
                w.set_cursor_visible(true);
            }
        }
    }

    pub fn disconnect_to_multiplayer(&mut self, msg: Option<String>) {
        self.conn = None;
        self.world.clear();
        self.client_state.reset();
        if let Some(r) = &mut self.renderer {
            r.clear_world_meshes();
        }
        self.has_spawned = false;
        self.chat_open = false;
        self.pressed_keys.clear();
        self.set_cursor_locked(false);
        self.mp_status = msg;
        self.screen = ScreenState::Multiplayer;
    }

    fn rebuild_atlas_for_active_pack(&mut self) {
        let pack_path = self
            .active_pack
            .and_then(|idx| self.available_packs.get(idx))
            .map(|e| e.path.as_path());
        if let Ok(atlas) = BlockAtlas::build_with_pack(&self.paths.client_jar, pack_path) {
            if let Some(renderer) = &mut self.renderer {
                renderer.load_block_atlas(&atlas);
            }
            self.block_atlas = Some(atlas);
        }
    }

    fn load_jar_assets_if_needed(&mut self) {
        if self.core_assets.is_some() {
            return;
        }
        match CoreAssets::load_from_jar(&self.paths.client_jar) {
            Ok(assets) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.load_core_assets(&assets);
                }
                self.core_assets = Some(assets);
                self.rebuild_atlas_for_active_pack();
                self.sound_library = Some(SoundLibrary::load(
                    &self.paths.asset_index_file,
                    &self.paths.assets_objects_dir,
                ));
                self.screen = ScreenState::Title;
            }
            Err(e) => self.download_error = Some(e),
        }
    }

    fn process_bg_events(&mut self) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                BgEvent::DownloadProgress(p) => {
                    self.download_stage = p.stage;
                    self.download_ratio = if p.total == 0 {
                        0.0
                    } else {
                        p.completed as f32 / p.total as f32
                    };
                }
                BgEvent::DownloadFinished(Ok(())) => self.load_jar_assets_if_needed(),
                BgEvent::DownloadFinished(Err(e)) => self.download_error = Some(e),
                BgEvent::DeviceCodeReady(prompt) => {
                    self.auth_status = Some(format!(
                        "Go to {} and enter: {}",
                        prompt.verification_uri, prompt.user_code
                    ));
                    self.device_prompt = Some(prompt);
                }
                BgEvent::AuthFinished(Ok(session)) => {
                    self.auth_in_progress = false;
                    self.device_prompt = None;
                    self.auth_status = None;
                    self.name_buffer = session.username().to_string();
                    let _ = save_account(&self.paths.accounts_file, &session);
                    self.account = session;
                }
                BgEvent::AuthFinished(Err(e)) => {
                    self.auth_in_progress = false;
                    self.device_prompt = None;
                    self.auth_status = Some(format!("Login failed: {e}"));
                }
                BgEvent::SkinLoaded(skin, cape) => {
                    if let Some(renderer) = &mut self.renderer {
                        if let Some(s) = skin {
                            renderer.set_skin_texture(&s);
                        }
                        renderer.set_cape_texture(cape.as_ref());
                    }
                }
                BgEvent::ServerPinged(idx, res) => {
                    self.server_pings.insert(idx, res);
                }
                BgEvent::ServerConnected(Ok(conn)) => {
                    self.world.clear();
                    self.client_state.reset();
                    if let Some(r) = &mut self.renderer {
                        r.clear_world_meshes();
                    }
                    self.physics = PlayerPhysics::default();
                    self.has_spawned = false;
                    self.chat_open = false;
                    self.conn = Some(conn);
                    self.mp_status = None;
                    self.last_tick_time = Instant::now();
                    self.tick_accum = Duration::ZERO;
                    self.screen = ScreenState::InGame;
                    self.set_cursor_locked(true);
                }
                BgEvent::ServerConnected(Err(e)) => self.mp_status = Some(e),
            }
        }
    }

    fn commit_offline_name(&mut self) {
        let trimmed = self.name_buffer.trim();
        let final_name = if trimmed.is_empty() {
            random_offline_name()
        } else {
            trimmed.chars().take(16).collect()
        };
        self.name_buffer = final_name.clone();
        self.account = AccountSession::Offline { username: final_name };
        let _ = save_account(&self.paths.accounts_file, &self.account);
        self.editing_name = false;
        if let (Some(renderer), Some(assets)) = (&mut self.renderer, &self.core_assets) {
            renderer.set_skin_texture(&assets.steve_skin);
            renderer.set_cape_texture(None);
        }
    }

    fn handle_left_click(&mut self, event_loop: &ActiveEventLoop) {
        let Some(renderer) = &self.renderer else {
            return;
        };
        let (w, h) = renderer.size();
        let (wf, hf) = (w as f32, h as f32);
        let [mx, my] = self.cursor_pos;

        match self.screen {
            ScreenState::Title => {
                let layout = title_layout(wf, hf);
                if layout.name_tab.contains(mx, my) {
                    self.editing_name = true;
                    self.name_buffer = self.account.username().to_string();
                    return;
                }
                if self.editing_name {
                    self.commit_offline_name();
                }
                if layout.skin_box.contains(mx, my) {
                    self.dragging_skin = true;
                    self.last_drag_x = mx;
                } else if layout.auth_btn.contains(mx, my) {
                    if self.account.is_microsoft() {
                        self.account = AccountSession::Offline { username: random_offline_name() };
                        self.name_buffer = self.account.username().to_string();
                        let _ = save_account(&self.paths.accounts_file, &self.account);
                        if let (Some(r), Some(a)) = (&mut self.renderer, &self.core_assets) {
                            r.set_skin_texture(&a.steve_skin);
                            r.set_cape_texture(None);
                        }
                    } else {
                        self.spawn_microsoft_login();
                    }
                } else if layout.multiplayer.contains(mx, my) {
                    self.screen = ScreenState::Multiplayer;
                    self.ping_all_servers();
                } else if layout.resource_packs.contains(mx, my) {
                    self.available_packs = list_resource_packs(&self.paths.resourcepacks_dir);
                    self.screen = ScreenState::ResourcePacks;
                } else if layout.options.contains(mx, my) {
                    self.screen = ScreenState::Options;
                } else if layout.quit.contains(mx, my) {
                    event_loop.exit();
                }
            }
            ScreenState::Multiplayer => {
                let s = ui_scale(wf, hf);
                let list_w = (580.0 * s).min(wf - 32.0 * s);
                let mp = multiplayer_layout(wf, hf);
                self.editing_direct_addr = false;
                let mut y = 82.0 * s;
                for idx in 0..self.servers.len() {
                    let row = Rect { x: mp.list_x, y, w: list_w, h: 60.0 * s };
                    if row.contains(mx, my) {
                        self.selected_server = Some(idx);
                        return;
                    }
                    y += 68.0 * s;
                }
                if mp.addr_box.contains(mx, my) {
                    self.editing_direct_addr = true;
                } else if mp.direct_btn.contains(mx, my) {
                    let addr = self.direct_addr.clone();
                    self.connect_to_address(&addr);
                } else if mp.join_btn.contains(mx, my) {
                    if let Some(idx) = self.selected_server
                        && let Some(srv) = self.servers.get(idx)
                    {
                        let addr = srv.address.clone();
                        self.connect_to_address(&addr);
                    }
                } else if mp.refresh_btn.contains(mx, my) {
                    self.ping_all_servers();
                } else if mp.back_btn.contains(mx, my) {
                    self.screen = ScreenState::Title;
                }
            }
            ScreenState::ResourcePacks => {
                let s = ui_scale(wf, hf);
                let list_w = (460.0 * s).min(wf - 32.0 * s);
                let list_x = (wf - list_w) * 0.5;
                let mut y = 86.0 * s;
                if (Rect { x: list_x, y, w: list_w, h: 40.0 * s }).contains(mx, my) {
                    self.active_pack = None;
                    self.rebuild_atlas_for_active_pack();
                    return;
                }
                y += 48.0 * s;
                for idx in 0..self.available_packs.len() {
                    if (Rect { x: list_x, y, w: list_w, h: 40.0 * s }).contains(mx, my) {
                        self.active_pack = Some(idx);
                        self.rebuild_atlas_for_active_pack();
                        return;
                    }
                    y += 48.0 * s;
                }
                if (Rect { x: wf * 0.5 - 100.0 * s, y: hf - 72.0 * s, w: 200.0 * s, h: 30.0 * s }).contains(mx, my) {
                    self.screen = ScreenState::Title;
                }
            }
            ScreenState::Options => {
                let ol = options_layout(wf, hf);
                if ol.vol_down.contains(mx, my) {
                    self.options.master_volume = (self.options.master_volume - 0.1).max(0.0);
                    save_options(&self.paths.options_file, &self.options);
                } else if ol.vol_up.contains(mx, my) {
                    self.options.master_volume = (self.options.master_volume + 0.1).min(1.0);
                    save_options(&self.paths.options_file, &self.options);
                } else if ol.fov_down.contains(mx, my) {
                    self.options.fov_deg = (self.options.fov_deg - 5.0).max(60.0);
                    save_options(&self.paths.options_file, &self.options);
                } else if ol.fov_up.contains(mx, my) {
                    self.options.fov_deg = (self.options.fov_deg + 5.0).min(110.0);
                    save_options(&self.paths.options_file, &self.options);
                } else if ol.sens_down.contains(mx, my) {
                    self.options.mouse_sensitivity = (self.options.mouse_sensitivity - 0.02).max(0.05);
                    save_options(&self.paths.options_file, &self.options);
                } else if ol.sens_up.contains(mx, my) {
                    self.options.mouse_sensitivity = (self.options.mouse_sensitivity + 0.02).min(0.50);
                    save_options(&self.paths.options_file, &self.options);
                } else if ol.rd_down.contains(mx, my) {
                    self.options.render_distance = (self.options.render_distance - 2).max(4);
                    save_options(&self.paths.options_file, &self.options);
                } else if ol.rd_up.contains(mx, my) {
                    self.options.render_distance = (self.options.render_distance + 2).min(16);
                    save_options(&self.paths.options_file, &self.options);
                } else if ol.vsync_btn.contains(mx, my) {
                    self.options.vsync = !self.options.vsync;
                    if let Some(r) = &mut self.renderer {
                        r.set_vsync(self.options.vsync);
                    }
                    save_options(&self.paths.options_file, &self.options);
                } else if ol.done_btn.contains(mx, my) {
                    self.screen = ScreenState::Title;
                }
            }
            ScreenState::Downloading => {}
            ScreenState::InGame => handle_left_click_in_game(self),
        }
    }
}

fn fetch_and_send_skin(tx: &mpsc::Sender<BgEvent>, session: &AccountSession) {
    if let AccountSession::Microsoft { skin_url, cape_url, .. } = session {
        let skin = skin_url
            .as_deref()
            .and_then(|u| download_texture_png(u).ok())
            .and_then(|b| RgbaTexture::from_png_bytes(&b).ok());
        let cape = cape_url
            .as_deref()
            .and_then(|u| download_texture_png(u).ok())
            .and_then(|b| RgbaTexture::from_png_bytes(&b).ok());
        let _ = tx.send(BgEvent::SkinLoaded(skin, cape));
    }
}

impl ApplicationHandler for TuffApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            let attrs = Window::default_attributes()
                .with_title("tuff — Minecraft 1.8.9")
                .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 720.0));
            let window = Arc::new(event_loop.create_window(attrs).expect("Failed to create window"));
            let mut renderer = TuffRenderer::new(Arc::clone(&window)).expect("Failed to initialize wgpu");
            renderer.set_vsync(self.options.vsync);
            if self.screen == ScreenState::Title {
                if let Ok(assets) = CoreAssets::load_from_jar(&self.paths.client_jar) {
                    renderer.load_core_assets(&assets);
                    self.core_assets = Some(assets);
                }
                if let Ok(atlas) = BlockAtlas::build_from_jar(&self.paths.client_jar) {
                    renderer.load_block_atlas(&atlas);
                    self.block_atlas = Some(atlas);
                }
                self.sound_library = Some(SoundLibrary::load(
                    &self.paths.asset_index_file,
                    &self.paths.assets_objects_dir,
                ));
            }
            self.window = Some(window);
            self.renderer = Some(renderer);
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: winit::event::DeviceId,
        event: DeviceEvent,
    ) {
        if self.screen == ScreenState::InGame
            && !self.chat_open
            && let DeviceEvent::MouseMotion { delta: (dx, dy) } = event
        {
            let sens = self.options.mouse_sensitivity;
            self.physics.yaw += dx as f32 * sens;
            self.physics.pitch = (self.physics.pitch + dy as f32 * sens).clamp(-90.0, 90.0);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                let _ = save_servers(&self.paths.root.join("servers.json"), &self.servers);
                event_loop.exit();
            }
            WindowEvent::Resized(new_size) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.resize(new_size.width, new_size.height);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let (px, py) = (position.x as f32, position.y as f32);
                if self.dragging_skin {
                    self.body_yaw += (px - self.last_drag_x) * 0.015;
                    self.last_drag_x = px;
                }
                self.cursor_pos = [px, py];
            }
            WindowEvent::MouseInput { state, button, .. } => match button {
                MouseButton::Left => {
                    if state == ElementState::Released {
                        self.dragging_skin = false;
                    } else {
                        self.handle_left_click(event_loop);
                    }
                }
                MouseButton::Right if state == ElementState::Pressed && self.screen == ScreenState::InGame => {
                    handle_right_click_in_game(self);
                }
                _ => {}
            },
            WindowEvent::KeyboardInput { event, .. } => {
                if self.editing_name && event.state == ElementState::Pressed {
                    match event.logical_key {
                        Key::Named(NamedKey::Enter) => self.commit_offline_name(),
                        Key::Named(NamedKey::Escape) => {
                            self.editing_name = false;
                            self.name_buffer = self.account.username().to_string();
                        }
                        Key::Named(NamedKey::Backspace) => {
                            self.name_buffer.pop();
                        }
                        Key::Character(txt) => {
                            for ch in txt.chars() {
                                if (ch.is_ascii_alphanumeric() || ch == '_') && self.name_buffer.len() < 16 {
                                    self.name_buffer.push(ch);
                                }
                            }
                        }
                        _ => {}
                    }
                    return;
                }
                if self.editing_direct_addr && event.state == ElementState::Pressed {
                    match event.logical_key {
                        Key::Named(NamedKey::Enter) => {
                            self.editing_direct_addr = false;
                            let addr = self.direct_addr.clone();
                            self.connect_to_address(&addr);
                        }
                        Key::Named(NamedKey::Escape) => self.editing_direct_addr = false,
                        Key::Named(NamedKey::Backspace) => {
                            self.direct_addr.pop();
                        }
                        Key::Character(txt) => {
                            for ch in txt.chars() {
                                if ch.is_ascii_graphic() && self.direct_addr.len() < 64 {
                                    self.direct_addr.push(ch);
                                }
                            }
                        }
                        _ => {}
                    }
                    return;
                }
                if self.screen == ScreenState::InGame {
                    if self.chat_open && event.state == ElementState::Pressed {
                        match event.logical_key {
                            Key::Named(NamedKey::Enter) => {
                                let msg = self.chat_buffer.trim().to_string();
                                self.chat_buffer.clear();
                                self.chat_open = false;
                                if !msg.is_empty()
                                    && let Some(conn) = &mut self.conn
                                {
                                    let (cid, cp) = encode_chat_message(&msg);
                                    let _ = conn.send_packet(cid, &cp);
                                }
                            }
                            Key::Named(NamedKey::Escape) => {
                                self.chat_open = false;
                                self.chat_buffer.clear();
                            }
                            Key::Named(NamedKey::Backspace) => {
                                self.chat_buffer.pop();
                            }
                            Key::Character(txt) => {
                                for ch in txt.chars() {
                                    if !ch.is_control() && self.chat_buffer.len() < 100 {
                                        self.chat_buffer.push(ch);
                                    }
                                }
                            }
                            _ => {}
                        }
                        return;
                    }
                    if let PhysicalKey::Code(code) = event.physical_key {
                        if event.state == ElementState::Pressed {
                            match code {
                                KeyCode::Escape => self.disconnect_to_multiplayer(None),
                                KeyCode::KeyT => {
                                    self.chat_open = true;
                                    self.chat_buffer.clear();
                                }
                                KeyCode::Slash => {
                                    self.chat_open = true;
                                    self.chat_buffer = "/".to_string();
                                }
                                KeyCode::Digit1
                                | KeyCode::Digit2
                                | KeyCode::Digit3
                                | KeyCode::Digit4
                                | KeyCode::Digit5
                                | KeyCode::Digit6
                                | KeyCode::Digit7
                                | KeyCode::Digit8
                                | KeyCode::Digit9 => {
                                    let slot = match code {
                                        KeyCode::Digit1 => 0,
                                        KeyCode::Digit2 => 1,
                                        KeyCode::Digit3 => 2,
                                        KeyCode::Digit4 => 3,
                                        KeyCode::Digit5 => 4,
                                        KeyCode::Digit6 => 5,
                                        KeyCode::Digit7 => 6,
                                        KeyCode::Digit8 => 7,
                                        _ => 8,
                                    };
                                    self.client_state.held_slot = slot;
                                    if let Some(conn) = &mut self.conn {
                                        let (hid, hp) = encode_held_item_change(slot as i16);
                                        let _ = conn.send_packet(hid, &hp);
                                    }
                                }
                                _ => {
                                    self.pressed_keys.insert(code);
                                }
                            }
                        } else {
                            self.pressed_keys.remove(&code);
                        }
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                self.process_bg_events();
                if self.screen == ScreenState::Title
                    && self.renderer.as_ref().is_some_and(|r| !r.has_core_assets())
                {
                    self.load_jar_assets_if_needed();
                }
                if self.screen == ScreenState::InGame {
                    tick_in_game(self);
                }
                if let (Some(renderer), Some(atlas)) = (&mut self.renderer, &self.block_atlas)
                    && self.screen == ScreenState::InGame
                {
                    renderer.rebuild_dirty_chunks(&mut self.world, atlas, 4);
                }
                render_screen(self);
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }
}
