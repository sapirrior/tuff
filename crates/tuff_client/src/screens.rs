use tuff_auth::microsoft::AccountSession;
use tuff_math::Vec3;
use tuff_render::TuffRenderer;

use crate::app::{ScreenState, TuffApp};

pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

pub struct TitleLayout {
    pub multiplayer: Rect,
    pub resource_packs: Rect,
    pub options: Rect,
    pub quit: Rect,
    pub name_tab: Rect,
    pub skin_box: Rect,
    pub auth_btn: Rect,
    pub panel: Rect,
    pub menu_cx: f32,
}

pub fn title_layout(w: f32, h: f32) -> TitleLayout {
    let menu_cx = w * 0.36;
    let btn_w = 240.0;
    let btn_h = 28.0;
    let start_y = h * 0.42;
    let gap = 36.0;

    let panel_w = 240.0;
    let panel_x = w * 0.78 - panel_w * 0.5;
    let panel_y = h * 0.16;
    let panel_h = h * 0.72;

    TitleLayout {
        multiplayer: Rect { x: menu_cx - btn_w * 0.5, y: start_y, w: btn_w, h: btn_h },
        resource_packs: Rect { x: menu_cx - btn_w * 0.5, y: start_y + gap, w: btn_w, h: btn_h },
        options: Rect { x: menu_cx - btn_w * 0.5, y: start_y + gap * 2.0, w: 116.0, h: btn_h },
        quit: Rect { x: menu_cx + 4.0, y: start_y + gap * 2.0, w: 116.0, h: btn_h },
        name_tab: Rect { x: panel_x + 16.0, y: panel_y + 16.0, w: panel_w - 32.0, h: 28.0 },
        skin_box: Rect { x: panel_x + 16.0, y: panel_y + 52.0, w: panel_w - 32.0, h: panel_h - 110.0 },
        auth_btn: Rect { x: panel_x + 16.0, y: panel_y + panel_h - 44.0, w: panel_w - 32.0, h: 28.0 },
        panel: Rect { x: panel_x, y: panel_y, w: panel_w, h: panel_h },
        menu_cx,
    }
}

pub struct MultiplayerLayout {
    pub list_x: f32,
    pub addr_box: Rect,
    pub direct_btn: Rect,
    pub join_btn: Rect,
    pub refresh_btn: Rect,
    pub back_btn: Rect,
}

pub fn multiplayer_layout(wf: f32, hf: f32) -> MultiplayerLayout {
    let list_x = wf * 0.5 - 260.0;
    MultiplayerLayout {
        list_x,
        addr_box: Rect { x: list_x, y: hf - 128.0, w: 390.0, h: 28.0 },
        direct_btn: Rect { x: list_x + 400.0, y: hf - 128.0, w: 120.0, h: 28.0 },
        join_btn: Rect { x: list_x, y: hf - 84.0, w: 165.0, h: 28.0 },
        refresh_btn: Rect { x: list_x + 178.0, y: hf - 84.0, w: 165.0, h: 28.0 },
        back_btn: Rect { x: list_x + 356.0, y: hf - 84.0, w: 164.0, h: 28.0 },
    }
}

pub fn render_screen(app: &mut TuffApp) {
    let Some(renderer) = app.renderer.as_mut() else {
        return;
    };
    let (w, h) = renderer.size();
    let (wf, hf) = (w as f32, h as f32);
    let [mx, my] = app.cursor_pos;
    let idle_time = app.start_time.elapsed().as_secs_f32();

    renderer.begin_frame();

    match app.screen {
        ScreenState::Downloading => render_downloading(renderer, wf, hf, app.download_ratio, idle_time),
        ScreenState::Title => render_title(app, wf, hf, mx, my, idle_time),
        ScreenState::Multiplayer => render_multiplayer(app, wf, hf, mx, my, idle_time),
        ScreenState::InGame => render_in_game(app, wf, hf),
        ScreenState::SubPlaceholder(title) => {
            render_sub_placeholder(renderer, title, wf, hf, mx, my, idle_time);
        }
    }
}

fn render_downloading(renderer: &mut TuffRenderer, wf: f32, hf: f32, ratio: f32, idle_time: f32) {
    let bar_w = (wf * 0.55).min(520.0);
    let bar_h = 22.0;
    let bx = (wf - bar_w) * 0.5;
    let by = hf * 0.52;
    renderer.draw_rect(bx - 2.0, by - 2.0, bar_w + 4.0, bar_h + 4.0, [0.15, 0.15, 0.18, 1.0]);
    renderer.draw_rect(bx, by, bar_w * ratio.clamp(0.0, 1.0), bar_h, [0.28, 0.72, 0.34, 1.0]);
    let _ = renderer.render_frame([0.08, 0.09, 0.11, 1.0], None, false, 0.0, 0.0, 0.0, idle_time);
}

