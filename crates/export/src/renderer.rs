#[cfg(target_os = "windows")]
use crate::d3d_interop::{D3d12Nv12Consumer, D3d12OutputProducer};
use crate::decoder::{DecodedSourceFrame, SourceChroma};
use render::cursor_atlas::{rasterize_cursor_atlas, VectorCursorAtlas, VectorCursorKind};
use render::{CompositorUniforms, COMMON_COMPOSITOR, PRELUDE_NATIVE};
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::mpsc::{self, Receiver};
use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};

pub const RING_DEPTH: usize = 3;

const MIP_DOWNSAMPLE_WGSL: &str = r#"
@group(0) @binding(0) var src_mip: texture_2d<f32>;
@group(0) @binding(1) var linear_sampler: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_mip(@builtin(vertex_index) idx: u32) -> VsOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let p = positions[idx];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

@fragment
fn fs_mip(in: VsOut) -> @location(0) vec4<f32> {
    let dims = max(vec2<f32>(textureDimensions(src_mip, 0)), vec2<f32>(1.0));
    let half_px = 0.5 / dims;
    let c0 = textureSampleLevel(src_mip, linear_sampler, in.uv + vec2<f32>(-half_px.x, -half_px.y), 0.0);
    let c1 = textureSampleLevel(src_mip, linear_sampler, in.uv + vec2<f32>( half_px.x, -half_px.y), 0.0);
    let c2 = textureSampleLevel(src_mip, linear_sampler, in.uv + vec2<f32>(-half_px.x,  half_px.y), 0.0);
    let c3 = textureSampleLevel(src_mip, linear_sampler, in.uv + vec2<f32>( half_px.x,  half_px.y), 0.0);
    return (c0 + c1 + c2 + c3) * 0.25;
}
"#;

#[derive(Debug)]
pub struct RenderedFrame {
    pub frame_idx: u64,
    pub row_pitch: u32,
    pub bgra: Vec<u8>,
}

struct InflightReadback {
    slot: usize,
    frame_idx: u64,
    rx: Receiver<Result<(), wgpu::BufferAsyncError>>,
}

struct CachedVectorAtlas {
    _texture: wgpu::Texture,
    _view: wgpu::TextureView,
    comp_bg: wgpu::BindGroup,
    rcas_bg: wgpu::BindGroup,
    atlas: VectorCursorAtlas,
}

struct CachedBitmapCursor {
    _texture: wgpu::Texture,
    _view: wgpu::TextureView,
    comp_bg: wgpu::BindGroup,
    rcas_bg: wgpu::BindGroup,
    width: u32,
    height: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct CursorTextureChoice {
    pub uv_rect: [f32; 4],
    pub hotspot_norm_x: f32,
    pub hotspot_norm_y: f32,
    pub is_premultiplied: bool,
    pub base_size_src_px: f32,
}

pub struct NativeExportRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_luid: Option<(i32, u32)>,
    supports_nv12: bool,
    src_width: u32,
    src_height: u32,
    out_width: u32,
    out_height: u32,
    bytes_per_row: u32,
    max_mip: u32,
    src_chroma: SourceChroma,

    linear_sampler: wgpu::Sampler,
    pass0_pipe: wgpu::RenderPipeline,
    mip_pipe: wgpu::RenderPipeline,
    comp_pipe: wgpu::RenderPipeline,
    comp_linear_pipe: wgpu::RenderPipeline,
    rcas_pipe: wgpu::RenderPipeline,

    y_tex: wgpu::Texture,
    uv_tex: wgpu::Texture,
    pass0_bg: wgpu::BindGroup,

    _work_tex: wgpu::Texture,
    work_full_view: wgpu::TextureView,
    work_mip_views: Vec<wgpu::TextureView>,
    mip_bgs: Vec<wgpu::BindGroup>,

    _rcas_linear_tex: wgpu::Texture,
    rcas_linear_view: wgpu::TextureView,
    out_tex: wgpu::Texture,
    out_view: wgpu::TextureView,

    uniform_buf: wgpu::Buffer,
    _bg_tex: wgpu::Texture,
    bg_view: wgpu::TextureView,
    bg_img_dims: (u32, u32, u32),

    overlay_tex: wgpu::Texture,
    overlay_view: wgpu::TextureView,
    overlay_dims: (u32, u32),
    last_overlay_hash: u64,

    webcam_tex: wgpu::Texture,
    webcam_view: wgpu::TextureView,
    webcam_dims: (u32, u32),

