use crate::chunk_mesher::{WorldVertex, build_chunk_mesh};
use crate::player_model::{PlayerVertex, build_cape_mesh, build_player_mesh};
use crate::shaders::{PANORAMA_WGSL, PLAYER_WGSL, UI_WGSL, WORLD_WGSL};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};
use tuff_assets::{BlockAtlas, CoreAssets, RgbaTexture};
use tuff_math::{Mat4, Vec3};
use tuff_world::chunk::World;
use wgpu::util::DeviceExt;
use winit::window::Window;

/// Minimal blocking future executor so we don't need `pollster` or `tokio`.
fn block_on<F: Future>(fut: F) -> F::Output {
    fn raw_waker(thread: *const std::thread::Thread) -> RawWaker {
        const VTABLE: RawWakerVTable = RawWakerVTable::new(
            |ptr| raw_waker(ptr.cast()),
            |ptr| unsafe { (*ptr.cast::<std::thread::Thread>()).unpark() },
            |ptr| unsafe { (*ptr.cast::<std::thread::Thread>()).unpark() },
            |_| {},
        );
        RawWaker::new(thread.cast(), &VTABLE)
    }

    let current = std::thread::current();
    let waker = unsafe { Waker::from_raw(raw_waker(&current)) };
    let mut cx = Context::from_waker(&waker);
    let mut pinned = Box::pin(fut);
    loop {
        match Pin::as_mut(&mut pinned).poll(&mut cx) {
            Poll::Ready(val) => return val,
            Poll::Pending => std::thread::park(),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct UiVertex {
    pos: [f32; 2],
    uv: [f32; 2],
    color: [f32; 4],
}

impl UiVertex {
    fn as_bytes(slice: &[Self]) -> &[u8] {
        unsafe {
            std::slice::from_raw_parts(
                slice.as_ptr().cast::<u8>(),
                std::mem::size_of_val(slice),
            )
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct UiUniforms {
    screen_size: [f32; 2],
    _pad: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PlayerUniforms {
    mvp: [[f32; 4]; 4],
    light_dir: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct WorldUniforms {
    view_proj: [[f32; 4]; 4],
    fog_color: [f32; 4],
    cam_pos: [f32; 4],
}

pub struct GpuTexture {
    bind_group: wgpu::BindGroup,
}

#[derive(Clone, Copy)]
pub struct RemotePlayerDraw {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
    pub pitch: f32,
}

#[derive(Clone, Copy)]
struct UiBatch {
    tex_id: usize,
    start: u32,
    count: u32,
}

pub struct TuffRenderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    depth_view: wgpu::TextureView,

    ui_pipeline: wgpu::RenderPipeline,
    ui_uniform_buf: wgpu::Buffer,
    ui_uniform_bg: wgpu::BindGroup,
    tex_bgl: wgpu::BindGroupLayout,
    nearest_sampler: wgpu::Sampler,

    player_pipeline: wgpu::RenderPipeline,
    player_uniform_buf: wgpu::Buffer,
    player_uniform_bg: wgpu::BindGroup,

    world_pipeline: wgpu::RenderPipeline,
    world_uniform_buf: wgpu::Buffer,
    world_uniform_bg: wgpu::BindGroup,
    atlas_tex: Option<usize>,
    chunk_meshes: HashMap<(i32, i32), (wgpu::Buffer, u32)>,

    pano_pipeline: wgpu::RenderPipeline,
    pano_uniform_buf: wgpu::Buffer,
    pano_uniform_bg: wgpu::BindGroup,
    pano_texs: Option<[usize; 6]>,
    linear_sampler: wgpu::Sampler,

    textures: Vec<GpuTexture>,
    white_tex: usize,
    ascii_tex: Option<usize>,
    ascii_widths: [u8; 256],
    widgets_tex: Option<usize>,
    logo_tex: Option<usize>,
    skin_tex: Option<usize>,
    cape_tex: Option<usize>,

    ui_vertices: Vec<UiVertex>,
    ui_batches: Vec<UiBatch>,
}

impl TuffRenderer {
    pub fn new(window: Arc<Window>) -> Result<Self, String> {
        let size = window.inner_size();
        let width = size.width.max(1);
        let height = size.height.max(1);

        let instance = wgpu::Instance::default();
        let surface = instance
            .create_surface(window)
            .map_err(|e| format!("Failed to create wgpu surface: {e}"))?;

        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .map_err(|e| format!("No suitable GPU adapter: {e}"))?;

        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("tuff_device"),
            ..Default::default()
        }))
        .map_err(|e| format!("Failed to create wgpu device: {e}"))?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| matches!(f, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm))
            .unwrap_or(caps.formats[0]);

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width,
            height,
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let depth_view = create_depth_view(&device, width, height);

        let nearest_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("tuff_nearest_sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });

        let ui_uniform_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui_uniform_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let tex_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tex_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let ui_uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ui_uniform_buf"),
            contents: unsafe {
                std::slice::from_raw_parts(
                    (&UiUniforms {
                        screen_size: [width as f32, height as f32],
                        _pad: [0.0; 2],
                    } as *const UiUniforms)
                        .cast::<u8>(),
                    std::mem::size_of::<UiUniforms>(),
                )
            },
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let ui_uniform_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui_uniform_bg"),
            layout: &ui_uniform_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: ui_uniform_buf.as_entire_binding(),
            }],
        });

        let ui_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ui_shader"),
            source: wgpu::ShaderSource::Wgsl(UI_WGSL.into()),
        });

        let ui_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ui_pipeline_layout"),
            bind_group_layouts: &[Some(&ui_uniform_bgl), Some(&tex_bgl)],
            immediate_size: 0,
        });

        let ui_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ui_pipeline"),
            layout: Some(&ui_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &ui_shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<UiVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x2,
                        1 => Float32x2,
                        2 => Float32x4
                    ],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &ui_shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let player_uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("player_uniform_buf"),
            contents: &[0u8; std::mem::size_of::<PlayerUniforms>()],
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let player_uniform_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("player_uniform_bg"),
            layout: &ui_uniform_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: player_uniform_buf.as_entire_binding(),
            }],
        });

        let player_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("player_shader"),
            source: wgpu::ShaderSource::Wgsl(PLAYER_WGSL.into()),
        });

        let player_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("player_pipeline"),
            layout: Some(&ui_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &player_shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<PlayerVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3,
                        1 => Float32x3,
                        2 => Float32x2
                    ],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &player_shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth24Plus,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let world_uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("world_uniform_buf"),
            contents: &[0u8; std::mem::size_of::<WorldUniforms>()],
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let world_uniform_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("world_uniform_bg"),
            layout: &ui_uniform_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: world_uniform_buf.as_entire_binding(),
            }],
        });
        let world_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("world_shader"),
            source: wgpu::ShaderSource::Wgsl(WORLD_WGSL.into()),
        });
        let world_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("world_pipeline"),
            layout: Some(&ui_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &world_shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<WorldVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3,
                        1 => Float32x2,
                        2 => Float32x3
                    ],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &world_shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth24Plus,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("tuff_linear_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let pano_uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("pano_uniform_buf"),
            contents: &[0u8; 64],
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let pano_uniform_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pano_uniform_bg"),
            layout: &ui_uniform_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: pano_uniform_buf.as_entire_binding(),
            }],
        });
        let pano_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("pano_shader"),
            source: wgpu::ShaderSource::Wgsl(PANORAMA_WGSL.into()),
        });
        let pano_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("pano_pipeline"),
            layout: Some(&ui_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &pano_shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 20,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &pano_shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let mut renderer = Self {
            surface,
            device,
            queue,
            config,
            depth_view,
            ui_pipeline,
            ui_uniform_buf,
            ui_uniform_bg,
            tex_bgl,
            nearest_sampler,
            player_pipeline,
            player_uniform_buf,
            player_uniform_bg,
            world_pipeline,
            world_uniform_buf,
            world_uniform_bg,
            atlas_tex: None,
            chunk_meshes: HashMap::new(),
            pano_pipeline,
            pano_uniform_buf,
            pano_uniform_bg,
            pano_texs: None,
            linear_sampler,
            textures: Vec::new(),
            white_tex: 0,
            ascii_tex: None,
            ascii_widths: [6u8; 256],
            widgets_tex: None,
            logo_tex: None,
            skin_tex: None,
            cape_tex: None,
            ui_vertices: Vec::new(),
            ui_batches: Vec::new(),
        };

        renderer.white_tex = renderer.upload_rgba(&RgbaTexture {
            width: 1,
            height: 1,
            rgba: vec![255, 255, 255, 255],
        });

        Ok(renderer)
    }

    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        self.depth_view = create_depth_view(&self.device, width, height);
    }

    pub fn set_vsync(&mut self, vsync: bool) {
        self.config.present_mode = if vsync {
            wgpu::PresentMode::AutoVsync
        } else {
            wgpu::PresentMode::AutoNoVsync
        };
        self.surface.configure(&self.device, &self.config);
    }

    pub fn load_core_assets(&mut self, assets: &CoreAssets) {
        self.ascii_tex = Some(self.upload_rgba(&assets.ascii_font));
        self.ascii_widths = assets.ascii_widths;
        self.widgets_tex = Some(self.upload_rgba(&assets.widgets));
        self.logo_tex = Some(self.upload_rgba(&assets.minecraft_logo));
        self.pano_texs = Some([
            self.upload_rgba_linear(&assets.panorama[0]),
            self.upload_rgba_linear(&assets.panorama[1]),
            self.upload_rgba_linear(&assets.panorama[2]),
            self.upload_rgba_linear(&assets.panorama[3]),
            self.upload_rgba_linear(&assets.panorama[4]),
            self.upload_rgba_linear(&assets.panorama[5]),
        ]);
        if self.skin_tex.is_none() {
            self.skin_tex = Some(self.upload_rgba(&assets.steve_skin));
        }
    }

    pub fn set_skin_texture(&mut self, tex: &RgbaTexture) {
        self.skin_tex = Some(self.upload_rgba(tex));
    }

    pub fn set_cape_texture(&mut self, tex: Option<&RgbaTexture>) {
        self.cape_tex = tex.map(|t| self.upload_rgba(t));
    }

    pub fn has_core_assets(&self) -> bool {
        self.ascii_tex.is_some()
    }

    pub fn load_block_atlas(&mut self, atlas: &BlockAtlas) {
        self.atlas_tex = Some(self.upload_rgba(&atlas.texture));
    }

    pub fn clear_world_meshes(&mut self) {
        self.chunk_meshes.clear();
    }

    pub fn rebuild_dirty_chunks(&mut self, world: &mut World, atlas: &BlockAtlas, max_per_frame: usize) {
        let dirty: Vec<(i32, i32)> = world
            .chunks
            .iter()
            .filter(|(_, col)| col.dirty_mesh)
            .map(|(k, _)| *k)
            .take(max_per_frame)
            .collect();

        for (cx, cz) in dirty {
            let verts = build_chunk_mesh(world, cx, cz, atlas);
            if verts.is_empty() {
                self.chunk_meshes.remove(&(cx, cz));
            } else {
                let buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("chunk_vbuf"),
                    contents: WorldVertex::as_bytes(&verts),
                    usage: wgpu::BufferUsages::VERTEX,
                });
                self.chunk_meshes.insert((cx, cz), (buf, verts.len() as u32));
            }
            if let Some(col) = world.chunks.get_mut(&(cx, cz)) {
                col.dirty_mesh = false;
            }
        }
    }

    pub fn render_world_frame(
        &mut self,
        cam_pos: Vec3,
        yaw_deg: f32,
        pitch_deg: f32,
        fov_deg: f32,
        render_distance_chunks: i32,
        remote_players: &[RemotePlayerDraw],
    ) -> Result<(), String> {
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            _ => return Ok(()),
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let aspect = (self.config.width as f32 / self.config.height.max(1) as f32).max(0.1);
        let proj = Mat4::perspective_rh(fov_deg.to_radians(), aspect, 0.05, 512.0);
        let yaw_rad = yaw_deg.to_radians();
        let pitch_rad = pitch_deg.to_radians();
        let forward = Vec3::new(
            -yaw_rad.sin() * pitch_rad.cos(),
            -pitch_rad.sin(),
            yaw_rad.cos() * pitch_rad.cos(),
        );
        let view_mat = Mat4::look_at_rh(cam_pos, cam_pos + forward, Vec3::new(0.0, 1.0, 0.0));
        let vp = proj * view_mat;
        let sky = [0.49, 0.69, 1.0, 1.0];
        let uniforms = WorldUniforms {
            view_proj: vp.cols,
            fog_color: sky,
            cam_pos: [cam_pos.x, cam_pos.y, cam_pos.z, 1.0],
        };
        self.queue.write_buffer(&self.world_uniform_buf, 0, unsafe {
            std::slice::from_raw_parts(
                (&uniforms as *const WorldUniforms).cast::<u8>(),
                std::mem::size_of::<WorldUniforms>(),
            )
        });

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("tuff_world_encoder"),
            });

        // Pass 1: 3D World Chunks
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("world_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: sky[0] as f64,
                            g: sky[1] as f64,
                            b: sky[2] as f64,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            if let Some(atlas_id) = self.atlas_tex {
                pass.set_pipeline(&self.world_pipeline);
                pass.set_bind_group(0, &self.world_uniform_bg, &[]);
                pass.set_bind_group(1, &self.textures[atlas_id].bind_group, &[]);
                let cam_cx = (cam_pos.x / 16.0).floor() as i32;
                let cam_cz = (cam_pos.z / 16.0).floor() as i32;
                for (&(cx, cz), (buf, count)) in &self.chunk_meshes {
                    if (cx - cam_cx).abs() <= render_distance_chunks
                        && (cz - cam_cz).abs() <= render_distance_chunks
                    {
                        pass.set_vertex_buffer(0, buf.slice(..));
                        pass.draw(0..*count, 0..1);
                    }
                }
            }

            if let Some(skin_id) = self.skin_tex
                && !remote_players.is_empty()
            {
                let pu = PlayerUniforms {
                    mvp: vp.cols,
                    light_dir: [0.35, 0.75, 0.85, 0.0],
                };
                self.queue.write_buffer(&self.player_uniform_buf, 0, unsafe {
                    std::slice::from_raw_parts(
                        (&pu as *const PlayerUniforms).cast::<u8>(),
                        std::mem::size_of::<PlayerUniforms>(),
                    )
                });
                pass.set_pipeline(&self.player_pipeline);
                pass.set_bind_group(0, &self.player_uniform_bg, &[]);
                pass.set_bind_group(1, &self.textures[skin_id].bind_group, &[]);
                for rp in remote_players {
                    let mut verts = build_player_mesh(
                        false,
                        -rp.yaw.to_radians() + std::f32::consts::PI,
                        0.0,
                        rp.pitch.to_radians(),
                        0.0,
                    );
                    for v in &mut verts {
                        v.pos[0] += rp.x;
                        v.pos[1] += rp.y;
                        v.pos[2] += rp.z;
                    }
                    let vbuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("remote_player_vbuf"),
                        contents: PlayerVertex::as_bytes(&verts),
                        usage: wgpu::BufferUsages::VERTEX,
                    });
                    pass.set_vertex_buffer(0, vbuf.slice(..));
                    pass.draw(0..verts.len() as u32, 0..1);
                }
            }
        }

        // Pass 2: 2D HUD overlay (crosshair, debug text, chat)
        if !self.ui_vertices.is_empty() {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hud_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let vbuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("hud_vbuf"),
                contents: UiVertex::as_bytes(&self.ui_vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
            pass.set_pipeline(&self.ui_pipeline);
            pass.set_bind_group(0, &self.ui_uniform_bg, &[]);
            pass.set_vertex_buffer(0, vbuf.slice(..));
            for batch in &self.ui_batches {
                pass.set_bind_group(1, &self.textures[batch.tex_id].bind_group, &[]);
                pass.draw(batch.start..(batch.start + batch.count), 0..1);
            }
        }

        self.queue.submit(Some(encoder.finish()));
        self.queue.present(frame);
        Ok(())
    }

    fn upload_rgba(&mut self, tex: &RgbaTexture) -> usize {
        self.upload_rgba_with_sampler(tex, false)
    }

    fn upload_rgba_linear(&mut self, tex: &RgbaTexture) -> usize {
        self.upload_rgba_with_sampler(tex, true)
    }

    fn upload_rgba_with_sampler(&mut self, tex: &RgbaTexture, linear: bool) -> usize {
        let size = wgpu::Extent3d {
            width: tex.width,
            height: tex.height,
            depth_or_array_layers: 1,
        };
        let gpu_tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("tuff_tex"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &gpu_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &tex.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * tex.width),
                rows_per_image: Some(tex.height),
            },
            size,
        );
        let view = gpu_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tuff_tex_bg"),
            layout: &self.tex_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(if linear {
                        &self.linear_sampler
                    } else {
                        &self.nearest_sampler
                    }),
                },
            ],
        });
        let id = self.textures.len();
        self.textures.push(GpuTexture { bind_group });
        id
    }

    pub fn begin_frame(&mut self) {
        self.ui_vertices.clear();
        self.ui_batches.clear();
        let u = UiUniforms {
            screen_size: [self.config.width as f32, self.config.height as f32],
            _pad: [0.0; 2],
        };
        self.queue.write_buffer(&self.ui_uniform_buf, 0, unsafe {
            std::slice::from_raw_parts(
                (&u as *const UiUniforms).cast::<u8>(),
                std::mem::size_of::<UiUniforms>(),
            )
        });
    }

    fn push_quad(&mut self, tex_id: usize, x: f32, y: f32, w: f32, h: f32, uv: [f32; 4], color: [f32; 4]) {
        let start = self.ui_vertices.len() as u32;
        let [u0, v0, u1, v1] = uv;
        self.ui_vertices.extend_from_slice(&[
            UiVertex { pos: [x, y], uv: [u0, v0], color },
            UiVertex { pos: [x + w, y], uv: [u1, v0], color },
            UiVertex { pos: [x + w, y + h], uv: [u1, v1], color },
            UiVertex { pos: [x, y], uv: [u0, v0], color },
            UiVertex { pos: [x + w, y + h], uv: [u1, v1], color },
            UiVertex { pos: [x, y + h], uv: [u0, v1], color },
        ]);
        if let Some(last) = self.ui_batches.last_mut()
            && last.tex_id == tex_id
        {
            last.count += 6;
        } else {
            self.ui_batches.push(UiBatch {
                tex_id,
                start,
                count: 6,
            });
        }
    }

    pub fn draw_rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
        self.push_quad(self.white_tex, x, y, w, h, [0.0, 0.0, 1.0, 1.0], color);
    }

    pub fn draw_gradient_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        top_color: [f32; 4],
        bottom_color: [f32; 4],
    ) {
        let start = self.ui_vertices.len() as u32;
        self.ui_vertices.extend_from_slice(&[
            UiVertex { pos: [x, y], uv: [0.0, 0.0], color: top_color },
            UiVertex { pos: [x + w, y], uv: [1.0, 0.0], color: top_color },
            UiVertex { pos: [x + w, y + h], uv: [1.0, 1.0], color: bottom_color },
            UiVertex { pos: [x, y], uv: [0.0, 0.0], color: top_color },
            UiVertex { pos: [x + w, y + h], uv: [1.0, 1.0], color: bottom_color },
            UiVertex { pos: [x, y + h], uv: [0.0, 1.0], color: bottom_color },
        ]);
        if let Some(last) = self.ui_batches.last_mut()
            && last.tex_id == self.white_tex
        {
            last.count += 6;
        } else {
            self.ui_batches.push(UiBatch {
                tex_id: self.white_tex,
                start,
                count: 6,
            });
        }
    }

    /// Draws the player's 2D front-facing 1.8.9 skin (and cape if present) centered in `(x, y, w, h)`.
    pub fn draw_2d_skin(&mut self, x: f32, y: f32, w: f32, h: f32, is_slim: bool) {
        let px = (w / 20.0).min(h / 34.0);
        let cx = x + w * 0.5;
        let top = y + (h - 32.0 * px) * 0.5;

        if let Some(cape_id) = self.cape_tex {
            // Subtle cape peek behind shoulders/legs (64x32 UV: front 1..11, 1..17)
            self.push_quad(
                cape_id,
                cx - 5.5 * px,
                top + 8.5 * px,
                11.0 * px,
                17.0 * px,
                [1.0 / 64.0, 1.0 / 32.0, 11.0 / 64.0, 17.0 / 32.0],
                [0.85, 0.85, 0.85, 1.0],
            );
        }

        let Some(skin_id) = self.skin_tex else {
            return;
        };
        let arm_w = if is_slim { 3.0 } else { 4.0 };
        let arm_u_r = if is_slim { 44.0 } else { 44.0 };
        let arm_u_l = if is_slim { 36.0 } else { 36.0 };

        // Head (8x8 at UV 8..16, 8..16) + Hat (40..48, 8..16)
        self.push_quad(skin_id, cx - 4.0 * px, top, 8.0 * px, 8.0 * px, [8.0 / 64.0, 8.0 / 64.0, 16.0 / 64.0, 16.0 / 64.0], [1.0; 4]);
        self.push_quad(skin_id, cx - 4.3 * px, top - 0.3 * px, 8.6 * px, 8.6 * px, [40.0 / 64.0, 8.0 / 64.0, 48.0 / 64.0, 16.0 / 64.0], [1.0; 4]);

        // Torso (8x12 at UV 20..28, 20..32) + Jacket (20..28, 36..48)
        self.push_quad(skin_id, cx - 4.0 * px, top + 8.0 * px, 8.0 * px, 12.0 * px, [20.0 / 64.0, 20.0 / 64.0, 28.0 / 64.0, 32.0 / 64.0], [1.0; 4]);
        self.push_quad(skin_id, cx - 4.15 * px, top + 7.9 * px, 8.3 * px, 12.2 * px, [20.0 / 64.0, 36.0 / 64.0, 28.0 / 64.0, 48.0 / 64.0], [1.0; 4]);

        // Right arm (viewer's left) & Left arm (viewer's right)
        self.push_quad(skin_id, cx - (4.0 + arm_w) * px, top + 8.0 * px, arm_w * px, 12.0 * px, [arm_u_r / 64.0, 20.0 / 64.0, (arm_u_r + arm_w) / 64.0, 32.0 / 64.0], [1.0; 4]);
        self.push_quad(skin_id, cx + 4.0 * px, top + 8.0 * px, arm_w * px, 12.0 * px, [arm_u_l / 64.0, 52.0 / 64.0, (arm_u_l + arm_w) / 64.0, 64.0 / 64.0], [1.0; 4]);

        // Right leg & Left leg
        self.push_quad(skin_id, cx - 4.0 * px, top + 20.0 * px, 4.0 * px, 12.0 * px, [4.0 / 64.0, 20.0 / 64.0, 8.0 / 64.0, 32.0 / 64.0], [1.0; 4]);
        self.push_quad(skin_id, cx, top + 20.0 * px, 4.0 * px, 12.0 * px, [20.0 / 64.0, 52.0 / 64.0, 24.0 / 64.0, 64.0 / 64.0], [1.0; 4]);
    }

    pub fn draw_rich_button(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        hovered: bool,
        disabled: bool,
        accent: [f32; 4],
    ) {
        let border = if disabled {
            [0.20, 0.22, 0.26, 0.7]
        } else if hovered {
            accent
        } else {
            [0.32, 0.38, 0.48, 0.75]
        };
        let top = if disabled {
            [0.10, 0.11, 0.14, 0.85]
        } else if hovered {
            [0.18, 0.23, 0.33, 0.96]
        } else {
            [0.13, 0.16, 0.22, 0.92]
        };
        let bot = if disabled {
            [0.08, 0.09, 0.11, 0.85]
        } else if hovered {
            [0.13, 0.17, 0.25, 0.96]
        } else {
            [0.09, 0.11, 0.16, 0.92]
        };
        self.draw_rect(x - 1.0, y - 1.0, w + 2.0, h + 2.0, border);
        self.draw_gradient_rect(x, y, w, h, top, bot);
        if hovered && !disabled {
            self.draw_rect(x, y, 3.0, h, accent);
        }

        let text_color = if disabled {
            [0.52, 0.54, 0.58, 1.0]
        } else if hovered {
            [1.0, 1.0, 1.0, 1.0]
        } else {
            [0.90, 0.92, 0.96, 1.0]
        };
        let scale = (h / 22.0).max(0.8);
        let tw = self.measure_text(label, scale);
        self.draw_text(
            label,
            x + (w - tw) * 0.5,
            y + (h - 8.0 * scale) * 0.5,
            scale,
            text_color,
        );
    }

    pub fn draw_panel(&mut self, x: f32, y: f32, w: f32, h: f32, border: [f32; 4]) {
        self.draw_rect(x - 1.0, y - 1.0, w + 2.0, h + 2.0, border);
        self.draw_gradient_rect(
            x,
            y,
            w,
            h,
            [0.07, 0.09, 0.13, 0.88],
            [0.05, 0.06, 0.09, 0.92],
        );
    }

    pub fn draw_signal_bars(&mut self, x: f32, y: f32, s: f32, latency_ms: u64, online: bool) {
        let bars = if !online {
            0
        } else if latency_ms < 80 {
            5
        } else if latency_ms < 150 {
            4
        } else if latency_ms < 250 {
            3
        } else if latency_ms < 400 {
            2
        } else {
            1
        };
        let active_col = if bars >= 4 {
            [0.32, 0.88, 0.42, 1.0]
        } else if bars >= 2 {
            [0.95, 0.78, 0.25, 1.0]
        } else {
            [0.92, 0.30, 0.30, 1.0]
        };
        for i in 0..5 {
            let bh = (4.0 + i as f32 * 2.4) * s;
            let bx = x + i as f32 * 3.5 * s;
            let by = y + (14.0 * s - bh);
            let col = if i < bars {
                active_col
            } else {
                [0.25, 0.28, 0.34, 0.7]
            };
            self.draw_rect(bx, by, 2.4 * s, bh, col);
        }
    }

    pub fn draw_minecraft_logo(&mut self, cx: f32, top_y: f32, scale: f32) {
        let Some(logo_tex) = self.logo_tex else {
            return;
        };
        // Vanilla 1.8.9 splits minecraft.png into "MINE" (155x44) and "CRAFT" (155x44 at y=45)
        let total_w = 274.0 * scale;
        let x0 = cx - total_w * 0.5;
        self.push_quad(
            logo_tex,
            x0,
            top_y,
            155.0 * scale,
            44.0 * scale,
            [0.0, 0.0, 155.0 / 256.0, 44.0 / 256.0],
            [1.0; 4],
        );
        self.push_quad(
            logo_tex,
            x0 + 155.0 * scale,
            top_y,
            119.0 * scale,
            44.0 * scale,
            [0.0, 45.0 / 256.0, 119.0 / 256.0, 89.0 / 256.0],
            [1.0; 4],
        );
    }

    pub fn draw_vanilla_button(&mut self, x: f32, y: f32, w: f32, h: f32, label: &str, hovered: bool, disabled: bool) {
        if let Some(widgets) = self.widgets_tex {
            let v_row = if disabled {
                46.0
            } else if hovered {
                86.0
            } else {
                66.0
            };
            let half = w * 0.5;
            let u_half = (w * 0.5).min(100.0);
            self.push_quad(
                widgets,
                x,
                y,
                half,
                h,
                [0.0, v_row / 256.0, u_half / 256.0, (v_row + 20.0) / 256.0],
                [1.0; 4],
            );
            self.push_quad(
                widgets,
                x + half,
                y,
                half,
                h,
                [(200.0 - u_half) / 256.0, v_row / 256.0, 200.0 / 256.0, (v_row + 20.0) / 256.0],
                [1.0; 4],
            );
        } else {
            let bg = if hovered {
                [0.35, 0.42, 0.60, 0.95]
            } else {
                [0.24, 0.24, 0.28, 0.95]
            };
            self.draw_rect(x, y, w, h, bg);
        }

        let text_color = if disabled {
            [0.62, 0.62, 0.62, 1.0]
        } else if hovered {
            [1.0, 1.0, 0.63, 1.0]
        } else {
            [0.92, 0.92, 0.92, 1.0]
        };
        let scale = (h / 20.0).max(1.0);
        let tw = self.measure_text(label, scale);
        self.draw_text(
            label,
            x + (w - tw) * 0.5,
            y + (h - 8.0 * scale) * 0.5,
            scale,
            text_color,
        );
    }

    pub fn measure_text(&self, text: &str, scale: f32) -> f32 {
        let mut w = 0.0;
        for b in text.bytes() {
            w += self.ascii_widths[b as usize] as f32 * scale;
        }
        w
    }

    pub fn draw_text(&mut self, text: &str, mut x: f32, y: f32, scale: f32, color: [f32; 4]) {
        let Some(ascii) = self.ascii_tex else {
            return;
        };
        let shadow = [color[0] * 0.25, color[1] * 0.25, color[2] * 0.25, color[3]];
        for b in text.bytes() {
            let col = (b % 16) as f32 / 16.0;
            let row = (b / 16) as f32 / 16.0;
            let uv = [col, row, col + 1.0 / 16.0, row + 1.0 / 16.0];
            let ch_w = 8.0 * scale;
            let ch_h = 8.0 * scale;
            if b != b' ' {
                self.push_quad(ascii, x + scale, y + scale, ch_w, ch_h, uv, shadow);
                self.push_quad(ascii, x, y, ch_w, ch_h, uv, color);
            }
            x += self.ascii_widths[b as usize] as f32 * scale;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_frame(
        &mut self,
        clear_color: [f64; 4],
        player_viewport: Option<[f32; 4]>,
        is_slim: bool,
        body_yaw: f32,
        head_yaw: f32,
        head_pitch: f32,
        idle_time: f32,
    ) -> Result<(), String> {
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            _ => return Ok(()),
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("tuff_frame_encoder"),
            });

        // Pass 1: Clear + optional 1.8.9 Panorama + 2D UI
        let pano_vp = if player_viewport.is_none() && self.pano_texs.is_some() {
            let aspect = (self.config.width as f32 / self.config.height.max(1) as f32).max(0.1);
            let proj = Mat4::perspective_rh(85.0_f32.to_radians(), aspect, 0.05, 10.0);
            let rot = Mat4::from_rotation_x((idle_time * 0.08).sin() * 0.08)
                * Mat4::from_rotation_y(idle_time * 0.06);
            Some(proj * rot)
        } else {
            None
        };

        if let Some(vp) = pano_vp {
            self.queue.write_buffer(&self.pano_uniform_buf, 0, vp.as_bytes());
        }

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ui_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: clear_color[0],
                            g: clear_color[1],
                            b: clear_color[2],
                            a: clear_color[3],
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            if let (Some(_), Some(pano_ids)) = (pano_vp, self.pano_texs) {
                let faces: [([f32; 3], [f32; 3], [f32; 3], [f32; 3]); 6] = [
                    // 0: +Z front, 1: +X right, 2: -Z back, 3: -X left, 4: +Y top, 5: -Y bottom
                    ([-1.0, 1.0, -1.0], [1.0, 1.0, -1.0], [1.0, -1.0, -1.0], [-1.0, -1.0, -1.0]),
                    ([1.0, 1.0, -1.0], [1.0, 1.0, 1.0], [1.0, -1.0, 1.0], [1.0, -1.0, -1.0]),
                    ([1.0, 1.0, 1.0], [-1.0, 1.0, 1.0], [-1.0, -1.0, 1.0], [1.0, -1.0, 1.0]),
                    ([-1.0, 1.0, 1.0], [-1.0, 1.0, -1.0], [-1.0, -1.0, -1.0], [-1.0, -1.0, 1.0]),
                    ([-1.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, -1.0], [-1.0, 1.0, -1.0]),
                    ([-1.0, -1.0, -1.0], [1.0, -1.0, -1.0], [1.0, -1.0, 1.0], [-1.0, -1.0, 1.0]),
                ];
                let mut pano_verts = Vec::with_capacity(36 * 5);
                for (p0, p1, p2, p3) in faces {
                    for (p, uv) in [(p0, [0.0, 0.0]), (p1, [1.0, 0.0]), (p2, [1.0, 1.0]), (p0, [0.0, 0.0]), (p2, [1.0, 1.0]), (p3, [0.0, 1.0])] {
                        pano_verts.extend_from_slice(&p);
                        pano_verts.extend_from_slice(&uv);
                    }
                }
                let pbuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("pano_vbuf"),
                    contents: unsafe {
                        std::slice::from_raw_parts(
                            pano_verts.as_ptr().cast::<u8>(),
                            pano_verts.len() * std::mem::size_of::<f32>(),
                        )
                    },
                    usage: wgpu::BufferUsages::VERTEX,
                });
                pass.set_pipeline(&self.pano_pipeline);
                pass.set_bind_group(0, &self.pano_uniform_bg, &[]);
                pass.set_vertex_buffer(0, pbuf.slice(..));
                for (i, tex_id) in pano_ids.iter().enumerate() {
                    pass.set_bind_group(1, &self.textures[*tex_id].bind_group, &[]);
                    let start = (i * 6) as u32;
                    pass.draw(start..(start + 6), 0..1);
                }
            }

            if !self.ui_vertices.is_empty() {
                let vbuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("ui_vbuf"),
                    contents: UiVertex::as_bytes(&self.ui_vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                });
                pass.set_pipeline(&self.ui_pipeline);
                pass.set_bind_group(0, &self.ui_uniform_bg, &[]);
                pass.set_vertex_buffer(0, vbuf.slice(..));
                for batch in &self.ui_batches {
                    pass.set_bind_group(1, &self.textures[batch.tex_id].bind_group, &[]);
                    pass.draw(batch.start..(batch.start + batch.count), 0..1);
                }
            }
        }

        // Pass 2: 3D Skin + Cape Preview
        if let (Some(vp), Some(skin_id)) = (player_viewport, self.skin_tex) {
            let aspect = (vp[2] / vp[3].max(1.0)).max(0.1);
            let proj = Mat4::perspective_rh(40.0_f32.to_radians(), aspect, 0.1, 20.0);
            let view_mat = Mat4::look_at_rh(
                Vec3::new(0.0, 1.05, 3.3),
                Vec3::new(0.0, 1.0, 0.0),
                Vec3::new(0.0, 1.0, 0.0),
            );
            let mvp = proj * view_mat;
            let uniforms = PlayerUniforms {
                mvp: mvp.cols,
                light_dir: [0.35, 0.75, 0.85, 0.0],
            };
            self.queue.write_buffer(&self.player_uniform_buf, 0, unsafe {
                std::slice::from_raw_parts(
                    (&uniforms as *const PlayerUniforms).cast::<u8>(),
                    std::mem::size_of::<PlayerUniforms>(),
                )
            });

            let player_verts = build_player_mesh(is_slim, body_yaw, head_yaw, head_pitch, idle_time);
            let player_vbuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("player_vbuf"),
                contents: PlayerVertex::as_bytes(&player_verts),
                usage: wgpu::BufferUsages::VERTEX,
            });

            let cape_vbuf = self.cape_tex.map(|_| {
                let cv = build_cape_mesh(body_yaw, idle_time);
                (
                    self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("cape_vbuf"),
                        contents: PlayerVertex::as_bytes(&cv),
                        usage: wgpu::BufferUsages::VERTEX,
                    }),
                    cv.len() as u32,
                )
            });

            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("player_3d_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            pass.set_viewport(vp[0], vp[1], vp[2], vp[3], 0.0, 1.0);
            pass.set_pipeline(&self.player_pipeline);
            pass.set_bind_group(0, &self.player_uniform_bg, &[]);
            pass.set_bind_group(1, &self.textures[skin_id].bind_group, &[]);
            pass.set_vertex_buffer(0, player_vbuf.slice(..));
            pass.draw(0..player_verts.len() as u32, 0..1);

            if let (Some(cape_id), Some((cvbuf, clen))) = (self.cape_tex, cape_vbuf) {
                pass.set_bind_group(1, &self.textures[cape_id].bind_group, &[]);
                pass.set_vertex_buffer(0, cvbuf.slice(..));
                pass.draw(0..clen, 0..1);
            }
        }

        self.queue.submit(Some(encoder.finish()));
        self.queue.present(frame);
        Ok(())
    }
}

fn create_depth_view(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("tuff_depth"),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth24Plus,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    tex.create_view(&wgpu::TextureViewDescriptor::default())
}
