use crate::RgbaTexture;
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

/// Stitched 32x32 grid of 16x16 block textures (512x512 RGBA8).
pub struct BlockAtlas {
    pub texture: RgbaTexture,
    tiles: HashMap<String, [f32; 4]>,
    fallback_uv: [f32; 4],
}

impl BlockAtlas {
    pub fn build_from_jar(jar_path: &Path) -> Result<Self, String> {
        Self::build_with_pack(jar_path, None)
    }

    pub fn build_with_pack(jar_path: &Path, pack_path: Option<&Path>) -> Result<Self, String> {
        let file = File::open(jar_path).map_err(|e| format!("Failed to open jar: {e}"))?;
        let mut archive = ZipArchive::new(file).map_err(|e| format!("Invalid jar zip: {e}"))?;

        const GRID: u32 = 32;
        const TILE: u32 = 16;
        let atlas_w = GRID * TILE;
        let mut rgba = vec![255u8; (atlas_w * atlas_w * 4) as usize];
        let mut tiles = HashMap::new();
        let mut next_slot = 0u32;

        // Slot 0: missing/fallback magenta-black checkerboard
        for y in 0..TILE {
            for x in 0..TILE {
                let idx = ((y * atlas_w + x) * 4) as usize;
                let mag = ((x / 8) ^ (y / 8)) & 1 == 0;
                rgba[idx] = if mag { 240 } else { 24 };
                rgba[idx + 1] = 24;
                rgba[idx + 2] = if mag { 240 } else { 24 };
                rgba[idx + 3] = 255;
            }
        }
        let fallback_uv = slot_uv(0, GRID);
        next_slot += 1;

        let prefix = "assets/minecraft/textures/blocks/";
        let names: Vec<String> = (0..archive.len())
            .filter_map(|i| {
                let entry = archive.by_index(i).ok()?;
                let name = entry.name().ok()?.into_owned();
                if name.starts_with(prefix) && name.ends_with(".png") {
                    Some(name)
                } else {
                    None
                }
            })
            .collect();

        for full_name in names {
            if next_slot >= GRID * GRID {
                break;
            }
            let Ok(mut entry) = archive.by_name(&full_name) else {
                continue;
            };
            let mut bytes = Vec::new();
            if entry.read_to_end(&mut bytes).is_err() {
                continue;
            }
            let Ok(tex) = RgbaTexture::from_png_bytes(&bytes) else {
                continue;
            };
            let gx = next_slot % GRID;
            let gy = next_slot / GRID;
            let ox = gx * TILE;
            let oy = gy * TILE;
            for py in 0..TILE.min(tex.height) {
                for px in 0..TILE.min(tex.width) {
                    let src = ((py * tex.width + px) * 4) as usize;
                    let dst = (((oy + py) * atlas_w + (ox + px)) * 4) as usize;
                    rgba[dst..dst + 4].copy_from_slice(&tex.rgba[src..src + 4]);
                }
            }
            let short = full_name
                .trim_start_matches(prefix)
                .trim_end_matches(".png")
                .to_string();
            tiles.insert(short, slot_uv(next_slot, GRID));
            next_slot += 1;
        }

        if let Some(pack) = pack_path {
            overlay_pack_textures(pack, &mut rgba, atlas_w, TILE, GRID, &mut tiles, &mut next_slot);
        }

        Ok(Self {
            texture: RgbaTexture {
                width: atlas_w,
                height: atlas_w,
                rgba,
            },
            tiles,
            fallback_uv,
        })
    }

    fn tile(&self, name: &str) -> [f32; 4] {
        self.tiles.get(name).copied().unwrap_or(self.fallback_uv)
    }

