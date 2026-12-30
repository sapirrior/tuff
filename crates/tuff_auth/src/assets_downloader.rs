use crate::AuthError;
use crate::paths::TuffPaths;
use serde::Deserialize;
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

const VERSION_MANIFEST_URL: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const RESOURCES_BASE_URL: &str = "https://resources.download.minecraft.net";

#[derive(Debug, Clone)]
pub struct DownloadProgress {
    pub stage: String,
    pub completed: usize,
    pub total: usize,
    pub current_item: String,
}

#[derive(Deserialize)]
struct VersionManifest {
    versions: Vec<VersionEntry>,
}

#[derive(Deserialize)]
struct VersionEntry {
    id: String,
    url: String,
}

#[derive(Deserialize)]
struct VersionMeta {
    downloads: VersionDownloads,
    #[serde(rename = "assetIndex")]
    asset_index: AssetIndexRef,
}

#[derive(Deserialize)]
struct VersionDownloads {
    client: DownloadArtifact,
}

#[derive(Deserialize)]
struct DownloadArtifact {
    sha1: String,
    url: String,
}

#[derive(Deserialize)]
struct AssetIndexRef {
    sha1: String,
    url: String,
}

#[derive(Deserialize)]
struct AssetIndex {
    objects: HashMap<String, AssetObject>,
}

#[derive(Deserialize)]
struct AssetObject {
    hash: String,
    size: u64,
}

