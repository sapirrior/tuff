use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerEntry {
    pub name: String,
    pub address: String,
}

pub fn parse_host_port(address: &str) -> (String, u16) {
    let trimmed = address.trim();
    if let Some((host, port_str)) = trimmed.rsplit_once(':')
        && let Ok(port) = port_str.parse::<u16>()
    {
        return (host.to_string(), port);
    }
    (trimmed.to_string(), 25565)
}

pub fn load_servers(path: &Path) -> Vec<ServerEntry> {
    if let Ok(raw) = std::fs::read_to_string(path)
        && let Ok(list) = serde_json::from_str::<Vec<ServerEntry>>(&raw)
    {
        return list;
    }
    vec![
        ServerEntry {
            name: "Hypixel".to_string(),
            address: "mc.hypixel.net".to_string(),
        },
        ServerEntry {
            name: "Minemen Club".to_string(),
            address: "minemen.club".to_string(),
        },
        ServerEntry {
            name: "Localhost".to_string(),
            address: "127.0.0.1:25565".to_string(),
        },
    ]
}

pub fn save_servers(path: &Path, servers: &[ServerEntry]) -> Result<(), String> {
    let json = serde_json::to_string_pretty(servers).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| e.to_string())
}
