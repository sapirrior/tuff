use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct ResourcePackEntry {
    pub name: String,
    pub path: PathBuf,
}

pub fn list_resource_packs(dir: &Path) -> Vec<ResourcePackEntry> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() && path.join("assets").is_dir() {
            out.push(ResourcePackEntry { name, path });
        } else if path.is_file() && name.ends_with(".zip") {
            out.push(ResourcePackEntry { name, path });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

#[derive(Deserialize)]
struct AssetIndex {
    objects: HashMap<String, AssetObj>,
}

#[derive(Deserialize)]
struct AssetObj {
    hash: String,
}

/// Resolves 1.8.9 sound names (e.g. `random.bow`) to cached `.ogg` files in `assets/objects`.
pub struct SoundLibrary {
    sounds_by_event: HashMap<String, Vec<PathBuf>>,
}

impl SoundLibrary {
    pub fn load(index_file: &Path, objects_dir: &Path) -> Self {
        let mut sounds_by_event: HashMap<String, Vec<PathBuf>> = HashMap::new();
        let Ok(raw) = std::fs::read_to_string(index_file) else {
            return Self { sounds_by_event };
        };
        let Ok(index) = serde_json::from_str::<AssetIndex>(&raw) else {
            return Self { sounds_by_event };
        };

        let prefix = "minecraft/sounds/";
        for (name, obj) in index.objects {
            if let Some(rel) = name.strip_prefix(prefix)
                && rel.ends_with(".ogg")
            {
                let event = rel
                    .trim_end_matches(".ogg")
                    .trim_end_matches(char::is_numeric)
                    .replace('/', ".");
                let p = objects_dir.join(&obj.hash[..2]).join(&obj.hash);
                if p.is_file() {
                    sounds_by_event.entry(event).or_default().push(p);
                }
            }
        }
        Self { sounds_by_event }
    }

    pub fn resolve(&self, sound_name: &str) -> Option<&Path> {
        let clean = sound_name.strip_prefix("minecraft:").unwrap_or(sound_name);
        self.sounds_by_event
            .get(clean)
            .and_then(|v| v.first())
            .map(|p| p.as_path())
    }
}