    _empty_cursor_tex: wgpu::Texture,
    _empty_cursor_view: wgpu::TextureView,
    comp_linear_bg: wgpu::BindGroup,
    empty_comp_bg: wgpu::BindGroup,
    empty_rcas_bg: wgpu::BindGroup,
    vector_atlases: HashMap<u32, CachedVectorAtlas>,
    bitmap_cursors: HashMap<String, CachedBitmapCursor>,

    readbacks: [wgpu::Buffer; RING_DEPTH],
    next_slot: usize,
    inflight: VecDeque<InflightReadback>,
}

impl NativeExportRenderer {
    pub fn new(
        src_width: u32,
        src_height: u32,
        out_width: u32,
        out_height: u32,
        bg_image_path: Option<&Path>,
    ) -> Result<Self, String> {
        Self::new_with_overlay(
            src_width,
            src_height,
            out_width,
            out_height,
            bg_image_path,
            false,
        )
    }

    pub fn new_with_overlay(
        src_width: u32,
        src_height: u32,
        out_width: u32,
        out_height: u32,
        bg_image_path: Option<&Path>,
        enable_callout_overlay: bool,
    ) -> Result<Self, String> {
        Self::new_with_overlays(
            src_width,
            src_height,
            out_width,
            out_height,
            bg_image_path,
            enable_callout_overlay,
            None,
        )
    }

