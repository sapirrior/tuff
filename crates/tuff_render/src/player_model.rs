use tuff_math::{Mat4, Vec3};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PlayerVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

impl PlayerVertex {
    pub fn as_bytes(slice: &[Self]) -> &[u8] {
        unsafe {
            std::slice::from_raw_parts(
                slice.as_ptr().cast::<u8>(),
                std::mem::size_of_val(slice),
            )
        }
    }
}

/// Appends an axis-aligned box with standard Minecraft skin UV layout.
/// `(u, v)` is the top-left pixel in the texture of size `(tex_w, tex_h)`.
/// Box dimensions `(w, h, d)` are in Minecraft model pixels (16 px = 1 block, player = 32 px tall).
#[allow(clippy::too_many_arguments)]
fn push_mc_box(
    out: &mut Vec<PlayerVertex>,
    center: Vec3,
    size: [f32; 3],
    inflate: f32,
    u: f32,
    v: f32,
    tex_w: f32,
    tex_h: f32,
    transform: Mat4,
) {
    let [pw, ph, pd] = size;
    let hw = (pw * 0.5 + inflate) / 16.0;
    let hh = (ph * 0.5 + inflate) / 16.0;
    let hd = (pd * 0.5 + inflate) / 16.0;

    let corners = [
        Vec3::new(center.x - hw, center.y - hh, center.z - hd), // 0: L B Back
        Vec3::new(center.x + hw, center.y - hh, center.z - hd), // 1: R B Back
        Vec3::new(center.x + hw, center.y + hh, center.z - hd), // 2: R T Back
        Vec3::new(center.x - hw, center.y + hh, center.z - hd), // 3: L T Back
        Vec3::new(center.x - hw, center.y - hh, center.z + hd), // 4: L B Front
        Vec3::new(center.x + hw, center.y - hh, center.z + hd), // 5: R B Front
        Vec3::new(center.x + hw, center.y + hh, center.z + hd), // 6: R T Front
        Vec3::new(center.x - hw, center.y + hh, center.z + hd), // 7: L T Front
    ];

    let xform_pt = |p: Vec3| -> [f32; 3] {
        let c = transform.cols;
        [
            c[0][0] * p.x + c[1][0] * p.y + c[2][0] * p.z + c[3][0],
            c[0][1] * p.x + c[1][1] * p.y + c[2][1] * p.z + c[3][1],
            c[0][2] * p.x + c[1][2] * p.y + c[2][2] * p.z + c[3][2],
        ]
    };

    let xform_norm = |n: Vec3| -> [f32; 3] {
        let c = transform.cols;
        Vec3::new(
            c[0][0] * n.x + c[1][0] * n.y + c[2][0] * n.z,
            c[0][1] * n.x + c[1][1] * n.y + c[2][1] * n.z,
            c[0][2] * n.x + c[1][2] * n.y + c[2][2] * n.z,
        )
        .normalize()
        .into_array()
    };

    let mut push_face = |idxs: [usize; 4], normal: Vec3, u0: f32, v0: f32, u1: f32, v1: f32| {
        let n = xform_norm(normal);
        let p0 = xform_pt(corners[idxs[0]]);
        let p1 = xform_pt(corners[idxs[1]]);
        let p2 = xform_pt(corners[idxs[2]]);
        let p3 = xform_pt(corners[idxs[3]]);
        let uv0 = [u0 / tex_w, v0 / tex_h];
        let uv1 = [u1 / tex_w, v0 / tex_h];
        let uv2 = [u1 / tex_w, v1 / tex_h];
        let uv3 = [u0 / tex_w, v1 / tex_h];

        out.push(PlayerVertex { pos: p0, normal: n, uv: uv0 });
        out.push(PlayerVertex { pos: p1, normal: n, uv: uv1 });
        out.push(PlayerVertex { pos: p2, normal: n, uv: uv2 });
        out.push(PlayerVertex { pos: p0, normal: n, uv: uv0 });
        out.push(PlayerVertex { pos: p2, normal: n, uv: uv2 });
        out.push(PlayerVertex { pos: p3, normal: n, uv: uv3 });
    };

    // Front (+Z)
    push_face([7, 6, 5, 4], Vec3::new(0.0, 0.0, 1.0), u + pd, v + pd, u + pd + pw, v + pd + ph);
    // Back (-Z)
    push_face([2, 3, 0, 1], Vec3::new(0.0, 0.0, -1.0), u + pd + pw + pd, v + pd, u + pd + pw + pd + pw, v + pd + ph);
    // Top (+Y)
    push_face([3, 2, 6, 7], Vec3::new(0.0, 1.0, 0.0), u + pd, v, u + pd + pw, v + pd);
    // Bottom (-Y)
    push_face([4, 5, 1, 0], Vec3::new(0.0, -1.0, 0.0), u + pd + pw, v, u + pd + pw + pw, v + pd);
    // Right (+X)
    push_face([6, 2, 1, 5], Vec3::new(1.0, 0.0, 0.0), u + pd + pw, v + pd, u + pd + pw + pd, v + pd + ph);
    // Left (-X)
    push_face([3, 7, 4, 0], Vec3::new(-1.0, 0.0, 0.0), u, v + pd, u + pd, v + pd + ph);
}

trait IntoArray {
    fn into_array(self) -> [f32; 3];
}

impl IntoArray for Vec3 {
    fn into_array(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }
}