fn render_title(app: &mut TuffApp, wf: f32, hf: f32, mx: f32, my: f32, idle_time: f32) {
    let renderer = app.renderer.as_mut().unwrap();
    let layout = title_layout(wf, hf);

    renderer.draw_rect(0.0, 0.0, wf, hf, [0.14, 0.18, 0.25, 1.0]);
    renderer.draw_minecraft_logo(layout.menu_cx, hf * 0.14, 1.15);

    renderer.draw_vanilla_button(
        layout.multiplayer.x, layout.multiplayer.y, layout.multiplayer.w, layout.multiplayer.h,
        "Multiplayer", layout.multiplayer.contains(mx, my), false,
    );
    renderer.draw_vanilla_button(
        layout.resource_packs.x, layout.resource_packs.y, layout.resource_packs.w, layout.resource_packs.h,
        "Resource Packs", layout.resource_packs.contains(mx, my), false,
    );
    renderer.draw_vanilla_button(
        layout.options.x, layout.options.y, layout.options.w, layout.options.h,
        "Options...", layout.options.contains(mx, my), false,
    );
    renderer.draw_vanilla_button(
        layout.quit.x, layout.quit.y, layout.quit.w, layout.quit.h,
        "Quit Game", layout.quit.contains(mx, my), false,
    );

    renderer.draw_rect(layout.panel.x, layout.panel.y, layout.panel.w, layout.panel.h, [0.06, 0.07, 0.09, 0.72]);

    let name_bg = if app.editing_name {
        [0.18, 0.24, 0.34, 0.95]
    } else if layout.name_tab.contains(mx, my) {
        [0.16, 0.18, 0.22, 0.9]
    } else {
        [0.11, 0.12, 0.15, 0.9]
    };
    renderer.draw_rect(layout.name_tab.x, layout.name_tab.y, layout.name_tab.w, layout.name_tab.h, name_bg);

    let name_label = if app.editing_name {
        format!("{}_", app.name_buffer)
    } else if app.account.is_microsoft() {
        format!("{} (MS)", app.account.username())
    } else {
        format!("{} (Offline)", app.account.username())
    };
    let tw = renderer.measure_text(&name_label, 1.3);
    renderer.draw_text(&name_label, layout.name_tab.x + (layout.name_tab.w - tw) * 0.5, layout.name_tab.y + 9.0, 1.3, [1.0; 4]);

    let auth_label = if app.auth_in_progress {
        "Logging in..."
    } else if app.account.is_microsoft() {
        "Logout"
    } else {
        "Microsoft Login"
    };
    renderer.draw_vanilla_button(
        layout.auth_btn.x, layout.auth_btn.y, layout.auth_btn.w, layout.auth_btn.h,
        auth_label, layout.auth_btn.contains(mx, my), app.auth_in_progress,
    );

    if let Some(status) = &app.auth_status {
        renderer.draw_text(status, layout.panel.x, layout.panel.y + layout.panel.h + 10.0, 1.1, [0.95, 0.85, 0.45, 1.0]);
    }
    renderer.draw_text("Minecraft 1.8.9 (tuff)", 8.0, hf - 18.0, 1.2, [0.85, 0.85, 0.85, 1.0]);

    let skin_cx = layout.skin_box.x + layout.skin_box.w * 0.5;
    let skin_cy = layout.skin_box.y + layout.skin_box.h * 0.35;
    let head_yaw = ((mx - skin_cx) / (wf * 0.5)).clamp(-0.8, 0.8);
    let head_pitch = ((my - skin_cy) / (hf * 0.5)).clamp(-0.5, 0.5);
    let is_slim = matches!(app.account, AccountSession::Microsoft { is_slim: true, .. });

    let _ = renderer.render_frame(
        [0.14, 0.18, 0.25, 1.0],
        Some([layout.skin_box.x, layout.skin_box.y, layout.skin_box.w, layout.skin_box.h]),
        is_slim,
        app.body_yaw,
        head_yaw,
        head_pitch,
        idle_time,
    );
}