    pub fn new_with_overlays(
        src_width: u32,
        src_height: u32,
        out_width: u32,
        out_height: u32,
        bg_image_path: Option<&Path>,
        enable_callout_overlay: bool,
        webcam_dims_opt: Option<(u32, u32)>,
    ) -> Result<Self, String> {
        let backends = if cfg!(target_os = "windows") {
            wgpu::Backends::DX12
        } else {
            wgpu::Backends::PRIMARY
        };
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .map_err(|e| format!("wgpu request_adapter failed: {e}"))?;

        let supports_nv12 = adapter
            .features()
            .contains(wgpu::Features::TEXTURE_FORMAT_NV12);
        let required_features = if supports_nv12 {
            wgpu::Features::TEXTURE_FORMAT_NV12
        } else {
            wgpu::Features::empty()
        };

        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("export_wgpu_device"),
            required_features,
            required_limits: wgpu::Limits::default(),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        }))
        .map_err(|e| format!("wgpu request_device failed: {e}"))?;

        #[cfg(target_os = "windows")]
        let adapter_luid = unsafe {
            device.as_hal::<wgpu::hal::api::Dx12>().map(|hal_dev| {
                let luid = hal_dev.raw_device().GetAdapterLuid();
                (luid.HighPart, luid.LowPart)
            })
        };
        #[cfg(not(target_os = "windows"))]
        let adapter_luid: Option<(i32, u32)> = None;

        let linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("export_linear_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        let pass0_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("prelude_native"),
            source: wgpu::ShaderSource::Wgsl(PRELUDE_NATIVE.into()),
        });
        let mip_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("mip_downsample"),
            source: wgpu::ShaderSource::Wgsl(MIP_DOWNSAMPLE_WGSL.into()),
        });
        let comp_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("common_compositor"),
            source: wgpu::ShaderSource::Wgsl(COMMON_COMPOSITOR.into()),
        });

        let pass0_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("pass0_native_pipe"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &pass0_shader,
                entry_point: Some("vs_fullscreen"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &pass0_shader,
                entry_point: Some("fs_pass0_native"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        let mip_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("mip_downsample_pipe"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &mip_shader,
                entry_point: Some("vs_mip"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &mip_shader,
                entry_point: Some("fs_mip"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        let comp_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("compositor_bgra8_pipe"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &comp_shader,
                entry_point: Some("vs_compositor"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &comp_shader,
                entry_point: Some("fs_compositor"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Bgra8Unorm,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        let comp_linear_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("compositor_linear_pipe"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &comp_shader,
                entry_point: Some("vs_compositor"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &comp_shader,
                entry_point: Some("fs_compositor_linear"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        let rcas_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("compositor_rcas_pipe"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &comp_shader,
                entry_point: Some("vs_compositor"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &comp_shader,
                entry_point: Some("fs_rcas"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Bgra8Unorm,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        let (y_tex, uv_tex, pass0_bg) = create_yuv_plane_resources(
            &device,
            &pass0_pipe,
            &linear_sampler,
            src_width,
            src_height,
            SourceChroma::Nv12,
        );

        let mip_count = compute_mip_levels(src_width, src_height);
        let max_mip = mip_count.saturating_sub(1);
        let work_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("work_linear_rgba16f"),
            size: wgpu::Extent3d {
                width: src_width,
                height: src_height,
                depth_or_array_layers: 1,
            },
            mip_level_count: mip_count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let work_full_view = work_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let mut work_mip_views = Vec::with_capacity(mip_count as usize);
        for level in 0..mip_count {
            work_mip_views.push(work_tex.create_view(&wgpu::TextureViewDescriptor {
                base_mip_level: level,
                mip_level_count: Some(1),
                ..Default::default()
            }));
        }
        let mut mip_bgs = Vec::with_capacity(mip_count.saturating_sub(1) as usize);
        let mip_layout = mip_pipe.get_bind_group_layout(0);
        for level in 1..mip_count {
            mip_bgs.push(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("mip_bg"),
                layout: &mip_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(
                            &work_mip_views[(level - 1) as usize],
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&linear_sampler),
                    },
                ],
            }));
        }

        let rcas_linear_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("rcas_linear_rgba16f"),
            size: wgpu::Extent3d {
                width: out_width,
                height: out_height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let rcas_linear_view = rcas_linear_tex.create_view(&Default::default());

        let out_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("export_out_bgra8"),
            size: wgpu::Extent3d {
                width: out_width,
                height: out_height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let out_view = out_tex.create_view(&Default::default());

        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("compositor_uniforms"),
            size: CompositorUniforms::BYTE_SIZE as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let BackgroundTextureResources {
            texture: bg_tex,
            view: bg_view,
            dims: bg_img_dims,
        } = create_background_texture(&device, &queue, bg_image_path)?;

        let (overlay_tex, overlay_view, overlay_dims) = if enable_callout_overlay {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("export_callout_overlay"),
                size: wgpu::Extent3d {
                    width: out_width,
                    height: out_height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let zeros = vec![0u8; (out_width as usize) * (out_height as usize) * 4];
            queue.write_texture(
                tex.as_image_copy(),
                &zeros,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(out_width * 4),
                    rows_per_image: Some(out_height),
                },
                wgpu::Extent3d {
                    width: out_width,
                    height: out_height,
                    depth_or_array_layers: 1,
                },
            );
            let view = tex.create_view(&Default::default());
            (tex, view, (out_width, out_height))
        } else {
            let (tex, view) = create_1x1_rgba_texture(&device, &queue);
            (tex, view, (1, 1))
        };

        let (webcam_tex, webcam_view, webcam_dims) = if let Some((ww, wh)) = webcam_dims_opt {
            let w = ww.max(16);
            let h = wh.max(16);
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("export_webcam_rgba"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let zeros = vec![0u8; (w as usize) * (h as usize) * 4];
            queue.write_texture(
                tex.as_image_copy(),
                &zeros,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(w * 4),
                    rows_per_image: Some(h),
                },
                wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
            let view = tex.create_view(&Default::default());
            (tex, view, (w, h))
        } else {
            let (tex, view) = create_1x1_rgba_texture(&device, &queue);
            (tex, view, (1, 1))
        };

        let (empty_cursor_tex, empty_cursor_view) = create_1x1_rgba_texture(&device, &queue);
        let comp_linear_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("comp_linear_bg"),
            layout: &comp_linear_pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&work_full_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&linear_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: uniform_buf.as_entire_binding(),
                },
            ],
        });
        let (empty_comp_bg, empty_rcas_bg) = create_compositor_bind_groups(
            &device,
            &comp_pipe,
            &rcas_pipe,
            &work_full_view,
            &rcas_linear_view,
            &linear_sampler,
            &uniform_buf,
            &bg_view,
            &empty_cursor_view,
            &overlay_view,
            &webcam_view,
        );

        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let raw_bpr = out_width * 4;
        let bytes_per_row = raw_bpr.div_ceil(align) * align;
        let buf_size = u64::from(bytes_per_row) * u64::from(out_height);
        let readbacks = std::array::from_fn(|i| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(&format!("export_readback_{i}")),
                size: buf_size,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            })
        });

        Ok(Self {
            device,
            queue,
            adapter_luid,
            supports_nv12,
            src_width,
            src_height,
            out_width,
            out_height,
            bytes_per_row,
            max_mip,
            src_chroma: SourceChroma::Nv12,
            linear_sampler,
            pass0_pipe,
            mip_pipe,
            comp_pipe,
            comp_linear_pipe,
            rcas_pipe,
            y_tex,
            uv_tex,
            pass0_bg,
            _work_tex: work_tex,
            work_full_view,
            work_mip_views,
            mip_bgs,
            _rcas_linear_tex: rcas_linear_tex,
            rcas_linear_view,
            out_tex,
            out_view,
            uniform_buf,
            _bg_tex: bg_tex,
            bg_view,
            bg_img_dims,
            overlay_tex,
            overlay_view,
            overlay_dims,
            last_overlay_hash: 0,
            webcam_tex,
            webcam_view,
            webcam_dims,
            _empty_cursor_tex: empty_cursor_tex,
            _empty_cursor_view: empty_cursor_view,
            comp_linear_bg,
            empty_comp_bg,
            empty_rcas_bg,
            vector_atlases: HashMap::new(),
            bitmap_cursors: HashMap::new(),
            readbacks,
            next_slot: 0,
            inflight: VecDeque::with_capacity(RING_DEPTH),
        })
    }

    pub fn max_mip(&self) -> u32 {
        self.max_mip
    }

    pub fn background_image_dims(&self) -> (u32, u32, u32) {
        self.bg_img_dims
    }

    pub fn last_overlay_hash(&self) -> u64 {
        self.last_overlay_hash
    }

    pub fn update_callout_overlay(&mut self, hash: u64, rgba_premul: &[u8]) -> Result<(), String> {
        if hash == self.last_overlay_hash {
            return Ok(());
        }
        let (w, h) = self.overlay_dims;
        let expected = (w as usize) * (h as usize) * 4;
        if rgba_premul.len() != expected {
            return Err(format!(
                "callout overlay byte length {} does not match expected {expected} ({w}x{h})",
                rgba_premul.len()
            ));
        }
        self.queue.write_texture(
            self.overlay_tex.as_image_copy(),
            rgba_premul,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.last_overlay_hash = hash;
        Ok(())
    }

    pub fn upload_webcam_rgba(&mut self, rgba: &[u8]) -> Result<(), String> {
        let (w, h) = self.webcam_dims;
        let expected = (w as usize) * (h as usize) * 4;
        if rgba.len() != expected {
            return Err(format!(
                "webcam RGBA byte length {} does not match expected {expected} ({w}x{h})",
                rgba.len()
            ));
        }
        self.queue.write_texture(
            self.webcam_tex.as_image_copy(),
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        Ok(())
    }

    pub fn adapter_luid(&self) -> Option<(i32, u32)> {
        self.adapter_luid
    }

    pub fn supports_nv12(&self) -> bool {
        self.supports_nv12
    }

    #[cfg(target_os = "windows")]
    pub(crate) fn device(&self) -> &wgpu::Device {
        &self.device
    }

    #[cfg(target_os = "windows")]
    pub(crate) fn pass0_pipe(&self) -> &wgpu::RenderPipeline {
        &self.pass0_pipe
    }

    #[cfg(target_os = "windows")]
    pub(crate) fn linear_sampler(&self) -> &wgpu::Sampler {
        &self.linear_sampler
    }

    pub fn wait_idle(&self) {
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
    }

    pub fn upload_source_frame(&mut self, frame: &DecodedSourceFrame) -> Result<(), String> {
        if frame.width != self.src_width || frame.height != self.src_height {
            return Err(format!(
                "source frame dimensions {}x{} do not match renderer {}x{}",
                frame.width, frame.height, self.src_width, self.src_height
            ));
        }
        if frame.chroma != self.src_chroma {
            let (y_tex, uv_tex, pass0_bg) = create_yuv_plane_resources(
                &self.device,
                &self.pass0_pipe,
                &self.linear_sampler,
                self.src_width,
                self.src_height,
                frame.chroma,
            );
            self.y_tex = y_tex;
            self.uv_tex = uv_tex;
            self.pass0_bg = pass0_bg;
            self.src_chroma = frame.chroma;
        }

        self.queue.write_texture(
            self.y_tex.as_image_copy(),
            &frame.y_plane,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(self.src_width),
                rows_per_image: Some(self.src_height),
            },
            wgpu::Extent3d {
                width: self.src_width,
                height: self.src_height,
                depth_or_array_layers: 1,
            },
        );

        let (uv_w, uv_h) = match frame.chroma {
            SourceChroma::Nv12 => ((self.src_width / 2).max(1), (self.src_height / 2).max(1)),
            SourceChroma::Yuv444 => (self.src_width, self.src_height),
        };
        self.queue.write_texture(
            self.uv_tex.as_image_copy(),
            &frame.uv_plane,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(uv_w * 2),
                rows_per_image: Some(uv_h),
            },
            wgpu::Extent3d {
                width: uv_w,
                height: uv_h,
                depth_or_array_layers: 1,
            },
        );

        self.run_pass0_and_mips(&self.pass0_bg);
        Ok(())
    }

    #[cfg(target_os = "windows")]
    pub(crate) fn upload_shared_nv12_slot(
        &mut self,
        consumer: &mut D3d12Nv12Consumer,
        slot: usize,
        decode_fence_val: u64,
    ) -> Result<u64, String> {
        unsafe {
            let hal_q = self
                .queue
                .as_hal::<wgpu::hal::api::Dx12>()
                .ok_or_else(|| "wgpu queue is not DX12".to_string())?;
            hal_q
                .as_raw()
                .Wait(&consumer.d3d12_decode_done, decode_fence_val)
                .map_err(|e| format!("D3D12 Queue::Wait(decode_done): {e}"))?;
        }

        self.run_pass0_and_mips(&consumer.pass0_bgs[slot]);

        consumer.next_pass0_val += 1;
        let pass0_val = consumer.next_pass0_val;
        unsafe {
            let hal_q = self
                .queue
                .as_hal::<wgpu::hal::api::Dx12>()
                .ok_or_else(|| "wgpu queue is not DX12".to_string())?;
            hal_q
                .as_raw()
                .Signal(&consumer.d3d12_pass0_done, pass0_val)
                .map_err(|e| format!("D3D12 Queue::Signal(pass0_done): {e}"))?;
        }
        Ok(pass0_val)
    }

    fn run_pass0_and_mips(&self, pass0_bg: &wgpu::BindGroup) {
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("pass0_and_mips"),
            });
        {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("pass0_native"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.work_mip_views[0],
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            rp.set_pipeline(&self.pass0_pipe);
            rp.set_bind_group(0, pass0_bg, &[]);
            rp.draw(0..3, 0..1);
        }

        for (i, bg) in self.mip_bgs.iter().enumerate() {
            let dst_level = i + 1;
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("mip_downsample"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.work_mip_views[dst_level],
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            rp.set_pipeline(&self.mip_pipe);
            rp.set_bind_group(0, bg, &[]);
            rp.draw(0..3, 0..1);
        }

        self.queue.submit(Some(enc.finish()));
    }

    pub fn ensure_vector_cursor_bucket(
        &mut self,
        bucket_px: u32,
        kind: VectorCursorKind,
    ) -> Result<CursorTextureChoice, String> {
        if !self.vector_atlases.contains_key(&bucket_px) {
            let atlas = rasterize_cursor_atlas(bucket_px)?;
            let tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("vector_cursor_atlas"),
                size: wgpu::Extent3d {
                    width: atlas.width,
                    height: atlas.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            self.queue.write_texture(
                tex.as_image_copy(),
                &atlas.rgba_premul,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(atlas.width * 4),
                    rows_per_image: Some(atlas.height),
                },
                wgpu::Extent3d {
                    width: atlas.width,
                    height: atlas.height,
                    depth_or_array_layers: 1,
                },
            );
            let view = tex.create_view(&Default::default());
            let (comp_bg, rcas_bg) = create_compositor_bind_groups(
                &self.device,
                &self.comp_pipe,
                &self.rcas_pipe,
                &self.work_full_view,
                &self.rcas_linear_view,
                &self.linear_sampler,
                &self.uniform_buf,
                &self.bg_view,
                &view,
                &self.overlay_view,
                &self.webcam_view,
            );
            self.vector_atlases.insert(
                bucket_px,
                CachedVectorAtlas {
                    _texture: tex,
                    _view: view,
                    comp_bg,
                    rcas_bg,
                    atlas,
                },
            );
        }

        let entry = &self.vector_atlases[&bucket_px];
        let slot = entry.atlas.slot(kind);
        Ok(CursorTextureChoice {
            uv_rect: [slot.uv_x, slot.uv_y, slot.uv_w, slot.uv_h],
            hotspot_norm_x: slot.hotspot_norm_x,
            hotspot_norm_y: slot.hotspot_norm_y,
            is_premultiplied: true,
            base_size_src_px: render::cursor_atlas::VECTOR_CURSOR_VIEWBOX_PX,
        })
    }

    pub fn ensure_bitmap_cursor(
        &mut self,
        key: &str,
        png_path: &Path,
        hotspot_x_px: u32,
        hotspot_y_px: u32,
    ) -> Result<CursorTextureChoice, String> {
        if !self.bitmap_cursors.contains_key(key) {
            let (w, h, rgba) = decode_png_rgba8(png_path)?;
            let tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("bitmap_cursor"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            self.queue.write_texture(
                tex.as_image_copy(),
                &rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(w * 4),
                    rows_per_image: Some(h),
                },
                wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
            let view = tex.create_view(&Default::default());
            let (comp_bg, rcas_bg) = create_compositor_bind_groups(
                &self.device,
                &self.comp_pipe,
                &self.rcas_pipe,
                &self.work_full_view,
                &self.rcas_linear_view,
                &self.linear_sampler,
                &self.uniform_buf,
                &self.bg_view,
                &view,
                &self.overlay_view,
                &self.webcam_view,
            );
            self.bitmap_cursors.insert(
                key.to_string(),
                CachedBitmapCursor {
                    _texture: tex,
                    _view: view,
                    comp_bg,
                    rcas_bg,
                    width: w,
                    height: h,
                },
            );
        }

        let entry = &self.bitmap_cursors[key];
        let w = entry.width.max(1) as f32;
        let h = entry.height.max(1) as f32;
        Ok(CursorTextureChoice {
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            hotspot_norm_x: (hotspot_x_px as f32 / w).clamp(0.0, 1.0),
            hotspot_norm_y: (hotspot_y_px as f32 / h).clamp(0.0, 1.0),
            is_premultiplied: false,
            base_size_src_px: w.max(h),
        })
    }

    pub fn submit_frame(
        &mut self,
        frame_idx: u64,
        uniforms: &CompositorUniforms,
        vector_bucket_px: Option<u32>,
        bitmap_key: Option<&str>,
    ) -> Result<Option<RenderedFrame>, String> {
        let ready = if self.inflight.len() >= RING_DEPTH {
            Some(self.pop_oldest_readback()?)
        } else {
            None
        };

        let floats = uniforms.to_f32_array();
        let bytes: &[u8] = unsafe {
            std::slice::from_raw_parts(floats.as_ptr().cast::<u8>(), std::mem::size_of_val(&floats))
        };
        self.queue.write_buffer(&self.uniform_buf, 0, bytes);

        let (comp_bg, rcas_bg) = self.select_compositor_bind_groups(vector_bucket_px, bitmap_key);

        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("compositor_frame"),
            });
        self.encode_compositor_passes(&mut enc, &self.out_view, uniforms, comp_bg, rcas_bg);

        let slot = self.next_slot;
        self.next_slot = (self.next_slot + 1) % RING_DEPTH;
        enc.copy_texture_to_buffer(
            self.out_tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &self.readbacks[slot],
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.bytes_per_row),
                    rows_per_image: Some(self.out_height),
                },
            },
            wgpu::Extent3d {
                width: self.out_width,
                height: self.out_height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(enc.finish()));

        let (tx, rx) = mpsc::channel();
        self.readbacks[slot]
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |res| {
                let _ = tx.send(res);
            });
        self.inflight.push_back(InflightReadback {
            slot,
            frame_idx,
            rx,
        });
        let _ = self.device.poll(wgpu::PollType::Poll);

        Ok(ready)
    }

    #[cfg(target_os = "windows")]
    pub(crate) fn submit_frame_shared(
        &mut self,
        producer: &mut D3d12OutputProducer,
        slot: usize,
        prev_encode_fence_val: u64,
        uniforms: &CompositorUniforms,
        vector_bucket_px: Option<u32>,
        bitmap_key: Option<&str>,
    ) -> Result<u64, String> {
        if prev_encode_fence_val > 0 {
            unsafe {
                let hal_q = self
                    .queue
                    .as_hal::<wgpu::hal::api::Dx12>()
                    .ok_or_else(|| "wgpu queue is not DX12".to_string())?;
                hal_q
                    .as_raw()
                    .Wait(&producer.d3d12_encode_done, prev_encode_fence_val)
                    .map_err(|e| format!("D3D12 Queue::Wait(encode_done): {e}"))?;
            }
        }

        let floats = uniforms.to_f32_array();
        let bytes: &[u8] = unsafe {
            std::slice::from_raw_parts(floats.as_ptr().cast::<u8>(), std::mem::size_of_val(&floats))
        };
        self.queue.write_buffer(&self.uniform_buf, 0, bytes);

        let (comp_bg, rcas_bg) = self.select_compositor_bind_groups(vector_bucket_px, bitmap_key);

        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("compositor_frame_shared"),
            });
        self.encode_compositor_passes(&mut enc, &producer.views[slot], uniforms, comp_bg, rcas_bg);
        enc.transition_resources(
            std::iter::empty(),
            std::iter::once(wgpu::wgt::TextureTransition {
                texture: &producer.textures[slot],
                selector: None,
                state: wgpu::wgt::TextureUses::PRESENT,
            }),
        );
        self.queue.submit(Some(enc.finish()));

        producer.next_render_val += 1;
        let render_val = producer.next_render_val;
        unsafe {
            let hal_q = self
                .queue
                .as_hal::<wgpu::hal::api::Dx12>()
                .ok_or_else(|| "wgpu queue is not DX12".to_string())?;
            hal_q
                .as_raw()
                .Signal(&producer.d3d12_render_done, render_val)
                .map_err(|e| format!("D3D12 Queue::Signal(render_done): {e}"))?;
        }
        Ok(render_val)
    }

    fn select_compositor_bind_groups(
        &self,
        vector_bucket_px: Option<u32>,
        bitmap_key: Option<&str>,
    ) -> (&wgpu::BindGroup, &wgpu::BindGroup) {
        if let Some(key) = bitmap_key {
            if let Some(c) = self.bitmap_cursors.get(key) {
                return (&c.comp_bg, &c.rcas_bg);
            }
        } else if let Some(bucket) = vector_bucket_px {
            if let Some(a) = self.vector_atlases.get(&bucket) {
                return (&a.comp_bg, &a.rcas_bg);
            }
        }
        (&self.empty_comp_bg, &self.empty_rcas_bg)
    }

    fn encode_compositor_passes(
        &self,
        enc: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        uniforms: &CompositorUniforms,
        comp_bg: &wgpu::BindGroup,
        rcas_bg: &wgpu::BindGroup,
    ) {
        if uniforms.needs_rcas_pass() {
            {
                let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("pass1_linear"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.rcas_linear_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                rp.set_pipeline(&self.comp_linear_pipe);
                rp.set_bind_group(0, &self.comp_linear_bg, &[]);
                rp.draw(0..3, 0..1);
            }
            {
                let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("pass2_rcas"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                rp.set_pipeline(&self.rcas_pipe);
                rp.set_bind_group(0, rcas_bg, &[]);
                rp.draw(0..3, 0..1);
            }
        } else {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("pass1_compositor"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            rp.set_pipeline(&self.comp_pipe);
            rp.set_bind_group(0, comp_bg, &[]);
            rp.draw(0..3, 0..1);
        }
    }

    pub fn flush_ring(&mut self) -> Result<Vec<RenderedFrame>, String> {
        let mut out = Vec::with_capacity(self.inflight.len());
        while !self.inflight.is_empty() {
            out.push(self.pop_oldest_readback()?);
        }
        Ok(out)
    }

    fn pop_oldest_readback(&mut self) -> Result<RenderedFrame, String> {
        let item = self
            .inflight
            .pop_front()
            .ok_or_else(|| "no in-flight readback frame".to_string())?;
        loop {
            match item.rx.try_recv() {
                Ok(Ok(())) => break,
                Ok(Err(e)) => return Err(format!("readback buffer map_async failed: {e}")),
                Err(mpsc::TryRecvError::Disconnected) => {
                    return Err("readback buffer map_async channel disconnected".to_string());
                }
                Err(mpsc::TryRecvError::Empty) => {
                    let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
                }
            }
        }

        let buf = &self.readbacks[item.slot];
        let mapped = buf
            .slice(..)
            .get_mapped_range()
            .map_err(|e| format!("readback get_mapped_range failed: {e}"))?;
        let bgra = mapped.to_vec();
        drop(mapped);
        buf.unmap();

        Ok(RenderedFrame {
            frame_idx: item.frame_idx,
            row_pitch: self.bytes_per_row,
            bgra,
        })
    }
}

fn compute_mip_levels(w: u32, h: u32) -> u32 {
    let max_dim = w.max(h).max(1);
    (u32::BITS - max_dim.leading_zeros()).max(1)
}

#[allow(clippy::too_many_arguments)]
fn create_compositor_bind_groups(
    device: &wgpu::Device,
    comp_pipe: &wgpu::RenderPipeline,
    rcas_pipe: &wgpu::RenderPipeline,
    work_full_view: &wgpu::TextureView,
    rcas_linear_view: &wgpu::TextureView,
    linear_sampler: &wgpu::Sampler,
    uniform_buf: &wgpu::Buffer,
    bg_view: &wgpu::TextureView,
    cursor_view: &wgpu::TextureView,
    overlay_view: &wgpu::TextureView,
    webcam_view: &wgpu::TextureView,
) -> (wgpu::BindGroup, wgpu::BindGroup) {
    let comp_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("comp_bg"),
        layout: &comp_pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(work_full_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(linear_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: uniform_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(bg_view),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(cursor_view),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::TextureView(overlay_view),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::TextureView(webcam_view),
            },
        ],
    });
    let rcas_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("rcas_bg"),
        layout: &rcas_pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(rcas_linear_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(linear_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: uniform_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(bg_view),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(cursor_view),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::TextureView(overlay_view),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::TextureView(webcam_view),
            },
        ],
    });
    (comp_bg, rcas_bg)
}

