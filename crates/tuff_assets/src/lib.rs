//! Minecraft 1.8.9 jar and resource pack asset loader.

pub mod block_atlas;
pub mod resource_pack;
pub use block_atlas::BlockAtlas;
pub use resource_pack::{ResourcePackEntry, SoundLibrary, list_resource_packs};

use image::ImageFormat;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

#[derive(Debug, Clone)]
pub struct RgbaTexture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl RgbaTexture {
    pub fn from_png_bytes(bytes: &[u8]) -> Result<Self, String> {
        let img = image::load_from_memory_with_format(bytes, ImageFormat::Png)
            .map_err(|e| format!("PNG decode error: {e}"))?
            .to_rgba8();
        let (width, height) = img.dimensions();
        Ok(Self {
            width,
            height,
            rgba: img.into_raw(),
        })
    }

    /// Computes vanilla 1.8.9 `ascii.png` character widths from alpha columns.
    pub fn compute_ascii_char_widths(&self) -> [u8; 256] {
        let mut widths = [4u8; 256];
        let cell_w = self.width / 16;
        let cell_h = self.height / 16;
        if cell_w == 0 || cell_h == 0 {
            return widths;
        }
        for code in 0..256usize {
            let col = (code % 16) as u32;
            let row = (code / 16) as u32;
            if code == 32 {
                widths[code] = 4;
                continue;
            }
            let mut max_x = 0u32;
            let mut found = false;
            for x in (0..cell_w).rev() {
                let px = col * cell_w + x;
                for y in 0..cell_h {
                    let py = row * cell_h + y;
                    let idx = ((py * self.width + px) * 4 + 3) as usize;
                    if self.rgba.get(idx).copied().unwrap_or(0) > 7 {
                        max_x = x;
                        found = true;
                        break;
                    }
                }
                if found {
                    break;
                }
            }
            if !found {
                widths[code] = 4;
            } else {
                // Scale to 8px base cell width like vanilla FontRenderer.
                let scaled = ((max_x + 1) * 8) / cell_w;
                widths[code] = (scaled as u8).saturating_add(1).max(2);
            }
        }
        widths
    }
}

/// Core 1.8.9 UI and entity textures extracted from `1.8.9.jar`.
pub struct CoreAssets {
    pub ascii_font: RgbaTexture,
    pub ascii_widths: [u8; 256],
    pub widgets: RgbaTexture,
    pub minecraft_logo: RgbaTexture,
    pub panorama: [RgbaTexture; 6],
    pub steve_skin: RgbaTexture,
    pub alex_skin: RgbaTexture,
}

impl CoreAssets {
    pub fn load_from_jar(jar_path: &Path) -> Result<Self, String> {
        let file = File::open(jar_path).map_err(|e| format!("Failed to open jar: {e}"))?;
        let mut archive = ZipArchive::new(file).map_err(|e| format!("Invalid jar zip: {e}"))?;

        let ascii_font = read_jar_png(&mut archive, "assets/minecraft/textures/font/ascii.png")?;
        let ascii_widths = ascii_font.compute_ascii_char_widths();
        let widgets = read_jar_png(&mut archive, "assets/minecraft/textures/gui/widgets.png")?;
        let minecraft_logo =
            read_jar_png(&mut archive, "assets/minecraft/textures/gui/title/minecraft.png")?;

        let panorama = [
            read_jar_png(
                &mut archive,
                "assets/minecraft/textures/gui/title/background/panorama_0.png",
            )?,
            read_jar_png(
                &mut archive,
                "assets/minecraft/textures/gui/title/background/panorama_1.png",
            )?,
            read_jar_png(
                &mut archive,
                "assets/minecraft/textures/gui/title/background/panorama_2.png",
            )?,
            read_jar_png(
                &mut archive,
                "assets/minecraft/textures/gui/title/background/panorama_3.png",
            )?,
            read_jar_png(
                &mut archive,
                "assets/minecraft/textures/gui/title/background/panorama_4.png",
            )?,
            read_jar_png(
                &mut archive,
                "assets/minecraft/textures/gui/title/background/panorama_5.png",
            )?,
        ];

        let steve_skin =
            read_jar_png(&mut archive, "assets/minecraft/textures/entity/steve.png")?;
        let alex_skin =
            read_jar_png(&mut archive, "assets/minecraft/textures/entity/alex.png")?;

        Ok(Self {
            ascii_font,
            ascii_widths,
            widgets,
            minecraft_logo,
            panorama,
            steve_skin,
            alex_skin,
        })
    }
}

fn read_jar_png(archive: &mut ZipArchive<File>, entry_path: &str) -> Result<RgbaTexture, String> {
    let mut entry = archive
        .by_name(entry_path)
        .map_err(|e| format!("Missing {entry_path} in jar: {e}"))?;
    let mut bytes = Vec::with_capacity(entry.size() as usize);
    entry
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Read error for {entry_path}: {e}"))?;
    RgbaTexture::from_png_bytes(&bytes)
}
