/// Exact 1.8.9 `AxisAlignedBB` in double precision (`f64`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxisAlignedBb {
    pub min_x: f64,
    pub min_y: f64,
    pub min_z: f64,
    pub max_x: f64,
    pub max_y: f64,
    pub max_z: f64,
}

impl AxisAlignedBb {
    pub const fn new(
        min_x: f64,
        min_y: f64,
        min_z: f64,
        max_x: f64,
        max_y: f64,
        max_z: f64,
    ) -> Self {
        Self {
            min_x,
            min_y,
            min_z,
            max_x,
            max_y,
            max_z,
        }
    }

    pub fn from_player_pos(x: f64, y: f64, z: f64) -> Self {
        let half_w = 0.3;
        Self::new(x - half_w, y, z - half_w, x + half_w, y + 1.8, z + half_w)
    }

    pub fn offset(self, dx: f64, dy: f64, dz: f64) -> Self {
        Self::new(
            self.min_x + dx,
            self.min_y + dy,
            self.min_z + dz,
            self.max_x + dx,
            self.max_y + dy,
            self.max_z + dz,
        )
    }

    pub fn expand(self, x: f64, y: f64, z: f64) -> Self {
        Self::new(
            self.min_x - x,
            self.min_y - y,
            self.min_z - z,
            self.max_x + x,
            self.max_y + y,
            self.max_z + z,
        )
    }

    pub fn add_coord(self, x: f64, y: f64, z: f64) -> Self {
        let mut bb = self;
        if x < 0.0 {
            bb.min_x += x;
        } else if x > 0.0 {
            bb.max_x += x;
        }
        if y < 0.0 {
            bb.min_y += y;
        } else if y > 0.0 {
            bb.max_y += y;
        }
        if z < 0.0 {
            bb.min_z += z;
        } else if z > 0.0 {
            bb.max_z += z;
        }
        bb
    }

    pub fn calculate_x_offset(&self, other: &Self, mut offset_x: f64) -> f64 {
        if other.max_y > self.min_y
            && other.min_y < self.max_y
            && other.max_z > self.min_z
            && other.min_z < self.max_z
        {
            if offset_x > 0.0 && other.max_x <= self.min_x {
                let d = self.min_x - other.max_x;
                if d < offset_x {
                    offset_x = d;
                }
            } else if offset_x < 0.0 && other.min_x >= self.max_x {
                let d = self.max_x - other.min_x;
                if d > offset_x {
                    offset_x = d;
                }
            }
        }
        offset_x
    }

    pub fn calculate_y_offset(&self, other: &Self, mut offset_y: f64) -> f64 {
        if other.max_x > self.min_x
            && other.min_x < self.max_x
            && other.max_z > self.min_z
            && other.min_z < self.max_z
        {
            if offset_y > 0.0 && other.max_y <= self.min_y {
                let d = self.min_y - other.max_y;
                if d < offset_y {
                    offset_y = d;
                }
            } else if offset_y < 0.0 && other.min_y >= self.max_y {
                let d = self.max_y - other.min_y;
                if d > offset_y {
                    offset_y = d;
                }
            }
        }
        offset_y
    }

    pub fn calculate_z_offset(&self, other: &Self, mut offset_z: f64) -> f64 {
        if other.max_x > self.min_x
            && other.min_x < self.max_x
            && other.max_y > self.min_y
            && other.min_y < self.max_y
        {
            if offset_z > 0.0 && other.max_z <= self.min_z {
                let d = self.min_z - other.max_z;
                if d < offset_z {
                    offset_z = d;
                }
            } else if offset_z < 0.0 && other.min_z >= self.max_z {
                let d = self.max_z - other.min_z;
                if d > offset_z {
                    offset_z = d;
                }
            }
        }
        offset_z
    }

    pub fn intersects_with(&self, other: &Self) -> bool {
        other.max_x > self.min_x
            && other.min_x < self.max_x
            && other.max_y > self.min_y
            && other.min_y < self.max_y
            && other.max_z > self.min_z
            && other.min_z < self.max_z
    }
}
