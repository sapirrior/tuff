use crate::aabb::AxisAlignedBb;
use crate::math_helper::{floor_double, mc_cos, mc_sin};

#[derive(Debug, Clone, Copy)]
pub struct BlockHit {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub face: u8,
    pub dist: f64,
}

/// Converts 1.8.9 `(yaw_deg, pitch_deg)` into a unit look vector in `(x, y, z)`.
pub fn look_vector(yaw_deg: f32, pitch_deg: f32) -> [f64; 3] {
    let yaw_rad = -yaw_deg * 0.017453292 - std::f32::consts::PI;
    let pitch_rad = -pitch_deg * 0.017453292;
    let f2 = -mc_cos(pitch_rad);
    let dx = (mc_sin(yaw_rad) * f2) as f64;
    let dy = mc_sin(pitch_rad) as f64;
    let dz = (mc_cos(yaw_rad) * f2) as f64;
    [dx, dy, dz]
}

/// Slab-test ray vs `AxisAlignedBb` returning hit distance if within `max_dist`.
pub fn raycast_aabb(
    origin: [f64; 3],
    dir: [f64; 3],
    max_dist: f64,
    bb: AxisAlignedBb,
) -> Option<f64> {
    let mins = [bb.min_x, bb.min_y, bb.min_z];
    let maxs = [bb.max_x, bb.max_y, bb.max_z];
    let mut tmin = 0.0_f64;
    let mut tmax = max_dist;

    for i in 0..3 {
        if dir[i].abs() < 1e-12 {
            if origin[i] < mins[i] || origin[i] > maxs[i] {
                return None;
            }
        } else {
            let inv = 1.0 / dir[i];
            let mut t1 = (mins[i] - origin[i]) * inv;
            let mut t2 = (maxs[i] - origin[i]) * inv;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }
    Some(tmin)
}

/// 3D DDA block raycast matching 1.8.9 reach.
pub fn raycast_blocks<F>(
    origin: [f64; 3],
    dir: [f64; 3],
    max_dist: f64,
    is_target: F,
) -> Option<BlockHit>
where
    F: Fn(i32, i32, i32) -> bool,
{
    let mut x = floor_double(origin[0]);
    let mut y = floor_double(origin[1]);
    let mut z = floor_double(origin[2]);

    let step_x = if dir[0] >= 0.0 { 1 } else { -1 };
    let step_y = if dir[1] >= 0.0 { 1 } else { -1 };
    let step_z = if dir[2] >= 0.0 { 1 } else { -1 };

    let t_delta_x = if dir[0].abs() < 1e-12 { f64::INFINITY } else { (1.0 / dir[0]).abs() };
    let t_delta_y = if dir[1].abs() < 1e-12 { f64::INFINITY } else { (1.0 / dir[1]).abs() };
    let t_delta_z = if dir[2].abs() < 1e-12 { f64::INFINITY } else { (1.0 / dir[2]).abs() };

    let mut t_max_x = if dir[0] > 0.0 {
        ((x + 1) as f64 - origin[0]) * t_delta_x
    } else if dir[0] < 0.0 {
        (origin[0] - x as f64) * t_delta_x
    } else {
        f64::INFINITY
    };
    let mut t_max_y = if dir[1] > 0.0 {
        ((y + 1) as f64 - origin[1]) * t_delta_y
    } else if dir[1] < 0.0 {
        (origin[1] - y as f64) * t_delta_y
    } else {
        f64::INFINITY
    };
    let mut t_max_z = if dir[2] > 0.0 {
        ((z + 1) as f64 - origin[2]) * t_delta_z
    } else if dir[2] < 0.0 {
        (origin[2] - z as f64) * t_delta_z
    } else {
        f64::INFINITY
    };

    let mut face = 1u8;
    let mut dist = 0.0;
    for _ in 0..64 {
        if dist > max_dist {
            return None;
        }
        if is_target(x, y, z) {
            return Some(BlockHit { x, y, z, face, dist });
        }
        if t_max_x < t_max_y && t_max_x < t_max_z {
            dist = t_max_x;
            t_max_x += t_delta_x;
            x += step_x;
            face = if step_x > 0 { 4 } else { 5 };
        } else if t_max_y < t_max_z {
            dist = t_max_y;
            t_max_y += t_delta_y;
            y += step_y;
            face = if step_y > 0 { 0 } else { 1 };
        } else {
            dist = t_max_z;
            t_max_z += t_delta_z;
            z += step_z;
            face = if step_z > 0 { 2 } else { 3 };
        }
    }
    None
}
