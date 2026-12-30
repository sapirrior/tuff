use std::collections::HashMap;
use tuff_math::aabb::AxisAlignedBb;
use tuff_protocol::packets::{PlayerListAction, SlotItem};

#[derive(Debug, Clone)]
pub struct RemotePlayer {
    pub entity_id: i32,
    pub uuid: [u8; 16],
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub prev_x: f64,
    pub prev_y: f64,
    pub prev_z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub hurt_ticks: u8,
}

impl RemotePlayer {
    pub fn bounding_box(&self) -> AxisAlignedBb {
        AxisAlignedBb::from_player_pos(self.x, self.y, self.z)
    }
}

#[derive(Debug, Clone)]
pub struct TabEntry {
    pub uuid: [u8; 16],
    pub name: String,
    pub ping: i32,
}

#[derive(Debug, Default)]
pub struct ScoreboardState {
    pub sidebar_objective: Option<String>,
    pub objectives: HashMap<String, String>,
    pub scores: HashMap<String, HashMap<String, i32>>,
}

pub struct ClientState {
    pub local_entity_id: i32,
    pub health: f32,
    pub food: i32,
    pub held_slot: usize,
    pub inventory: Vec<Option<SlotItem>>,
    pub remote_players: HashMap<i32, RemotePlayer>,
    pub tab_list: HashMap<[u8; 16], TabEntry>,
    pub chat_log: Vec<String>,
    pub scoreboard: ScoreboardState,
}

impl Default for ClientState {
    fn default() -> Self {
        Self {
            local_entity_id: 0,
            health: 20.0,
            food: 20,
            held_slot: 0,
            inventory: vec![None; 45],
            remote_players: HashMap::new(),
            tab_list: HashMap::new(),
            chat_log: Vec::new(),
            scoreboard: ScoreboardState::default(),
        }
    }
}

impl ClientState {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn push_chat_json(&mut self, json_str: &str) {
        let plain = extract_chat_plain(json_str);
        if !plain.is_empty() {
            self.chat_log.push(plain);
            if self.chat_log.len() > 64 {
                self.chat_log.remove(0);
            }
        }
    }

    pub fn apply_tab_actions(&mut self, actions: Vec<PlayerListAction>) {
        for act in actions {
            match act {
                PlayerListAction::Add {
                    uuid, name, ping, ..
                } => {
                    self.tab_list.insert(uuid, TabEntry { uuid, name, ping });
                }
                PlayerListAction::UpdateLatency { uuid, ping } => {
                    if let Some(e) = self.tab_list.get_mut(&uuid) {
                        e.ping = ping;
                    }
                }
                PlayerListAction::Remove { uuid } => {
                    self.tab_list.remove(&uuid);
                }
                _ => {}
            }
        }
    }
}

pub fn extract_chat_plain(json_str: &str) -> String {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str) else {
        return strip_mc_codes(json_str);
    };
    let mut out = String::new();
    collect_chat_text(&val, &mut out);
    strip_mc_codes(&out)
}

fn collect_chat_text(val: &serde_json::Value, out: &mut String) {
    match val {
        serde_json::Value::String(s) => out.push_str(s),
        serde_json::Value::Object(map) => {
            if let Some(text) = map.get("text").and_then(|v| v.as_str()) {
                out.push_str(text);
            }
            if let Some(serde_json::Value::Array(with)) = map.get("with") {
                for item in with {
                    collect_chat_text(item, out);
                    out.push(' ');
                }
            }
            if let Some(serde_json::Value::Array(extra)) = map.get("extra") {
                for item in extra {
                    collect_chat_text(item, out);
                }
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr {
                collect_chat_text(item, out);
            }
        }
        _ => {}
    }
}

pub fn strip_mc_codes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            let _ = chars.next();
        } else {
            out.push(c);
        }
    }
    out
}