/// Builds the 1.8.9 player mesh (head, torso, arms, legs, and outer layers).
pub fn build_player_mesh(
    is_slim: bool,
    body_yaw: f32,
    head_yaw: f32,
    head_pitch: f32,
    idle_time: f32,
) -> Vec<PlayerVertex> {
    let mut verts = Vec::with_capacity(512);
    let body_rot = Mat4::from_rotation_y(body_yaw);
    let head_rot = body_rot
        * Mat4::from_translation(Vec3::new(0.0, 1.5, 0.0))
        * Mat4::from_rotation_y(head_yaw)
        * Mat4::from_rotation_x(head_pitch);

    // Head (centered at +0.25 above neck pivot at y=1.5)
    push_mc_box(
        &mut verts,
        Vec3::new(0.0, 0.25, 0.0),
        [8.0, 8.0, 8.0],
        0.0,
        0.0,
        0.0,
        64.0,
        64.0,
        head_rot,
    );
    // Hat layer
    push_mc_box(
        &mut verts,
        Vec3::new(0.0, 0.25, 0.0),
        [8.0, 8.0, 8.0],
        0.5,
        32.0,
        0.0,
        64.0,
        64.0,
        head_rot,
    );

    // Torso (y = 0.75..1.5, center = 1.125)
    push_mc_box(
        &mut verts,
        Vec3::new(0.0, 1.125, 0.0),
        [8.0, 12.0, 4.0],
        0.0,
        16.0,
        16.0,
        64.0,
        64.0,
        body_rot,
    );
    // Jacket
    push_mc_box(
        &mut verts,
        Vec3::new(0.0, 1.125, 0.0),
        [8.0, 12.0, 4.0],
        0.25,
        16.0,
        32.0,
        64.0,
        64.0,
        body_rot,
    );

    let arm_w = if is_slim { 3.0 } else { 4.0 };
    let arm_offset_x = if is_slim { 5.5 / 16.0 } else { 6.0 / 16.0 };
    let arm_sway = (idle_time * 1.5).sin() * 0.05;

    let r_arm_rot = body_rot
        * Mat4::from_translation(Vec3::new(-arm_offset_x, 1.375, 0.0))
        * Mat4::from_rotation_x(arm_sway);
    push_mc_box(
        &mut verts,
        Vec3::new(0.0, -0.25, 0.0),
        [arm_w, 12.0, 4.0],
        0.0,
        40.0,
        16.0,
        64.0,
        64.0,
        r_arm_rot,
    );
    push_mc_box(
        &mut verts,
        Vec3::new(0.0, -0.25, 0.0),
        [arm_w, 12.0, 4.0],
        0.25,
        40.0,
        32.0,
        64.0,
        64.0,
        r_arm_rot,
    );

    let l_arm_rot = body_rot
        * Mat4::from_translation(Vec3::new(arm_offset_x, 1.375, 0.0))
        * Mat4::from_rotation_x(-arm_sway);
    push_mc_box(
        &mut verts,
        Vec3::new(0.0, -0.25, 0.0),
        [arm_w, 12.0, 4.0],
        0.0,
        32.0,
        48.0,
        64.0,
        64.0,
        l_arm_rot,
    );
    push_mc_box(
        &mut verts,
        Vec3::new(0.0, -0.25, 0.0),
        [arm_w, 12.0, 4.0],
        0.25,
        48.0,
        48.0,
        64.0,
        64.0,
        l_arm_rot,
    );

    // Right leg & Left leg
    push_mc_box(
        &mut verts,
        Vec3::new(-2.0 / 16.0, 0.375, 0.0),
        [4.0, 12.0, 4.0],
        0.0,
        0.0,
        16.0,
        64.0,
        64.0,
        body_rot,
    );
    push_mc_box(
        &mut verts,
        Vec3::new(-2.0 / 16.0, 0.375, 0.0),
        [4.0, 12.0, 4.0],
        0.25,
        0.0,
        32.0,
        64.0,
        64.0,
        body_rot,
    );
    push_mc_box(
        &mut verts,
        Vec3::new(2.0 / 16.0, 0.375, 0.0),
        [4.0, 12.0, 4.0],
        0.0,
        16.0,
        48.0,
        64.0,
        64.0,
        body_rot,
    );
    push_mc_box(
        &mut verts,
        Vec3::new(2.0 / 16.0, 0.375, 0.0),
        [4.0, 12.0, 4.0],
        0.25,
        0.0,
        48.0,
        64.0,
        64.0,
        body_rot,
    );

    verts
}

/// Builds the 1.8.9 cape mesh (`10x16x1` on a `64x32` texture) attached to the back.
pub fn build_cape_mesh(body_yaw: f32, idle_time: f32) -> Vec<PlayerVertex> {
    let mut verts = Vec::with_capacity(48);
    let sway = 0.14 + (idle_time * 1.8).sin() * 0.03;
    let cape_rot = Mat4::from_rotation_y(body_yaw)
        * Mat4::from_translation(Vec3::new(0.0, 1.5, -0.16))
        * Mat4::from_rotation_x(-sway);
    push_mc_box(
        &mut verts,
        Vec3::new(0.0, -0.5, 0.0),
        [10.0, 16.0, 1.0],
        0.0,
        0.0,
        0.0,
        64.0,
        32.0,
        cape_rot,
    );
    verts
}
