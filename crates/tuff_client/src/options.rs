use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameOptions {
    pub master_volume: f32,
    pub fov_deg: f32,
    pub mouse_sensitivity: f32,
    pub render_distance: i32,
    pub vsync: bool,
}

impl Default for GameOptions {
    fn default() -> Self {
        Self {
            master_volume: 1.0,
            fov_deg: 70.0,
            mouse_sensitivity: 0.15,
            render_distance: 8,
            vsync: true,
        }
    }
}

pub fn load_options(path: &Path) -> GameOptions {
    if let Ok(raw) = std::fs::read_to_string(path)
        && let Ok(opts) = serde_json::from_str::<GameOptions>(&raw)
    {
        return opts;
    }
    GameOptions::default()
}

pub fn save_options(path: &Path, opts: &GameOptions) {
    if let Ok(json) = serde_json::to_string_pretty(opts) {
        let _ = std::fs::write(path, json);
    }
}
