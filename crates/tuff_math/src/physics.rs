use crate::aabb::AxisAlignedBb;
use crate::math_helper::{mc_cos, mc_sin};

#[derive(Debug, Clone)]
pub struct PlayerPhysics {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub prev_x: f64,
    pub prev_y: f64,
    pub prev_z: f64,
    pub motion_x: f64,
    pub motion_y: f64,
    pub motion_z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub is_sprinting: bool,
    pub is_sneaking: bool,
    pub step_height: f32,
    pub jump_ticks: i32,
}

impl Default for PlayerPhysics {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 64.0,
            z: 0.0,
            prev_x: 0.0,
            prev_y: 64.0,
            prev_z: 0.0,
            motion_x: 0.0,
            motion_y: 0.0,
            motion_z: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            on_ground: false,
            is_sprinting: false,
            is_sneaking: false,
            step_height: 0.6,
            jump_ticks: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct MoveInput {
    pub forward: f32,
    pub strafe: f32,
    pub jump: bool,
    pub sneak: bool,
    pub sprint: bool,
}

impl PlayerPhysics {
    pub fn bounding_box(&self) -> AxisAlignedBb {
        AxisAlignedBb::from_player_pos(self.x, self.y, self.z)
    }

    pub fn eye_height(&self) -> f64 {
        if self.is_sneaking { 1.54 } else { 1.62 }
    }

    /// Runs one exact 1.8.9 20-TPS client movement tick against nearby solid block AABBs.
    pub fn tick_movement<F>(&mut self, input: MoveInput, collect_aabbs: F)
    where
        F: Fn(AxisAlignedBb) -> Vec<AxisAlignedBb>,
    {
        self.prev_x = self.x;
        self.prev_y = self.y;
        self.prev_z = self.z;

        if self.jump_ticks > 0 {
            self.jump_ticks -= 1;
        }

        // Exact 1.8.9 small-velocity clamp
        if self.motion_x.abs() < 0.005 {
            self.motion_x = 0.0;
        }
        if self.motion_y.abs() < 0.005 {
            self.motion_y = 0.0;
        }
        if self.motion_z.abs() < 0.005 {
            self.motion_z = 0.0;
        }

        let mut strafe = input.strafe;
        let mut forward = input.forward;
        self.is_sneaking = input.sneak;
        if self.is_sneaking {
            strafe *= 0.3;
            forward *= 0.3;
        }
        self.is_sprinting = input.sprint && forward > 0.0 && !self.is_sneaking;

        if input.jump && self.on_ground && self.jump_ticks == 0 {
            self.motion_y = 0.42;
            if self.is_sprinting {
                let rad = self.yaw * 0.017453292;
                self.motion_x -= (mc_sin(rad) * 0.2) as f64;
                self.motion_z += (mc_cos(rad) * 0.2) as f64;
            }
            self.jump_ticks = 10;
        }

        strafe *= 0.98;
        forward *= 0.98;

        // moveEntityWithHeading (dry ground/air)
        let slipperiness = 0.6_f32;
        let f4 = if self.on_ground { slipperiness * 0.91 } else { 0.91 };
        let base_speed = if self.is_sprinting { 0.13 } else { 0.1 };
        let move_factor = if self.on_ground {
            let f3 = 0.16277136 / (f4 * f4 * f4);
            base_speed * f3
        } else if self.is_sprinting {
            0.026
        } else {
            0.02
        };

        self.move_flying(strafe, forward, move_factor);

        let f4_air = if self.on_ground { slipperiness * 0.91 } else { 0.91 };
        self.move_entity(self.motion_x, self.motion_y, self.motion_z, &collect_aabbs);

        self.motion_y -= 0.08;
        self.motion_y *= 0.9800000190734863;
        self.motion_x *= f4_air as f64;
        self.motion_z *= f4_air as f64;
    }

    fn move_flying(&mut self, strafe: f32, forward: f32, friction: f32) {
        let mut f = strafe * strafe + forward * forward;
        if f >= 1.0e-4 {
            f = f.sqrt();
            if f < 1.0 {
                f = 1.0;
            }
            let scale = friction / f;
            let s = strafe * scale;
            let fwd = forward * scale;
            let sin_yaw = mc_sin(self.yaw * std::f32::consts::PI / 180.0);
            let cos_yaw = mc_cos(self.yaw * std::f32::consts::PI / 180.0);
            self.motion_x += (s * cos_yaw - fwd * sin_yaw) as f64;
            self.motion_z += (fwd * cos_yaw + s * sin_yaw) as f64;
        }
    }

    fn move_entity<F>(&mut self, mut x: f64, mut y: f64, mut z: f64, collect_aabbs: &F)
    where
        F: Fn(AxisAlignedBb) -> Vec<AxisAlignedBb>,
    {
        let mut bb = self.bounding_box();
        let orig_x = x;
        let orig_y = y;
        let orig_z = z;

        let boxes = collect_aabbs(bb.add_coord(x, y, z));
        let bb_before_step = bb;

        for b in &boxes {
            y = b.calculate_y_offset(&bb, y);
        }
        bb = bb.offset(0.0, y, 0.0);

        for b in &boxes {
            x = b.calculate_x_offset(&bb, x);
        }
        bb = bb.offset(x, 0.0, 0.0);

        for b in &boxes {
            z = b.calculate_z_offset(&bb, z);
        }
        bb = bb.offset(0.0, 0.0, z);

        let was_on_ground = self.on_ground || (orig_y != y && orig_y < 0.0);
        if self.step_height > 0.0 && was_on_ground && (orig_x != x || orig_z != z) {
            let saved_bb = bb;
            let saved_x = x;
            let saved_y = y;
            let saved_z = z;

            bb = bb_before_step;
            y = self.step_height as f64;
            let step_boxes = collect_aabbs(bb.add_coord(orig_x, y, orig_z));
            let mut sx = orig_x;
            let mut sy = y;
            let mut sz = orig_z;

            for b in &step_boxes {
                sy = b.calculate_y_offset(&bb, sy);
            }
            bb = bb.offset(0.0, sy, 0.0);
            for b in &step_boxes {
                sx = b.calculate_x_offset(&bb, sx);
            }
            bb = bb.offset(sx, 0.0, 0.0);
            for b in &step_boxes {
                sz = b.calculate_z_offset(&bb, sz);
            }
            bb = bb.offset(0.0, 0.0, sz);

            let mut down_y = -(self.step_height as f64);
            for b in &step_boxes {
                down_y = b.calculate_y_offset(&bb, down_y);
            }
            bb = bb.offset(0.0, down_y, 0.0);

            if saved_x * saved_x + saved_z * saved_z >= sx * sx + sz * sz {
                bb = saved_bb;
                x = saved_x;
                y = saved_y;
                z = saved_z;
            }
        }

        self.x = (bb.min_x + bb.max_x) * 0.5;
        self.y = bb.min_y;
        self.z = (bb.min_z + bb.max_z) * 0.5;
        self.on_ground = orig_y != y && orig_y < 0.0;

        if orig_x != x {
            self.motion_x = 0.0;
        }
        if orig_y != y {
            self.motion_y = 0.0;
        }
        if orig_z != z {
            self.motion_z = 0.0;
        }
    }
}
