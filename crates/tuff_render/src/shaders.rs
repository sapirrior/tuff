pub const UI_WGSL: &str = r#"
struct UiUniforms {
    screen_size: vec2<f32>,
    _pad: vec2<f32>,
};

@group(0) @binding(0)
var<uniform> ui: UiUniforms;

@group(1) @binding(0)
var t_tex: texture_2d<f32>;

@group(1) @binding(1)
var s_tex: sampler;

struct VertexIn {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
};

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    let ndc_x = (in.pos.x / ui.screen_size.x) * 2.0 - 1.0;
    let ndc_y = 1.0 - (in.pos.y / ui.screen_size.y) * 2.0;
    out.clip_pos = vec4<f32>(ndc_x, ndc_y, 0.0, 1.0);
    out.uv = in.uv;
    out.color = in.color;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let texel = textureSample(t_tex, s_tex, in.uv);
    let out_col = texel * in.color;
    if (out_col.a < 0.01) {
        discard;
    }
    return out_col;
}
"#;

pub const PLAYER_WGSL: &str = r#"
struct PlayerUniforms {
    mvp: mat4x4<f32>,
    light_dir: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u_player: PlayerUniforms;

@group(1) @binding(0)
var t_skin: texture_2d<f32>;

@group(1) @binding(1)
var s_skin: sampler;

struct VertexIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) uv: vec2<f32>,
};

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.clip_pos = u_player.mvp * vec4<f32>(in.pos, 1.0);
    out.normal = in.normal;
    out.uv = in.uv;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let texel = textureSample(t_skin, s_skin, in.uv);
    if (texel.a < 0.1) {
        discard;
    }
    let ndotl = max(dot(normalize(in.normal), normalize(u_player.light_dir.xyz)), 0.0);
    let shade = 0.62 + 0.38 * ndotl;
    return vec4<f32>(texel.rgb * shade, texel.a);
}
"#;

pub const WORLD_WGSL: &str = r#"
struct WorldUniforms {
    view_proj: mat4x4<f32>,
    fog_color: vec4<f32>,
    cam_pos: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u_world: WorldUniforms;

@group(1) @binding(0)
var t_atlas: texture_2d<f32>;

@group(1) @binding(1)
var s_atlas: sampler;

struct VertexIn {
    @location(0) pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec3<f32>,
};

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec3<f32>,
    @location(2) world_pos: vec3<f32>,
};

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.clip_pos = u_world.view_proj * vec4<f32>(in.pos, 1.0);
    out.uv = in.uv;
    out.color = in.color;
    out.world_pos = in.pos;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let texel = textureSample(t_atlas, s_atlas, in.uv);
    if (texel.a < 0.1) {
        discard;
    }
    let lit = texel.rgb * in.color;
    let dist = distance(in.world_pos, u_world.cam_pos.xyz);
    let fog = clamp((dist - 88.0) / 40.0, 0.0, 1.0);
    let rgb = mix(lit, u_world.fog_color.rgb, fog);
    return vec4<f32>(rgb, texel.a);
}
"#;

pub const PANORAMA_WGSL: &str = r#"
struct PanoramaUniforms {
    view_proj: mat4x4<f32>,
};

@group(0) @binding(0)
var<uniform> u_pano: PanoramaUniforms;

@group(1) @binding(0)
var t_face: texture_2d<f32>;

@group(1) @binding(1)
var s_face: sampler;

struct VertexIn {
    @location(0) pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
};

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.clip_pos = u_pano.view_proj * vec4<f32>(in.pos, 1.0);
    out.uv = in.uv;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    return textureSample(t_face, s_face, in.uv);
}
"#;
