use tuff_auth::microsoft::AccountSession;
use tuff_math::Vec3;
use tuff_render::{RemotePlayerDraw, TuffRenderer};
use tuff_world::player_state::strip_mc_codes;
use winit::keyboard::KeyCode;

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

pub fn ui_scale(wf: f32, hf: f32) -> f32 {
    (wf / 1280.0).min(hf / 720.0).clamp(0.55, 1.8)
}

pub fn title_layout(w: f32, h: f32) -> TitleLayout {
    let s = ui_scale(w, h);
    let menu_cx = w * 0.36;
    let btn_w = 240.0 * s;
    let btn_h = 28.0 * s;
    let start_y = h * 0.42;
    let gap = 36.0 * s;
    let half_w = (btn_w - 8.0 * s) * 0.5;

    let panel_w = 240.0 * s;
    let panel_x = w * 0.78 - panel_w * 0.5;
    let panel_y = h * 0.16;
    let panel_h = h * 0.72;
    let pad = 16.0 * s;

    TitleLayout {
        multiplayer: Rect { x: menu_cx - btn_w * 0.5, y: start_y, w: btn_w, h: btn_h },
        resource_packs: Rect { x: menu_cx - btn_w * 0.5, y: start_y + gap, w: btn_w, h: btn_h },
        options: Rect { x: menu_cx - btn_w * 0.5, y: start_y + gap * 2.0, w: half_w, h: btn_h },
        quit: Rect { x: menu_cx + 4.0 * s, y: start_y + gap * 2.0, w: half_w, h: btn_h },
        name_tab: Rect { x: panel_x + pad, y: panel_y + pad, w: panel_w - pad * 2.0, h: 28.0 * s },
        skin_box: Rect { x: panel_x + pad, y: panel_y + 52.0 * s, w: panel_w - pad * 2.0, h: panel_h - 110.0 * s },
        auth_btn: Rect { x: panel_x + pad, y: panel_y + panel_h - 44.0 * s, w: panel_w - pad * 2.0, h: 28.0 * s },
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
    let s = ui_scale(wf, hf);
    let list_w = (520.0 * s).min(wf - 32.0);
    let list_x = (wf - list_w) * 0.5;
    let btn_h = 28.0 * s;
    let direct_w = 120.0 * s;
    let third_w = (list_w - 20.0 * s) / 3.0;
    MultiplayerLayout {
        list_x,
        addr_box: Rect { x: list_x, y: hf - 128.0 * s, w: list_w - direct_w - 10.0 * s, h: btn_h },
        direct_btn: Rect { x: list_x + list_w - direct_w, y: hf - 128.0 * s, w: direct_w, h: btn_h },
        join_btn: Rect { x: list_x, y: hf - 84.0 * s, w: third_w, h: btn_h },
        refresh_btn: Rect { x: list_x + third_w + 10.0 * s, y: hf - 84.0 * s, w: third_w, h: btn_h },
        back_btn: Rect { x: list_x + (third_w + 10.0 * s) * 2.0, y: hf - 84.0 * s, w: third_w, h: btn_h },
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
        ScreenState::ResourcePacks => render_resource_packs(app, wf, hf, mx, my, idle_time),
        ScreenState::Options => render_options(app, wf, hf, mx, my, idle_time),
        ScreenState::InGame => render_in_game(app, wf, hf),
    }
}

pub struct OptionsLayout {
    pub vol_down: Rect,
    pub vol_up: Rect,
    pub fov_down: Rect,
    pub fov_up: Rect,
    pub sens_down: Rect,
    pub sens_up: Rect,
    pub rd_down: Rect,
    pub rd_up: Rect,
    pub vsync_btn: Rect,
    pub done_btn: Rect,
}

pub fn options_layout(wf: f32, hf: f32) -> OptionsLayout {
    let cx = wf * 0.5;
    let row_x = cx - 180.0;
    let y0 = 92.0;
    let step = 42.0;
    OptionsLayout {
        vol_down: Rect { x: row_x + 250.0, y: y0, w: 40.0, h: 28.0 },
        vol_up: Rect { x: row_x + 300.0, y: y0, w: 40.0, h: 28.0 },
        fov_down: Rect { x: row_x + 250.0, y: y0 + step, w: 40.0, h: 28.0 },
        fov_up: Rect { x: row_x + 300.0, y: y0 + step, w: 40.0, h: 28.0 },
        sens_down: Rect { x: row_x + 250.0, y: y0 + step * 2.0, w: 40.0, h: 28.0 },
        sens_up: Rect { x: row_x + 300.0, y: y0 + step * 2.0, w: 40.0, h: 28.0 },
        rd_down: Rect { x: row_x + 250.0, y: y0 + step * 3.0, w: 40.0, h: 28.0 },
        rd_up: Rect { x: row_x + 300.0, y: y0 + step * 3.0, w: 40.0, h: 28.0 },
        vsync_btn: Rect { x: row_x, y: y0 + step * 4.0, w: 340.0, h: 28.0 },
        done_btn: Rect { x: cx - 100.0, y: hf - 72.0, w: 200.0, h: 28.0 },
    }
}

fn render_options(app: &mut TuffApp, wf: f32, hf: f32, mx: f32, my: f32, idle_time: f32) {
    let renderer = app.renderer.as_mut().unwrap();
    let ol = options_layout(wf, hf);
    renderer.draw_gradient_rect(0.0, 0.0, wf, hf, [0.07, 0.09, 0.14, 1.0], [0.13, 0.17, 0.24, 1.0]);
    let title = "Options";
    let tw = renderer.measure_text(title, 2.0);
    renderer.draw_text(title, (wf - tw) * 0.5, 28.0, 2.0, [1.0; 4]);

    let row_x = wf * 0.5 - 180.0;
    let labels = [
        (format!("Master Volume: {}%", (app.options.master_volume * 100.0).round() as i32), ol.vol_down.y),
        (format!("FOV: {:.0}", app.options.fov_deg), ol.fov_down.y),
        (format!("Sensitivity: {:.2}", app.options.mouse_sensitivity), ol.sens_down.y),
        (format!("Render Distance: {} chunks", app.options.render_distance), ol.rd_down.y),
    ];
    for (text, y) in labels {
        renderer.draw_text(&text, row_x, y + 8.0, 1.3, [1.0; 4]);
    }
    for (down, up) in [
        (&ol.vol_down, &ol.vol_up),
        (&ol.fov_down, &ol.fov_up),
        (&ol.sens_down, &ol.sens_up),
        (&ol.rd_down, &ol.rd_up),
    ] {
        renderer.draw_vanilla_button(down.x, down.y, down.w, down.h, "-", down.contains(mx, my), false);
        renderer.draw_vanilla_button(up.x, up.y, up.w, up.h, "+", up.contains(mx, my), false);
    }

    let vsync_txt = if app.options.vsync { "VSync: ON" } else { "VSync: OFF" };
    renderer.draw_vanilla_button(ol.vsync_btn.x, ol.vsync_btn.y, ol.vsync_btn.w, ol.vsync_btn.h, vsync_txt, ol.vsync_btn.contains(mx, my), false);
    renderer.draw_vanilla_button(ol.done_btn.x, ol.done_btn.y, ol.done_btn.w, ol.done_btn.h, "Done", ol.done_btn.contains(mx, my), false);
    let _ = renderer.render_frame([0.09, 0.11, 0.15, 1.0], None, false, 0.0, 0.0, 0.0, idle_time);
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
    let s = ui_scale(wf, hf);
    let layout = title_layout(wf, hf);

    // Modern layered slate-indigo gradient backdrop
    renderer.draw_gradient_rect(0.0, 0.0, wf, hf, [0.07, 0.09, 0.14, 1.0], [0.13, 0.17, 0.24, 1.0]);
    renderer.draw_rect(0.0, 0.0, wf, 3.0 * s, [0.32, 0.62, 0.96, 0.85]);
    renderer.draw_minecraft_logo(layout.menu_cx, hf * 0.14, 1.15 * s);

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

    // Modern profile card
    renderer.draw_rect(layout.panel.x - 1.0, layout.panel.y - 1.0, layout.panel.w + 2.0, layout.panel.h + 2.0, [0.28, 0.36, 0.48, 0.45]);
    renderer.draw_gradient_rect(layout.panel.x, layout.panel.y, layout.panel.w, layout.panel.h, [0.09, 0.11, 0.16, 0.92], [0.06, 0.08, 0.11, 0.92]);

    let name_bg = if app.editing_name {
        [0.18, 0.28, 0.42, 0.95]
    } else if layout.name_tab.contains(mx, my) {
        [0.17, 0.21, 0.28, 0.95]
    } else {
        [0.12, 0.14, 0.19, 0.95]
    };
    renderer.draw_rect(layout.name_tab.x, layout.name_tab.y, layout.name_tab.w, layout.name_tab.h, name_bg);

    let name_label = if app.editing_name {
        format!("{}_", app.name_buffer)
    } else if app.account.is_microsoft() {
        format!("{} (MS)", app.account.username())
    } else {
        format!("{} (Offline)", app.account.username())
    };
    let text_scale = 1.25 * s;
    let tw = renderer.measure_text(&name_label, text_scale);
    renderer.draw_text(&name_label, layout.name_tab.x + (layout.name_tab.w - tw) * 0.5, layout.name_tab.y + 9.0 * s, text_scale, [1.0; 4]);

    let is_slim = matches!(app.account, AccountSession::Microsoft { is_slim: true, .. });
    renderer.draw_2d_skin(layout.skin_box.x, layout.skin_box.y, layout.skin_box.w, layout.skin_box.h, is_slim);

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
        renderer.draw_text(status, layout.panel.x, layout.panel.y + layout.panel.h + 10.0 * s, 1.1 * s, [0.95, 0.85, 0.45, 1.0]);
    }
    renderer.draw_text("Minecraft 1.8.9 (tuff)", 8.0 * s, hf - 18.0 * s, 1.2 * s, [0.85, 0.85, 0.85, 1.0]);

    let _ = renderer.render_frame([0.07, 0.09, 0.14, 1.0], None, false, 0.0, 0.0, 0.0, idle_time);
}

