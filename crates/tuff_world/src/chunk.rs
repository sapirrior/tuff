use std::collections::HashMap;
use tuff_math::aabb::AxisAlignedBb;
use tuff_math::math_helper::floor_double;

pub struct ChunkSection {
    /// Stored as `(block_id << 4) | meta` in YZX order: `(y << 8) | (z << 4) | x`.
    pub blocks: [u16; 4096],
}

impl Default for ChunkSection {
    fn default() -> Self {
        Self {
            blocks: [0u16; 4096],
        }
    }
}

pub struct ChunkColumn {
    pub chunk_x: i32,
    pub chunk_z: i32,
    pub sections: [Option<Box<ChunkSection>>; 16],
    pub dirty_mesh: bool,
}

impl ChunkColumn {
    pub fn new(chunk_x: i32, chunk_z: i32) -> Self {
        Self {
            chunk_x,
            chunk_z,
            sections: std::array::from_fn(|_| None),
            dirty_mesh: true,
        }
    }

    pub fn get_block(&self, lx: usize, y: usize, lz: usize) -> u16 {
        if y >= 256 {
            return 0;
        }
        let sec_idx = y >> 4;
        let ly = y & 0xF;
        match &self.sections[sec_idx] {
            Some(sec) => sec.blocks[(ly << 8) | (lz << 4) | lx],
            None => 0,
        }
    }

    pub fn set_block(&mut self, lx: usize, y: usize, lz: usize, state: u16) {
        if y >= 256 {
            return;
        }
        let sec_idx = y >> 4;
        let ly = y & 0xF;
        let sec = self.sections[sec_idx].get_or_insert_with(|| Box::new(ChunkSection::default()));
        sec.blocks[(ly << 8) | (lz << 4) | lx] = state;
        self.dirty_mesh = true;
    }
}

#[derive(Default)]
pub struct World {
    pub chunks: HashMap<(i32, i32), ChunkColumn>,
}

impl World {
    pub fn new() -> Self {
        Self {
            chunks: HashMap::new(),
        }
    }

    pub fn clear(&mut self) {
        self.chunks.clear();
    }

    pub fn get_block(&self, wx: i32, wy: i32, wz: i32) -> u16 {
        if !(0..256).contains(&wy) {
            return 0;
        }
        let cx = wx.div_euclid(16);
        let cz = wz.div_euclid(16);
        let lx = wx.rem_euclid(16) as usize;
        let lz = wz.rem_euclid(16) as usize;
        self.chunks
            .get(&(cx, cz))
            .map(|c| c.get_block(lx, wy as usize, lz))
            .unwrap_or(0)
    }

    pub fn set_block(&mut self, wx: i32, wy: i32, wz: i32, state: u16) {
        if !(0..256).contains(&wy) {
            return;
        }
        let cx = wx.div_euclid(16);
        let cz = wz.div_euclid(16);
        let lx = wx.rem_euclid(16) as usize;
        let lz = wz.rem_euclid(16) as usize;
        let col = self
            .chunks
            .entry((cx, cz))
            .or_insert_with(|| ChunkColumn::new(cx, cz));
        col.set_block(lx, wy as usize, lz, state);
        if lx == 0 {
            if let Some(n) = self.chunks.get_mut(&(cx - 1, cz)) {
                n.dirty_mesh = true;
            }
        } else if lx == 15 {
            if let Some(n) = self.chunks.get_mut(&(cx + 1, cz)) {
                n.dirty_mesh = true;
            }
        }
        if lz == 0 {
            if let Some(n) = self.chunks.get_mut(&(cx, cz - 1)) {
                n.dirty_mesh = true;
            }
        } else if lz == 15 {
            if let Some(n) = self.chunks.get_mut(&(cx, cz + 1)) {
                n.dirty_mesh = true;
            }
        }
    }