fn sha1_hex(bytes: &[u8]) -> String {
    let digest = Sha1::digest(bytes);
    let mut out = String::with_capacity(40);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn get_json<T: serde::de::DeserializeOwned>(agent: &ureq::Agent, url: &str) -> Result<T, AuthError> {
    let body = agent.get(url).call()?.body_mut().read_to_string()?;
    Ok(serde_json::from_str(&body)?)
}

fn download_bytes(agent: &ureq::Agent, url: &str, max_bytes: u64) -> Result<Vec<u8>, AuthError> {
    let mut resp = agent.get(url).call()?;
    let bytes = resp.body_mut().with_config().limit(max_bytes).read_to_vec()?;
    Ok(bytes)
}

fn file_matches_size(path: &Path, expected_size: u64) -> bool {
    std::fs::metadata(path)
        .map(|m| m.is_file() && m.len() == expected_size)
        .unwrap_or(false)
}

/// Checks if `1.8.9.jar`, `1.8.9.json` asset index, and all asset objects are cached.
pub fn assets_ready(paths: &TuffPaths) -> bool {
    if !paths.client_jar.is_file() || !paths.asset_index_file.is_file() {
        return false;
    }
    let Ok(raw) = std::fs::read_to_string(&paths.asset_index_file) else {
        return false;
    };
    let Ok(index) = serde_json::from_str::<AssetIndex>(&raw) else {
        return false;
    };
    index.objects.values().all(|obj| {
        let prefix = &obj.hash[..2];
        let obj_path = paths.assets_objects_dir.join(prefix).join(&obj.hash);
        file_matches_size(&obj_path, obj.size)
    })
}

/// Downloads `1.8.9.jar`, asset index, and all missing 1.8.9 asset objects from Mojang.
pub fn ensure_1_8_9_assets<F>(paths: &TuffPaths, mut on_progress: F) -> Result<(), AuthError>
where
    F: FnMut(DownloadProgress) + Send,
{
    let agent = ureq::Agent::new_with_defaults();

    on_progress(DownloadProgress {
        stage: "Fetching 1.8.9 manifest...".to_string(),
        completed: 0,
        total: 1,
        current_item: "version_manifest_v2.json".to_string(),
    });

    let manifest: VersionManifest = get_json(&agent, VERSION_MANIFEST_URL)?;
    let entry = manifest
        .versions
        .into_iter()
        .find(|v| v.id == "1.8.9")
        .ok_or_else(|| AuthError::InvalidState("1.8.9 not found in Mojang manifest".into()))?;

    let meta: VersionMeta = get_json(&agent, &entry.url)?;

    if !paths.client_jar.is_file() {
        on_progress(DownloadProgress {
            stage: "Downloading 1.8.9.jar...".to_string(),
            completed: 0,
            total: 1,
            current_item: "1.8.9.jar".to_string(),
        });
        let jar_bytes = download_bytes(&agent, &meta.downloads.client.url, 64 * 1024 * 1024)?;
        let actual_sha1 = sha1_hex(&jar_bytes);
        if actual_sha1 != meta.downloads.client.sha1 {
            return Err(AuthError::Sha1Mismatch {
                expected: meta.downloads.client.sha1,
                actual: actual_sha1,
            });
        }
        std::fs::write(&paths.client_jar, jar_bytes)?;
    }

    if !paths.asset_index_file.is_file() {
        on_progress(DownloadProgress {
            stage: "Downloading 1.8.9 asset index...".to_string(),
            completed: 0,
            total: 1,
            current_item: "1.8.9.json".to_string(),
        });
        let idx_bytes = download_bytes(&agent, &meta.asset_index.url, 16 * 1024 * 1024)?;
        let actual_sha1 = sha1_hex(&idx_bytes);
        if actual_sha1 != meta.asset_index.sha1 {
            return Err(AuthError::Sha1Mismatch {
                expected: meta.asset_index.sha1,
                actual: actual_sha1,
            });
        }
        std::fs::write(&paths.asset_index_file, idx_bytes)?;
    }

    let raw_index = std::fs::read_to_string(&paths.asset_index_file)?;
    let index: AssetIndex = serde_json::from_str(&raw_index)?;

    let missing: Vec<(String, AssetObject)> = index
        .objects
        .into_iter()
        .filter(|(_, obj)| {
            let obj_path = paths.assets_objects_dir.join(&obj.hash[..2]).join(&obj.hash);
            !file_matches_size(&obj_path, obj.size)
        })
        .collect();

    let total = missing.len();
    if total == 0 {
        on_progress(DownloadProgress {
            stage: "Assets ready".to_string(),
            completed: 1,
            total: 1,
            current_item: String::new(),
        });
        return Ok(());
    }

    let next_idx = AtomicUsize::new(0);
    let completed = AtomicUsize::new(0);
    let worker_count = 8.min(total);
    let progress_mutex = std::sync::Mutex::new(&mut on_progress);

    let first_err: std::sync::Mutex<Option<AuthError>> = std::sync::Mutex::new(None);

    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            scope.spawn(|| {
                let worker_agent = ureq::Agent::new_with_defaults();
                loop {
                    if first_err.lock().unwrap().is_some() {
                        break;
                    }
                    let i = next_idx.fetch_add(1, Ordering::Relaxed);
                    if i >= total {
                        break;
                    }
                    let (name, obj) = &missing[i];
                    let prefix = &obj.hash[..2];
                    let dir = paths.assets_objects_dir.join(prefix);
                    if let Err(e) = std::fs::create_dir_all(&dir) {
                        *first_err.lock().unwrap() = Some(AuthError::Io(e));
                        break;
                    }
                    let dest = dir.join(&obj.hash);
                    let url = format!("{RESOURCES_BASE_URL}/{prefix}/{}", obj.hash);
                    match download_bytes(&worker_agent, &url, 32 * 1024 * 1024) {
                        Ok(bytes) => {
                            if let Err(e) = std::fs::write(&dest, bytes) {
                                *first_err.lock().unwrap() = Some(AuthError::Io(e));
                                break;
                            }
                            let done = completed.fetch_add(1, Ordering::Relaxed) + 1;
                            if let Ok(mut cb) = progress_mutex.lock() {
                                (*cb)(DownloadProgress {
                                    stage: format!("Downloading 1.8.9 assets ({done}/{total})..."),
                                    completed: done,
                                    total,
                                    current_item: name.clone(),
                                });
                            }
                        }
                        Err(e) => {
                            *first_err.lock().unwrap() = Some(e);
                            break;
                        }
                    }
                }
            });
        }
    });

    if let Some(err) = first_err.into_inner().unwrap() {
        return Err(err);
    }

    Ok(())
}