fn render_multiplayer(app: &mut TuffApp, wf: f32, hf: f32, mx: f32, my: f32, idle_time: f32) {
    let renderer = app.renderer.as_mut().unwrap();
    let s = ui_scale(wf, hf);
    let mp = multiplayer_layout(wf, hf);
    let list_w = (520.0 * s).min(wf - 32.0);

    renderer.draw_gradient_rect(0.0, 0.0, wf, hf, [0.07, 0.09, 0.14, 1.0], [0.13, 0.17, 0.24, 1.0]);
    let title = "Play Multiplayer";
    let tw = renderer.measure_text(title, 2.0 * s);
    renderer.draw_text(title, (wf - tw) * 0.5, 28.0 * s, 2.0 * s, [1.0; 4]);

    let mut y = 84.0 * s;
    for (idx, srv) in app.servers.iter().enumerate() {
        let row = Rect { x: mp.list_x, y, w: list_w, h: 52.0 * s };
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
        renderer.draw_text(&ping_txt, row.x + row.w - ptw - 12.0 * s, row.y + 18.0 * s, 1.2 * s, [0.65, 0.92, 0.65, 1.0]);
        y += 60.0 * s;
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

fn render_resource_packs(app: &mut TuffApp, wf: f32, hf: f32, mx: f32, my: f32, idle_time: f32) {
    let renderer = app.renderer.as_mut().unwrap();
    renderer.draw_gradient_rect(0.0, 0.0, wf, hf, [0.07, 0.09, 0.14, 1.0], [0.13, 0.17, 0.24, 1.0]);
    let title = "Select Resource Pack";
    let tw = renderer.measure_text(title, 2.0);
    renderer.draw_text(title, (wf - tw) * 0.5, 28.0, 2.0, [1.0; 4]);

    let list_x = wf * 0.5 - 220.0;
    let mut y = 84.0;
    let def_rect = Rect { x: list_x, y, w: 440.0, h: 36.0 };
    renderer.draw_rect(
        def_rect.x, def_rect.y, def_rect.w, def_rect.h,
        if app.active_pack.is_none() { [0.22, 0.34, 0.24, 0.95] } else { [0.14, 0.16, 0.20, 0.9] },
    );
    renderer.draw_text("Default (Minecraft 1.8.9)", def_rect.x + 12.0, def_rect.y + 11.0, 1.3, [1.0; 4]);
    y += 44.0;

    for (idx, pack) in app.available_packs.iter().enumerate() {
        let row = Rect { x: list_x, y, w: 440.0, h: 36.0 };
        let active = app.active_pack == Some(idx);
        renderer.draw_rect(
            row.x, row.y, row.w, row.h,
            if active { [0.22, 0.34, 0.24, 0.95] } else if row.contains(mx, my) { [0.17, 0.20, 0.26, 0.95] } else { [0.14, 0.16, 0.20, 0.9] },
        );
        renderer.draw_text(&pack.name, row.x + 12.0, row.y + 11.0, 1.3, [1.0; 4]);
        y += 44.0;
    }

    let back = Rect { x: wf * 0.5 - 100.0, y: hf - 72.0, w: 200.0, h: 28.0 };
    renderer.draw_vanilla_button(back.x, back.y, back.w, back.h, "Done", back.contains(mx, my), false);
    let _ = renderer.render_frame([0.09, 0.11, 0.15, 1.0], None, false, 0.0, 0.0, 0.0, idle_time);
}

fn render_in_game(app: &mut TuffApp, wf: f32, hf: f32) {
    let renderer = app.renderer.as_mut().unwrap();

    // Crosshair
    let cx = wf * 0.5;
    let cy = hf * 0.5;
    renderer.draw_rect(cx - 8.0, cy - 1.0, 16.0, 2.0, [1.0, 1.0, 1.0, 0.85]);
    renderer.draw_rect(cx - 1.0, cy - 8.0, 2.0, 16.0, [1.0, 1.0, 1.0, 0.85]);

    // Hotbar (9 slots) + Health & Food bars
    let hb_w = 270.0;
    let hb_x = (wf - hb_w) * 0.5;
    let hb_y = hf - 38.0;
    renderer.draw_rect(hb_x, hb_y, hb_w, 30.0, [0.05, 0.05, 0.07, 0.78]);
    let slot_w = hb_w / 9.0;
    for i in 0..9 {
        let sx = hb_x + i as f32 * slot_w;
        if i == app.client_state.held_slot {
            renderer.draw_rect(sx, hb_y, slot_w, 30.0, [0.85, 0.85, 0.90, 0.35]);
        }
        if let Some(item) = &app.client_state.inventory[36 + i] {
            let txt = format!("{}x{}", item.item_id, item.count);
            renderer.draw_text(&txt, sx + 3.0, hb_y + 10.0, 0.9, [1.0; 4]);
        }
    }
    let hp_txt = format!("HP: {:.0}/20   Food: {}/20", app.client_state.health, app.client_state.food);
    renderer.draw_text(&hp_txt, hb_x, hb_y - 16.0, 1.15, [0.95, 0.35, 0.35, 1.0]);

    // Chat log (bottom-left)
    let chat_start = app.client_state.chat_log.len().saturating_sub(8);
    let mut cy_chat = hf - 180.0;
    for line in &app.client_state.chat_log[chat_start..] {
        renderer.draw_rect(8.0, cy_chat - 2.0, (wf * 0.48).min(520.0), 16.0, [0.0, 0.0, 0.0, 0.45]);
        renderer.draw_text(line, 12.0, cy_chat, 1.1, [1.0; 4]);
        cy_chat += 16.0;
    }
    if app.chat_open {
        renderer.draw_rect(8.0, hf - 28.0, (wf * 0.55).min(560.0), 20.0, [0.0, 0.0, 0.0, 0.78]);
        let prompt = format!("> {}_", app.chat_buffer);
        renderer.draw_text(&prompt, 12.0, hf - 23.0, 1.2, [1.0; 4]);
    }

    // Scoreboard sidebar (right)
    if let Some(obj_name) = &app.client_state.scoreboard.sidebar_objective {
        let title = app
            .client_state
            .scoreboard
            .objectives
            .get(obj_name)
            .map(|s| strip_mc_codes(s))
            .unwrap_or_else(|| obj_name.clone());
        if let Some(scores) = app.client_state.scoreboard.scores.get(obj_name) {
            let mut rows: Vec<(&String, &i32)> = scores.iter().collect();
            rows.sort_by(|a, b| b.1.cmp(a.1));
            let sb_w = 190.0;
            let sb_x = wf - sb_w - 8.0;
            let sb_y = hf * 0.32;
            renderer.draw_rect(sb_x, sb_y, sb_w, 22.0 + rows.len().min(12) as f32 * 14.0, [0.0, 0.0, 0.0, 0.5]);
            renderer.draw_text(&title, sb_x + 6.0, sb_y + 4.0, 1.1, [1.0, 0.9, 0.4, 1.0]);
            for (i, (k, v)) in rows.into_iter().take(12).enumerate() {
                let line = format!("{} {}", strip_mc_codes(k), v);
                renderer.draw_text(&line, sb_x + 6.0, sb_y + 20.0 + i as f32 * 14.0, 1.0, [1.0; 4]);
            }
        }
    }

    // Tab list (hold Tab)
    if app.pressed_keys.contains(&KeyCode::Tab) && !app.client_state.tab_list.is_empty() {
        let count = app.client_state.tab_list.len().min(20);
        let tw = 260.0;
        let tx = (wf - tw) * 0.5;
        renderer.draw_rect(tx, 24.0, tw, 12.0 + count as f32 * 14.0, [0.0, 0.0, 0.0, 0.68]);
        for (i, entry) in app.client_state.tab_list.values().take(20).enumerate() {
            let line = format!("{}  {}ms", entry.name, entry.ping);
            renderer.draw_text(&line, tx + 8.0, 30.0 + i as f32 * 14.0, 1.05, [1.0; 4]);
        }
    }

    let coords = format!(
        "XYZ: {:.2} / {:.2} / {:.2}  Chunks: {}  Players: {}",
        app.physics.x, app.physics.y, app.physics.z,
        app.world.chunks.len(),
        app.client_state.remote_players.len()
    );
    renderer.draw_text(&coords, 8.0, 8.0, 1.2, [1.0; 4]);

    let pt = (app.tick_accum.as_secs_f32() / 0.05).clamp(0.0, 1.0) as f64;
    let cam_x = app.physics.prev_x + (app.physics.x - app.physics.prev_x) * pt;
    let cam_y = app.physics.prev_y + (app.physics.y - app.physics.prev_y) * pt + app.physics.eye_height();
    let cam_z = app.physics.prev_z + (app.physics.z - app.physics.prev_z) * pt;

    let remote_draws: Vec<RemotePlayerDraw> = app
        .client_state
        .remote_players
        .values()
        .map(|rp| RemotePlayerDraw {
            x: rp.x as f32,
            y: rp.y as f32,
            z: rp.z as f32,
            yaw: rp.yaw,
            pitch: rp.pitch,
        })
        .collect();

    let _ = renderer.render_world_frame(
        Vec3::new(cam_x as f32, cam_y as f32, cam_z as f32),
        app.physics.yaw,
        app.physics.pitch,
        app.options.fov_deg,
        app.options.render_distance,
        &remote_draws,
    );
}