fn render_multiplayer(app: &mut TuffApp, wf: f32, hf: f32, mx: f32, my: f32, idle_time: f32) {
    let renderer = app.renderer.as_mut().unwrap();
    let mp = multiplayer_layout(wf, hf);

    renderer.draw_rect(0.0, 0.0, wf, hf, [0.09, 0.11, 0.15, 1.0]);
    let title = "Play Multiplayer";
    let tw = renderer.measure_text(title, 2.0);
    renderer.draw_text(title, (wf - tw) * 0.5, 28.0, 2.0, [1.0; 4]);

    let mut y = 84.0;
    for (idx, srv) in app.servers.iter().enumerate() {
        let row = Rect { x: mp.list_x, y, w: 520.0, h: 52.0 };
        let bg = if app.selected_server == Some(idx) {
            [0.20, 0.26, 0.36, 0.95]
        } else if row.contains(mx, my) {
            [0.15, 0.18, 0.24, 0.95]
        } else {
            [0.12, 0.14, 0.18, 0.9]
        };
        renderer.draw_rect(row.x, row.y, row.w, row.h, bg);
        renderer.draw_text(&srv.name, row.x + 12.0, row.y + 8.0, 1.4, [1.0; 4]);
        renderer.draw_text(&srv.address, row.x + 12.0, row.y + 28.0, 1.1, [0.68, 0.72, 0.78, 1.0]);

        let ping_txt = match app.server_pings.get(&idx) {
            Some(Ok(info)) => format!("{}/{}  {}ms", info.online_players, info.max_players, info.latency_ms),
            Some(Err(_)) => "Offline".to_string(),
            None => "Pinging...".to_string(),
        };
        let ptw = renderer.measure_text(&ping_txt, 1.2);
        renderer.draw_text(&ping_txt, row.x + row.w - ptw - 12.0, row.y + 18.0, 1.2, [0.65, 0.92, 0.65, 1.0]);
        y += 60.0;
    }

    let addr_bg = if app.editing_direct_addr { [0.18, 0.24, 0.34, 1.0] } else { [0.08, 0.09, 0.12, 1.0] };
    renderer.draw_rect(mp.addr_box.x, mp.addr_box.y, mp.addr_box.w, mp.addr_box.h, addr_bg);
    let addr_txt = if app.editing_direct_addr { format!("{}_", app.direct_addr) } else { app.direct_addr.clone() };
    renderer.draw_text(&addr_txt, mp.addr_box.x + 8.0, mp.addr_box.y + 9.0, 1.2, [1.0; 4]);

    renderer.draw_vanilla_button(mp.direct_btn.x, mp.direct_btn.y, mp.direct_btn.w, mp.direct_btn.h, "Direct Join", mp.direct_btn.contains(mx, my), false);
    renderer.draw_vanilla_button(mp.join_btn.x, mp.join_btn.y, mp.join_btn.w, mp.join_btn.h, "Join Server", mp.join_btn.contains(mx, my), app.selected_server.is_none());
    renderer.draw_vanilla_button(mp.refresh_btn.x, mp.refresh_btn.y, mp.refresh_btn.w, mp.refresh_btn.h, "Refresh", mp.refresh_btn.contains(mx, my), false);
    renderer.draw_vanilla_button(mp.back_btn.x, mp.back_btn.y, mp.back_btn.w, mp.back_btn.h, "Back", mp.back_btn.contains(mx, my), false);

    if let Some(status) = &app.mp_status {
        renderer.draw_text(status, mp.list_x, hf - 42.0, 1.2, [1.0, 0.78, 0.45, 1.0]);
    }
    let _ = renderer.render_frame([0.09, 0.11, 0.15, 1.0], None, false, 0.0, 0.0, 0.0, idle_time);
}

fn render_in_game(app: &mut TuffApp, wf: f32, hf: f32) {
    let renderer = app.renderer.as_mut().unwrap();
    let cx = wf * 0.5;
    let cy = hf * 0.5;
    renderer.draw_rect(cx - 8.0, cy - 1.0, 16.0, 2.0, [1.0, 1.0, 1.0, 0.85]);
    renderer.draw_rect(cx - 1.0, cy - 8.0, 2.0, 16.0, [1.0, 1.0, 1.0, 0.85]);

    let coords = format!(
        "XYZ: {:.2} / {:.2} / {:.2}  Chunks: {}",
        app.physics.x, app.physics.y, app.physics.z, app.world.chunks.len()
    );
    renderer.draw_text(&coords, 8.0, 8.0, 1.3, [1.0; 4]);

    let pt = (app.tick_accum.as_secs_f32() / 0.05).clamp(0.0, 1.0) as f64;
    let cam_x = app.physics.prev_x + (app.physics.x - app.physics.prev_x) * pt;
    let cam_y = app.physics.prev_y + (app.physics.y - app.physics.prev_y) * pt + app.physics.eye_height();
    let cam_z = app.physics.prev_z + (app.physics.z - app.physics.prev_z) * pt;

    let _ = renderer.render_world_frame(
        Vec3::new(cam_x as f32, cam_y as f32, cam_z as f32),
        app.physics.yaw,
        app.physics.pitch,
    );
}

fn render_sub_placeholder(
    renderer: &mut TuffRenderer,
    title: &str,
    wf: f32,
    hf: f32,
    mx: f32,
    my: f32,
    idle_time: f32,
) {
    renderer.draw_rect(0.0, 0.0, wf, hf, [0.10, 0.12, 0.16, 1.0]);
    let tw = renderer.measure_text(title, 2.0);
    renderer.draw_text(title, (wf - tw) * 0.5, hf * 0.25, 2.0, [1.0; 4]);
    let back = Rect { x: wf * 0.5 - 100.0, y: hf * 0.72, w: 200.0, h: 28.0 };
    renderer.draw_vanilla_button(back.x, back.y, back.w, back.h, "Back", back.contains(mx, my), false);
    let _ = renderer.render_frame([0.10, 0.12, 0.16, 1.0], None, false, 0.0, 0.0, 0.0, idle_time);
}