    /// Returns `(uv_rect, rgb_tint)` for `(block_id, meta, face)` where face is
    /// `0=+Y(top), 1=-Y(bottom), 2=+Z, 3=-Z, 4=+X, 5=-X`.
    pub fn block_face_uv(&self, id: u16, meta: u16, face: usize) -> ([f32; 4], [f32; 3]) {
        let white = [1.0, 1.0, 1.0];
        let grass_tint = [0.49, 0.74, 0.34];
        let leaves_tint = [0.38, 0.64, 0.25];
        let water_tint = [0.24, 0.45, 0.90];

        match id {
            1 => {
                let name = match meta {
                    1 => "stone_granite",
                    2 => "stone_granite_smooth",
                    3 => "stone_diorite",
                    4 => "stone_diorite_smooth",
                    5 => "stone_andesite",
                    6 => "stone_andesite_smooth",
                    _ => "stone",
                };
                (self.tile(name), white)
            }
            2 => match face {
                0 => (self.tile("grass_top"), grass_tint),
                1 => (self.tile("dirt"), white),
                _ => (self.tile("grass_side"), white),
            },
            3 => (self.tile("dirt"), white),
            4 => (self.tile("cobblestone"), white),
            5 => {
                let name = match meta {
                    1 => "planks_spruce",
                    2 => "planks_birch",
                    3 => "planks_jungle",
                    4 => "planks_acacia",
                    5 => "planks_big_oak",
                    _ => "planks_oak",
                };
                (self.tile(name), white)
            }
            7 => (self.tile("bedrock"), white),
            8 | 9 => (self.tile("water_still"), water_tint),
            10 | 11 => (self.tile("lava_still"), white),
            12 => (
                self.tile(if meta == 1 { "red_sand" } else { "sand" }),
                white,
            ),
            13 => (self.tile("gravel"), white),
            14 => (self.tile("gold_ore"), white),
            15 => (self.tile("iron_ore"), white),
            16 => (self.tile("coal_ore"), white),
            17 => {
                let kind = match meta & 3 {
                    1 => "spruce",
                    2 => "birch",
                    3 => "jungle",
                    _ => "oak",
                };
                if face <= 1 {
                    (self.tile(&format!("log_{kind}_top")), white)
                } else {
                    (self.tile(&format!("log_{kind}")), white)
                }
            }
            18 => (self.tile("leaves_oak"), leaves_tint),
            20 => (self.tile("glass"), white),
            24 => (self.tile("sandstone_normal"), white),
            35 => {
                let color = wool_name(meta);
                (self.tile(&format!("wool_colored_{color}")), white)
            }
            41 => (self.tile("gold_block"), white),
            42 => (self.tile("iron_block"), white),
            43 | 44 => (self.tile("stone_slab_top"), white),
            45 => (self.tile("brick"), white),
            48 => (self.tile("cobblestone_mossy"), white),
            49 => (self.tile("obsidian"), white),
            57 => (self.tile("diamond_block"), white),
            79 => (self.tile("ice"), white),
            80 => (self.tile("snow"), white),
            82 => (self.tile("clay"), white),
            87 => (self.tile("netherrack"), white),
            88 => (self.tile("soul_sand"), white),
            89 => (self.tile("glowstone"), white),
            95 => {
                let color = wool_name(meta);
                (self.tile(&format!("glass_{color}")), white)
            }
            98 => (self.tile("stonebrick"), white),
            121 => (self.tile("end_stone"), white),
            133 => (self.tile("emerald_block"), white),
            155 => (self.tile("quartz_block_side"), white),
            159 => {
                let color = wool_name(meta);
                (self.tile(&format!("hardened_clay_stained_{color}")), white)
            }
            172 => (self.tile("hardened_clay"), white),
            174 => (self.tile("ice_packed"), white),
            _ => (self.tile("stone"), [0.85, 0.85, 0.90]),
        }
    }
}

fn wool_name(meta: u16) -> &'static str {
    match meta & 15 {
        0 => "white",
        1 => "orange",
        2 => "magenta",
        3 => "light_blue",
        4 => "yellow",
        5 => "lime",
        6 => "pink",
        7 => "gray",
        8 => "silver",
        9 => "cyan",
        10 => "purple",
        11 => "blue",
        12 => "brown",
        13 => "green",
        14 => "red",
        _ => "black",
    }
}

fn overlay_pack_textures(
    pack: &Path,
    rgba: &mut [u8],
    atlas_w: u32,
    tile: u32,
    grid: u32,
    tiles: &mut HashMap<String, [f32; 4]>,
    next_slot: &mut u32,
) {
    let prefix = "assets/minecraft/textures/blocks/";
    if pack.is_dir() {
        let dir = pack.join(prefix);
        if let Ok(entries) = std::fs::read_dir(dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()) == Some("png")
                    && let Ok(bytes) = std::fs::read(&p)
                    && let Ok(tex) = RgbaTexture::from_png_bytes(&bytes)
                    && let Some(stem) = p.file_stem().and_then(|s| s.to_str())
                {
                    blit_tile(stem, &tex, rgba, atlas_w, tile, grid, tiles, next_slot);
                }
            }
        }
    } else if pack.is_file()
        && let Ok(file) = File::open(pack)
        && let Ok(mut zip) = ZipArchive::new(file)
    {
        for i in 0..zip.len() {
            let Ok(mut entry) = zip.by_index(i) else { continue };
            let Ok(name) = entry.name().map(|n| n.into_owned()) else { continue };
            if name.starts_with(prefix) && name.ends_with(".png") {
                let mut bytes = Vec::new();
                if entry.read_to_end(&mut bytes).is_ok()
                    && let Ok(tex) = RgbaTexture::from_png_bytes(&bytes)
                {
                    let stem = name.trim_start_matches(prefix).trim_end_matches(".png");
                    blit_tile(stem, &tex, rgba, atlas_w, tile, grid, tiles, next_slot);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn blit_tile(
    name: &str,
    tex: &RgbaTexture,
    rgba: &mut [u8],
    atlas_w: u32,
    tile: u32,
    grid: u32,
    tiles: &mut HashMap<String, [f32; 4]>,
    next_slot: &mut u32,
) {
    let slot = if let Some(uv) = tiles.get(name) {
        let gx = (uv[0] * grid as f32).floor() as u32;
        let gy = (uv[1] * grid as f32).floor() as u32;
        gy * grid + gx
    } else if *next_slot < grid * grid {
        let s = *next_slot;
        *next_slot += 1;
        tiles.insert(name.to_string(), slot_uv(s, grid));
        s
    } else {
        return;
    };
    let ox = (slot % grid) * tile;
    let oy = (slot / grid) * tile;
    for py in 0..tile.min(tex.height) {
        for px in 0..tile.min(tex.width) {
            let src = ((py * tex.width + px) * 4) as usize;
            let dst = (((oy + py) * atlas_w + (ox + px)) * 4) as usize;
            rgba[dst..dst + 4].copy_from_slice(&tex.rgba[src..src + 4]);
        }
    }
}

fn slot_uv(slot: u32, grid: u32) -> [f32; 4] {
    let gx = (slot % grid) as f32;
    let gy = (slot / grid) as f32;
    let step = 1.0 / grid as f32;
    let pad = 0.0002;
    [
        gx * step + pad,
        gy * step + pad,
        (gx + 1.0) * step - pad,
        (gy + 1.0) * step - pad,
    ]
}