    /// Decodes a 1.8.9 chunk column from `ChunkData` (0x21) or `MapChunkBulk` (0x26).
    pub fn apply_chunk_column(
        &mut self,
        chunk_x: i32,
        chunk_z: i32,
        continuous: bool,
        primary_bit_mask: u16,
        data: &[u8],
    ) {
        if continuous && primary_bit_mask == 0 {
            self.chunks.remove(&(chunk_x, chunk_z));
            return;
        }

        let col = self
            .chunks
            .entry((chunk_x, chunk_z))
            .or_insert_with(|| ChunkColumn::new(chunk_x, chunk_z));

        let mut offset = 0usize;
        for sec_idx in 0..16 {
            if (primary_bit_mask & (1 << sec_idx)) != 0 {
                let needed = 4096 * 2;
                if offset + needed > data.len() {
                    break;
                }
                let sec = col.sections[sec_idx]
                    .get_or_insert_with(|| Box::new(ChunkSection::default()));
                for i in 0..4096 {
                    let lo = data[offset + i * 2] as u16;
                    let hi = data[offset + i * 2 + 1] as u16;
                    sec.blocks[i] = (hi << 8) | lo;
                }
                offset += needed;
            } else if continuous {
                col.sections[sec_idx] = None;
            }
        }
        col.dirty_mesh = true;

        // Mark neighbor chunks dirty so boundary faces update.
        for (nx, nz) in [
            (chunk_x - 1, chunk_z),
            (chunk_x + 1, chunk_z),
            (chunk_x, chunk_z - 1),
            (chunk_x, chunk_z + 1),
        ] {
            if let Some(n) = self.chunks.get_mut(&(nx, nz)) {
                n.dirty_mesh = true;
            }
        }
    }

    pub fn collect_block_aabbs(&self, query: AxisAlignedBb) -> Vec<AxisAlignedBb> {
        let min_x = floor_double(query.min_x);
        let max_x = floor_double(query.max_x + 1.0);
        let min_y = floor_double(query.min_y).max(0);
        let max_y = floor_double(query.max_y + 1.0).min(255);
        let min_z = floor_double(query.min_z);
        let max_z = floor_double(query.max_z + 1.0);

        let mut out = Vec::new();
        for x in min_x..max_x {
            for z in min_z..max_z {
                for y in min_y..=max_y {
                    let state = self.get_block(x, y, z);
                    let id = state >> 4;
                    if is_solid_block(id) {
                        out.push(AxisAlignedBb::new(
                            x as f64,
                            y as f64,
                            z as f64,
                            (x + 1) as f64,
                            (y + 1) as f64,
                            (z + 1) as f64,
                        ));
                    }
                }
            }
        }
        out
    }
}

/// Returns `true` for 1.8.9 blocks with solid collision.
pub fn is_solid_block(id: u16) -> bool {
    !matches!(
        id,
        0   // air
        | 6 // sapling
        | 8 | 9 | 10 | 11 // water / lava
        | 27 | 28 | 66 | 157 // rails
        | 30 // cobweb
        | 31 | 32 | 37 | 38 | 39 | 40 | 175 // plants / mushrooms
        | 50 | 75 | 76 // torches
        | 51 // fire
        | 55 // redstone wire
        | 59 | 141 | 142 // crops
        | 63 | 68 // signs
        | 69 | 77 | 143 // lever / buttons
        | 70 | 72 | 147 | 148 // pressure plates
        | 83 // sugar cane
        | 90 // portal
        | 104 | 105 // stems
        | 106 // vine
        | 115 // nether wart
        | 131 | 132 // tripwire
        | 176 | 177 // banners
    )
}

pub fn is_opaque_block(id: u16) -> bool {
    is_solid_block(id)
        && !matches!(
            id,
            18 | 20 | 95 | 102 | 160 | 161 | 79 | 174 // leaves, glass, ice
            | 44 | 126 | 182 // slabs
            | 53 | 67 | 108 | 109 | 114 | 128 | 134 | 135 | 136 | 156 | 163 | 164 | 180 // stairs
            | 85 | 113 | 188 | 189 | 190 | 191 | 192 // fences
            | 64 | 71 | 96 | 167 | 193 | 194 | 195 | 196 | 197 // doors/trapdoors
        )
}
