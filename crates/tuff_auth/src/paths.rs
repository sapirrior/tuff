use std::path::{Path, PathBuf};

/// Resolves the standard OS application data directory for `tuff`.
pub fn tuff_data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("tuff");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("tuff");
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(xdg).join("tuff");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".local").join("share").join("tuff");
    }
    PathBuf::from(".tuff_data")
}

/// Ensures standard `tuff` subdirectories exist and returns key paths.
#[derive(Debug, Clone)]
pub struct TuffPaths {
    pub root: PathBuf,
    pub client_jar: PathBuf,
    pub asset_index_file: PathBuf,
    pub assets_objects_dir: PathBuf,
    pub resourcepacks_dir: PathBuf,
    pub accounts_file: PathBuf,
    pub servers_file: PathBuf,
    pub options_file: PathBuf,
}

impl TuffPaths {
    pub fn from_root(root: impl AsRef<Path>) -> std::io::Result<Self> {
        let root = root.as_ref().to_path_buf();
        let jar_dir = root.join("versions").join("1.8.9");
        let indexes_dir = root.join("assets").join("indexes");
        let objects_dir = root.join("assets").join("objects");
        let resourcepacks_dir = root.join("resourcepacks");

        std::fs::create_dir_all(&jar_dir)?;
        std::fs::create_dir_all(&indexes_dir)?;
        std::fs::create_dir_all(&objects_dir)?;
        std::fs::create_dir_all(&resourcepacks_dir)?;

        Ok(Self {
            client_jar: jar_dir.join("1.8.9.jar"),
            asset_index_file: indexes_dir.join("1.8.9.json"),
            assets_objects_dir: objects_dir,
            resourcepacks_dir,
            accounts_file: root.join("accounts.json"),
            servers_file: root.join("servers.dat"),
            options_file: root.join("options.json"),
            root,
        })
    }
}