fn create_yuv_plane_resources(
    device: &wgpu::Device,
    pass0_pipe: &wgpu::RenderPipeline,
    sampler: &wgpu::Sampler,
    src_width: u32,
    src_height: u32,
    chroma: SourceChroma,
) -> (wgpu::Texture, wgpu::Texture, wgpu::BindGroup) {
    let y_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("export_y_plane"),
        size: wgpu::Extent3d {
            width: src_width,
            height: src_height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });

    let (uv_w, uv_h) = match chroma {
        SourceChroma::Nv12 => ((src_width / 2).max(1), (src_height / 2).max(1)),
        SourceChroma::Yuv444 => (src_width, src_height),
    };
    let uv_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("export_uv_plane"),
        size: wgpu::Extent3d {
            width: uv_w,
            height: uv_h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rg8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });

    let y_view = y_tex.create_view(&Default::default());
    let uv_view = uv_tex.create_view(&Default::default());
    let pass0_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("pass0_bg"),
        layout: &pass0_pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&y_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&uv_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });

    (y_tex, uv_tex, pass0_bg)
}

fn create_1x1_rgba_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) -> (wgpu::Texture, wgpu::TextureView) {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("placeholder_1x1_rgba"),
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        tex.as_image_copy(),
        &[0u8, 0, 0, 0],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4),
            rows_per_image: Some(1),
        },
        wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
    );
    let view = tex.create_view(&Default::default());
    (tex, view)
}

