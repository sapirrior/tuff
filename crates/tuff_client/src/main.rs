use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};
use tuff_assets::{CoreAssets, RgbaTexture};
use tuff_auth::AuthError;
use tuff_auth::assets_downloader::{DownloadProgress, assets_ready, ensure_1_8_9_assets};
use tuff_auth::microsoft::{
    AccountSession, DeviceCodePrompt, download_texture_png, load_account,
    login_via_browser_localhost, poll_device_code, random_offline_name, refresh_microsoft_session,
    save_account, start_device_code,
};
use tuff_auth::paths::{TuffPaths, tuff_data_dir};
use tuff_render::TuffRenderer;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

enum BgEvent {
    DownloadProgress(DownloadProgress),
    DownloadFinished(Result<(), String>),
    DeviceCodeReady(DeviceCodePrompt),
    AuthFinished(Result<AccountSession, String>),
    SkinLoaded(Option<RgbaTexture>, Option<RgbaTexture>),
}

#[derive(PartialEq, Eq)]
enum ScreenState {
    Downloading,
    Title,
    SubPlaceholder(&'static str),
}

struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Rect {
    fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

struct TuffApp {
    paths: TuffPaths,
    window: Option<Arc<Window>>,
    renderer: Option<TuffRenderer>,
    screen: ScreenState,
    account: AccountSession,
    core_assets: Option<CoreAssets>,

    rx: mpsc::Receiver<BgEvent>,
    tx: mpsc::Sender<BgEvent>,

    download_stage: String,
    download_ratio: f32,
    download_error: Option<String>,

    cursor_pos: [f32; 2],
    dragging_skin: bool,
    last_drag_x: f32,
    body_yaw: f32,
    start_time: Instant,

    editing_name: bool,
    name_buffer: String,
    auth_status: Option<String>,
    device_prompt: Option<DeviceCodePrompt>,
    auth_in_progress: bool,
}

impl TuffApp {
    fn new(paths: TuffPaths) -> Self {
        let (tx, rx) = mpsc::channel();
        let account = load_account(&paths.accounts_file);
        let name_buffer = account.username().to_string();
        let needs_download = !assets_ready(&paths);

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
            match res {
                Ok(()) => {
                    let _ = tx.send(BgEvent::DownloadFinished(Ok(())));
                }
                Err(e) => {
                    let _ = tx.send(BgEvent::DownloadFinished(Err(e.to_string())));
                }
            }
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
            std::thread::spawn(move || {
                match refresh_microsoft_session(&refresh) {
                    Ok(session) => {
                        if let AccountSession::Microsoft {
                            skin_url, cape_url, ..
                        } = &session
                        {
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
                    // Fallback directly to system browser OAuth if device code fails.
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
                        // Automatic fallback to browser + localhost callback.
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
                self.screen = ScreenState::Title;
            }
            Err(e) => {
                self.download_error = Some(e);
            }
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
                BgEvent::DownloadFinished(Ok(())) => {
                    self.load_jar_assets_if_needed();
                }
                BgEvent::DownloadFinished(Err(e)) => {
                    self.download_error = Some(e);
                }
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
            }
        }
    }

    fn ui_layout(w: f32, h: f32) -> UiLayout {
        let menu_cx = w * 0.36;
        let btn_w = 240.0;
        let btn_h = 28.0;
        let start_y = h * 0.42;
        let gap = 36.0;

        let panel_w = 240.0;
        let panel_x = w * 0.78 - panel_w * 0.5;
        let panel_y = h * 0.16;
        let panel_h = h * 0.72;

        UiLayout {
            multiplayer: Rect {
                x: menu_cx - btn_w * 0.5,
                y: start_y,
                w: btn_w,
                h: btn_h,
            },
            resource_packs: Rect {
                x: menu_cx - btn_w * 0.5,
                y: start_y + gap,
                w: btn_w,
                h: btn_h,
            },
            options: Rect {
                x: menu_cx - btn_w * 0.5,
                y: start_y + gap * 2.0,
                w: 116.0,
                h: btn_h,
            },
            quit: Rect {
                x: menu_cx + 4.0,
                y: start_y + gap * 2.0,
                w: 116.0,
                h: btn_h,
            },
            name_tab: Rect {
                x: panel_x + 16.0,
                y: panel_y + 16.0,
                w: panel_w - 32.0,
                h: 28.0,
            },
            skin_box: Rect {
                x: panel_x + 16.0,
                y: panel_y + 52.0,
                w: panel_w - 32.0,
                h: panel_h - 110.0,
            },
            auth_btn: Rect {
                x: panel_x + 16.0,
                y: panel_y + panel_h - 44.0,
                w: panel_w - 32.0,
                h: 28.0,
            },
            panel: Rect {
                x: panel_x,
                y: panel_y,
                w: panel_w,
                h: panel_h,
            },
            menu_cx,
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
        self.account = AccountSession::Offline {
            username: final_name,
        };
        let _ = save_account(&self.paths.accounts_file, &self.account);
        self.editing_name = false;
        if let (Some(renderer), Some(assets)) = (&mut self.renderer, &self.core_assets) {
            renderer.set_skin_texture(&assets.steve_skin);
            renderer.set_cape_texture(None);
        }
    }

    fn render(&mut self, event_loop: &ActiveEventLoop) {
        self.process_bg_events();
        if self.screen == ScreenState::Title
            && self
                .renderer
                .as_ref()
                .is_some_and(|r| !r.has_core_assets())
        {
            self.load_jar_assets_if_needed();
        }

        let Some(renderer) = self.renderer.as_ref() else {
            return;
        };
        let (w, h) = renderer.size();
        let (wf, hf) = (w as f32, h as f32);
        let layout = Self::ui_layout(wf, hf);
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        let [mx, my] = self.cursor_pos;
        let idle_time = self.start_time.elapsed().as_secs_f32();

        renderer.begin_frame();

        match self.screen {
            ScreenState::Downloading => {
                let bar_w = (wf * 0.55).min(520.0);
                let bar_h = 22.0;
                let bx = (wf - bar_w) * 0.5;
                let by = hf * 0.52;
                renderer.draw_rect(bx - 2.0, by - 2.0, bar_w + 4.0, bar_h + 4.0, [0.15, 0.15, 0.18, 1.0]);
                renderer.draw_rect(bx, by, bar_w * self.download_ratio.clamp(0.0, 1.0), bar_h, [0.28, 0.72, 0.34, 1.0]);
                if let Some(err) = &self.download_error {
                    let _ = err;
                }
                let _ = renderer.render_frame(
                    [0.08, 0.09, 0.11, 1.0],
                    None,
                    false,
                    0.0,
                    0.0,
                    0.0,
                    idle_time,
                );
            }
            ScreenState::Title => {
                // Subtle gradient backdrop
                renderer.draw_rect(0.0, 0.0, wf, hf, [0.14, 0.18, 0.25, 1.0]);
                renderer.draw_minecraft_logo(layout.menu_cx, hf * 0.14, 1.15);

                renderer.draw_vanilla_button(
                    layout.multiplayer.x,
                    layout.multiplayer.y,
                    layout.multiplayer.w,
                    layout.multiplayer.h,
                    "Multiplayer",
                    layout.multiplayer.contains(mx, my),
                    false,
                );
                renderer.draw_vanilla_button(
                    layout.resource_packs.x,
                    layout.resource_packs.y,
                    layout.resource_packs.w,
                    layout.resource_packs.h,
                    "Resource Packs",
                    layout.resource_packs.contains(mx, my),
                    false,
                );
                renderer.draw_vanilla_button(
                    layout.options.x,
                    layout.options.y,
                    layout.options.w,
                    layout.options.h,
                    "Options...",
                    layout.options.contains(mx, my),
                    false,
                );
                renderer.draw_vanilla_button(
                    layout.quit.x,
                    layout.quit.y,
                    layout.quit.w,
                    layout.quit.h,
                    "Quit Game",
                    layout.quit.contains(mx, my),
                    false,
                );

                // Profile Panel (right side)
                renderer.draw_rect(
                    layout.panel.x,
                    layout.panel.y,
                    layout.panel.w,
                    layout.panel.h,
                    [0.06, 0.07, 0.09, 0.72],
                );

                // Name Tab above skin
                let name_hovered = layout.name_tab.contains(mx, my);
                renderer.draw_rect(
                    layout.name_tab.x,
                    layout.name_tab.y,
                    layout.name_tab.w,
                    layout.name_tab.h,
                    if self.editing_name {
                        [0.18, 0.24, 0.34, 0.95]
                    } else if name_hovered {
                        [0.16, 0.18, 0.22, 0.9]
                    } else {
                        [0.11, 0.12, 0.15, 0.9]
                    },
                );
                let name_label = if self.editing_name {
                    format!("{}_", self.name_buffer)
                } else if self.account.is_microsoft() {
                    format!("{} (MS)", self.account.username())
                } else {
                    format!("{} (Offline)", self.account.username())
                };
                let tw = renderer.measure_text(&name_label, 1.3);
                renderer.draw_text(
                    &name_label,
                    layout.name_tab.x + (layout.name_tab.w - tw) * 0.5,
                    layout.name_tab.y + 9.0,
                    1.3,
                    [1.0, 1.0, 1.0, 1.0],
                );

                // Login / Logout button below skin
                let auth_label = if self.auth_in_progress {
                    "Logging in..."
                } else if self.account.is_microsoft() {
                    "Logout"
                } else {
                    "Microsoft Login"
                };
                renderer.draw_vanilla_button(
                    layout.auth_btn.x,
                    layout.auth_btn.y,
                    layout.auth_btn.w,
                    layout.auth_btn.h,
                    auth_label,
                    layout.auth_btn.contains(mx, my),
                    self.auth_in_progress,
                );

                if let Some(status) = &self.auth_status {
                    renderer.draw_text(
                        status,
                        layout.panel.x,
                        layout.panel.y + layout.panel.h + 10.0,
                        1.1,
                        [0.95, 0.85, 0.45, 1.0],
                    );
                }

                renderer.draw_text(
                    "Minecraft 1.8.9 (tuff)",
                    8.0,
                    hf - 18.0,
                    1.2,
                    [0.85, 0.85, 0.85, 1.0],
                );

                let skin_cx = layout.skin_box.x + layout.skin_box.w * 0.5;
                let skin_cy = layout.skin_box.y + layout.skin_box.h * 0.35;
                let head_yaw = ((mx - skin_cx) / (wf * 0.5)).clamp(-0.8, 0.8);
                let head_pitch = ((my - skin_cy) / (hf * 0.5)).clamp(-0.5, 0.5);
                let is_slim = matches!(self.account, AccountSession::Microsoft { is_slim: true, .. });

                let _ = renderer.render_frame(
                    [0.14, 0.18, 0.25, 1.0],
                    Some([
                        layout.skin_box.x,
                        layout.skin_box.y,
                        layout.skin_box.w,
                        layout.skin_box.h,
                    ]),
                    is_slim,
                    self.body_yaw,
                    head_yaw,
                    head_pitch,
                    idle_time,
                );
            }
            ScreenState::SubPlaceholder(title) => {
                renderer.draw_rect(0.0, 0.0, wf, hf, [0.10, 0.12, 0.16, 1.0]);
                let tw = renderer.measure_text(title, 2.0);
                renderer.draw_text(title, (wf - tw) * 0.5, hf * 0.25, 2.0, [1.0, 1.0, 1.0, 1.0]);
                let back = Rect {
                    x: wf * 0.5 - 100.0,
                    y: hf * 0.72,
                    w: 200.0,
                    h: 28.0,
                };
                renderer.draw_vanilla_button(
                    back.x,
                    back.y,
                    back.w,
                    back.h,
                    "Back",
                    back.contains(mx, my),
                    false,
                );
                let _ = renderer.render_frame(
                    [0.10, 0.12, 0.16, 1.0],
                    None,
                    false,
                    0.0,
                    0.0,
                    0.0,
                    idle_time,
                );
            }
        }
        let _ = event_loop;
    }
}

fn fetch_and_send_skin(tx: &mpsc::Sender<BgEvent>, session: &AccountSession) {
    if let AccountSession::Microsoft {
        skin_url, cape_url, ..
    } = session
    {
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

struct UiLayout {
    multiplayer: Rect,
    resource_packs: Rect,
    options: Rect,
    quit: Rect,
    name_tab: Rect,
    skin_box: Rect,
    auth_btn: Rect,
    panel: Rect,
    menu_cx: f32,
}

impl ApplicationHandler for TuffApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            let attrs = Window::default_attributes()
                .with_title("tuff — Minecraft 1.8.9")
                .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 720.0));
            let window = Arc::new(
                event_loop
                    .create_window(attrs)
                    .expect("Failed to create window"),
            );
            let mut renderer =
                TuffRenderer::new(Arc::clone(&window)).expect("Failed to initialize wgpu");
            if self.screen == ScreenState::Title {
                if let Ok(assets) = CoreAssets::load_from_jar(&self.paths.client_jar) {
                    renderer.load_core_assets(&assets);
                    self.core_assets = Some(assets);
                }
            }
            self.window = Some(window);
            self.renderer = Some(renderer);
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(new_size) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.resize(new_size.width, new_size.height);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let px = position.x as f32;
                let py = position.y as f32;
                if self.dragging_skin {
                    self.body_yaw += (px - self.last_drag_x) * 0.015;
                    self.last_drag_x = px;
                }
                self.cursor_pos = [px, py];
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let [mx, my] = self.cursor_pos;
                if state == ElementState::Released {
                    self.dragging_skin = false;
                    return;
                }
                let Some(renderer) = &self.renderer else {
                    return;
                };
                let (w, h) = renderer.size();
                let (wf, hf) = (w as f32, h as f32);

                match self.screen {
                    ScreenState::Title => {
                        let layout = Self::ui_layout(wf, hf);
                        if layout.name_tab.contains(mx, my) {
                            self.editing_name = true;
                            self.name_buffer = self.account.username().to_string();
                        } else {
                            if self.editing_name {
                                self.commit_offline_name();
                            }
                            if layout.skin_box.contains(mx, my) {
                                self.dragging_skin = true;
                                self.last_drag_x = mx;
                            } else if layout.auth_btn.contains(mx, my) {
                                if self.account.is_microsoft() {
                                    self.account = AccountSession::Offline {
                                        username: random_offline_name(),
                                    };
                                    self.name_buffer = self.account.username().to_string();
                                    let _ = save_account(&self.paths.accounts_file, &self.account);
                                    if let (Some(r), Some(a)) =
                                        (&mut self.renderer, &self.core_assets)
                                    {
                                        r.set_skin_texture(&a.steve_skin);
                                        r.set_cape_texture(None);
                                    }
                                } else {
                                    self.spawn_microsoft_login();
                                }
                            } else if layout.multiplayer.contains(mx, my) {
                                self.screen = ScreenState::SubPlaceholder("Multiplayer (Milestone 2)");
                            } else if layout.resource_packs.contains(mx, my) {
                                self.screen =
                                    ScreenState::SubPlaceholder("Resource Packs (Milestone 3)");
                            } else if layout.options.contains(mx, my) {
                                self.screen = ScreenState::SubPlaceholder("Options (Milestone 3)");
                            } else if layout.quit.contains(mx, my) {
                                event_loop.exit();
                            }
                        }
                    }
                    ScreenState::SubPlaceholder(_) => {
                        let back = Rect {
                            x: wf * 0.5 - 100.0,
                            y: hf * 0.72,
                            w: 200.0,
                            h: 28.0,
                        };
                        if back.contains(mx, my) {
                            self.screen = ScreenState::Title;
                        }
                    }
                    ScreenState::Downloading => {}
                }
            }
            WindowEvent::KeyboardInput { event, .. } if self.editing_name => {
                if event.state == ElementState::Pressed {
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
                                if (ch.is_ascii_alphanumeric() || ch == '_')
                                    && self.name_buffer.len() < 16
                                {
                                    self.name_buffer.push(ch);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                self.render(event_loop);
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

fn main() {
    let data_dir = tuff_data_dir();
    let paths = TuffPaths::from_root(&data_dir).expect("Failed to initialize tuff data directory");

    let event_loop = EventLoop::new().expect("Failed to create winit event loop");
    event_loop.set_control_flow(ControlFlow::Poll);

    let mut app = TuffApp::new(paths);
    event_loop.run_app(&mut app).expect("Event loop error");
}
