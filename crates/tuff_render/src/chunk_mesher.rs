use tuff_assets::BlockAtlas;
use tuff_world::chunk::{World, is_opaque_block};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct WorldVertex {
    pub pos: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 3],
}

impl WorldVertex {
    pub fn as_bytes(slice: &[Self]) -> &[u8] {
        unsafe {
            std::slice::from_raw_parts(
                slice.as_ptr().cast::<u8>(),
                std::mem::size_of_val(slice),
            )
        }
    }
}

struct FaceDef {
    dir: [i32; 3],
    corners: [[f32; 3]; 4],
    shade: f32,
}

const FACES: [FaceDef; 6] = [
    // 0: +Y (top)
    FaceDef {
        dir: [0, 1, 0],
        corners: [
            [0.0, 1.0, 1.0],
            [1.0, 1.0, 1.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ],
        shade: 1.0,
    },
    // 1: -Y (bottom)
    FaceDef {
        dir: [0, -1, 0],
        corners: [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
        ],
        shade: 0.5,
    },
    // 2: +Z (south)
    FaceDef {
        dir: [0, 0, 1],
        corners: [
            [0.0, 1.0, 1.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
        ],
        shade: 0.8,
    },
    // 3: -Z (north)
    FaceDef {
        dir: [0, 0, -1],
        corners: [
            [1.0, 1.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
        ],
        shade: 0.8,
    },
    // 4: +X (east)
    FaceDef {
        dir: [1, 0, 0],
        corners: [
            [1.0, 1.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
        ],
        shade: 0.6,
    },
    // 5: -X (west)
    FaceDef {
        dir: [-1, 0, 0],
        corners: [
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 1.0, 1.0],
        ],
        shade: 0.6,
    },
];

pub fn build_chunk_mesh(world: &World, cx: i32, cz: i32, atlas: &BlockAtlas) -> Vec<WorldVertex> {
    let Some(col) = world.chunks.get(&(cx, cz)) else {
        return Vec::new();
    };
    let mut verts = Vec::with_capacity(4096);
    let base_x = cx * 16;
    let base_z = cz * 16;

    for (sec_idx, sec_opt) in col.sections.iter().enumerate() {
        let Some(sec) = sec_opt else {
            continue;
        };
        let base_y = (sec_idx * 16) as i32;
        for ly in 0..16 {
            for lz in 0..16 {
                for lx in 0..16 {
                    let state = sec.blocks[(ly << 8) | (lz << 4) | lx];
                    let id = state >> 4;
                    if id == 0 {
                        continue;
                    }
                    let meta = state & 0xF;
                    let wx = base_x + lx as i32;
                    let wy = base_y + ly as i32;
                    let wz = base_z + lz as i32;

                    for (face_idx, face) in FACES.iter().enumerate() {
                        let nx = wx + face.dir[0];
                        let ny = wy + face.dir[1];
                        let nz = wz + face.dir[2];
                        let n_id = world.get_block(nx, ny, nz) >> 4;
                        if is_opaque_block(n_id) || (id == n_id && matches!(id, 8 | 9 | 20 | 79)) {
                            continue;
                        }

                        let (uv, tint) = atlas.block_face_uv(id, meta, face_idx);
                        let color = [
                            tint[0] * face.shade,
                            tint[1] * face.shade,
                            tint[2] * face.shade,
                        ];
                        let [u0, v0, u1, v1] = uv;
                        let uvs = [[u0, v0], [u0, v1], [u1, v1], [u1, v0]];
                        let mut p = [[0.0f32; 3]; 4];
                        for i in 0..4 {
                            p[i] = [
                                wx as f32 + face.corners[i][0],
                                wy as f32 + face.corners[i][1],
                                wz as f32 + face.corners[i][2],
                            ];
                        }

                        verts.push(WorldVertex { pos: p[0], uv: uvs[0], color });
                        verts.push(WorldVertex { pos: p[1], uv: uvs[1], color });
                        verts.push(WorldVertex { pos: p[2], uv: uvs[2], color });
                        verts.push(WorldVertex { pos: p[0], uv: uvs[0], color });
                        verts.push(WorldVertex { pos: p[2], uv: uvs[2], color });
                        verts.push(WorldVertex { pos: p[3], uv: uvs[3], color });
                    }
                }
            }
        }
    }
    verts
}
