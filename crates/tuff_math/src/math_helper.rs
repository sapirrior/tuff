use std::sync::LazyLock;

static SIN_TABLE: LazyLock<[f32; 65536]> = LazyLock::new(|| {
    let mut table = [0.0f32; 65536];
    for (i, slot) in table.iter_mut().enumerate() {
        *slot = ((i as f64) * std::f64::consts::PI * 2.0 / 65536.0).sin() as f32;
    }
    table
});

#[inline]
pub fn mc_sin(value: f32) -> f32 {
    let idx = ((value * 10430.378) as i32) & 65535;
    SIN_TABLE[idx as usize]
}

#[inline]
pub fn mc_cos(value: f32) -> f32 {
    let idx = ((value * 10430.378 + 16384.0) as i32) & 65535;
    SIN_TABLE[idx as usize]
}

#[inline]
pub fn floor_double(value: f64) -> i32 {
    let i = value as i32;
    if value < i as f64 { i - 1 } else { i }
}

#[inline]
pub fn wrap_angle_to_180(mut value: f32) -> f32 {
    value %= 360.0;
    if value >= 180.0 {
        value -= 360.0;
    }
    if value < -180.0 {
        value += 360.0;
    }
    value
}