struct BackgroundTextureResources {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    dims: (u32, u32, u32),
}

fn create_background_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    bg_image_path: Option<&Path>,
) -> Result<BackgroundTextureResources, String> {
    if let Some(path) = bg_image_path {
        if path.is_file() {
            let (w, h, rgba) = decode_png_rgba8(path)?;
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("export_bg_image"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            queue.write_texture(
                tex.as_image_copy(),
                &rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(w * 4),
                    rows_per_image: Some(h),
                },
                wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
            let view = tex.create_view(&Default::default());
            return Ok(BackgroundTextureResources {
                texture: tex,
                view,
                dims: (w, h, 0),
            });
        }
    }
    let (tex, view) = create_1x1_rgba_texture(device, queue);
    Ok(BackgroundTextureResources {
        texture: tex,
        view,
        dims: (1, 1, 0),
    })
}

fn decode_png_rgba8(path: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    let file = std::fs::File::open(path)
        .map_err(|e| format!("failed to open PNG {}: {e}", path.display()))?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("failed to read PNG header {}: {e}", path.display()))?;
    let mut buf = vec![0u8; reader.output_buffer_size().unwrap_or(0)];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| format!("failed to decode PNG frame {}: {e}", path.display()))?;
    let bytes = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => bytes.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for chunk in bytes.as_chunks::<3>().0 {
                out.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for chunk in bytes.as_chunks::<2>().0 {
                out.extend_from_slice(&[chunk[0], chunk[0], chunk[0], chunk[1]]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for &g in bytes {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        other => {
            return Err(format!(
                "unsupported PNG color type {other:?} in {}",
                path.display()
            ));
        }
    };
    Ok((info.width, info.height, rgba))
}

fn block_on<F: Future>(mut fut: F) -> F::Output {
    unsafe fn clone(_: *const ()) -> RawWaker {
        RawWaker::new(std::ptr::null(), &VTABLE)
    }
    unsafe fn wake(_: *const ()) {}
    unsafe fn wake_by_ref(_: *const ()) {}
    unsafe fn drop_waker(_: *const ()) {}
    static VTABLE: RawWakerVTable = RawWakerVTable::new(clone, wake, wake_by_ref, drop_waker);

    let waker = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
    let mut cx = Context::from_waker(&waker);
    let mut fut = unsafe { Pin::new_unchecked(&mut fut) };
    loop {
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(val) => return val,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}
