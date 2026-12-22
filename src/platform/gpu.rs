//! wgpu presentation. Each frame's draw list is replayed on the GPU into a texture, which is then copied to the window.
//! Window and surface ownership stay in the platform layer, and the software path can still render without a GPU.

use crate::core::{BlendMode, Rect, Rgba};
use crate::renderer::{Canvas, IconAtlas, Op, Picture};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use wgpu::util::DeviceExt;
use wgpu::*;
use winit::window::Window;

/// Floats per vertex: position (2), texture coordinate (2), colour with alpha (4), and whether the vertex is solid (1).
const FLOATS: usize = 9;

const VERTEX_ATTRIBUTES: [VertexAttribute; 4] = [
    VertexAttribute { format: VertexFormat::Float32x2, offset: 0, shader_location: 0 },
    VertexAttribute { format: VertexFormat::Float32x2, offset: 8, shader_location: 1 },
    VertexAttribute { format: VertexFormat::Float32x4, offset: 16, shader_location: 2 },
    VertexAttribute { format: VertexFormat::Float32, offset: 32, shader_location: 3 },
];

/// Source over, on colour. The target's alpha is left alone.
const BLEND: BlendState = BlendState {
    color: BlendComponent {
        src_factor: BlendFactor::SrcAlpha,
        dst_factor: BlendFactor::OneMinusSrcAlpha,
        operation: BlendOperation::Add,
    },
    alpha: BlendComponent {
        src_factor: BlendFactor::Zero,
        dst_factor: BlendFactor::One,
        operation: BlendOperation::Add,
    },
};

const SHADER: &str = "
struct Vertex {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) solid: f32,
};

struct Varyings {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) solid: f32,
};

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var nearest: sampler;

@vertex
fn vertex(v: Vertex) -> Varyings {
    var out: Varyings;
    out.pos = vec4<f32>(v.pos, 0.0, 1.0);
    out.uv = v.uv;
    out.color = v.color;
    out.solid = v.solid;
    return out;
}

// Solid colours, and icon masks from the atlas (coverage in the red channel).
@fragment
fn fragment(v: Varyings) -> @location(0) vec4<f32> {
    let coverage = select(textureSampleLevel(source, nearest, v.uv, 0.0).r, 1.0, v.solid > 0.5);
    return vec4<f32>(v.color.rgb, v.color.a * coverage);
}

// A picture: the texel's colour, opaque.
@fragment
fn picture(v: Varyings) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSampleLevel(source, nearest, v.uv, 0.0).rgb, 1.0);
}
";

/// A picture's texture on the GPU, with the bind group that samples it.
struct PictureSlot {
    size: (u32, u32),
    texture: Texture,
    group: BindGroup,
}

/// One part of a frame's draw, in order: a run of quads, or one picture.
enum Step {
    Quads { first: u32, count: u32 },
    Picture { first: u32, slot: usize },
}

/// Draws a frame's list in one pass. Every primitive is two triangles, and the triangles are in drawing order, so
/// overlapping primitives blend as they do on the software path. Pictures sample their own textures, so each one
/// is a step of its own within the pass.
pub(super) struct Replay {
    pipeline: RenderPipeline,
    picture_pipeline: RenderPipeline,
    layout: BindGroupLayout,
    sampler: Sampler,
    /// The atlas version the bind group was made for, and the group itself.
    atlas: Option<(u64, BindGroup)>,
    /// Picture textures, reused from frame to frame.
    pictures: Vec<PictureSlot>,
    /// The vertex buffer and its capacity in bytes.
    vertices: Option<(Buffer, u64)>,
}

impl Replay {
    pub(super) fn new(device: &Device) -> Self {
        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("Sprixel draw list"),
            source: ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("Sprixel texture"),
            entries: &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: true },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Sampler(SamplerBindingType::NonFiltering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("Sprixel nearest"),
            mag_filter: FilterMode::Nearest,
            min_filter: FilterMode::Nearest,
            ..Default::default()
        });
        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("Sprixel draw list"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = |entry: &str| {
            device.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some("Sprixel draw list"),
                layout: Some(&pipeline_layout),
                vertex: VertexState {
                    module: &shader,
                    entry_point: Some("vertex"),
                    compilation_options: Default::default(),
                    buffers: &[VertexBufferLayout {
                        array_stride: (FLOATS * 4) as u64,
                        step_mode: VertexStepMode::Vertex,
                        attributes: &VERTEX_ATTRIBUTES,
                    }],
                },
                primitive: PrimitiveState::default(),
                depth_stencil: None,
                multisample: MultisampleState::default(),
                fragment: Some(FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(ColorTargetState {
                        format: TextureFormat::Rgba8Unorm,
                        blend: Some(BLEND),
                        write_mask: ColorWrites::ALL,
                    })],
                }),
                multiview: None,
                cache: None,
            })
        };
        Self {
            pipeline: pipeline("fragment"),
            picture_pipeline: pipeline("picture"),
            layout,
            sampler,
            atlas: None,
            pictures: Vec::new(),
            vertices: None,
        }
    }

    /// Draws `cv`'s frame into `target`, an `Rgba8Unorm` view of the canvas size. The target keeps what it held
    /// where the frame draws nothing, as the software framebuffer does.
    pub(super) fn draw(
        &mut self,
        device: &Device,
        queue: &Queue,
        encoder: &mut CommandEncoder,
        target: &TextureView,
        cv: &Canvas,
    ) {
        self.upload_atlas(device, queue, cv.atlas());
        let mut steps = Vec::new();
        let mut pictures = Vec::new();
        let floats = vertices(cv.ops(), cv.atlas(), cv.w, cv.h, &mut steps, &mut pictures);
        let count = (floats.len() / FLOATS) as u32;
        if count == 0 {
            return;
        }
        let bytes: Vec<u8> = floats.iter().flat_map(|f| f.to_ne_bytes()).collect();
        let needed = bytes.len() as u64;
        if self.vertices.as_ref().is_none_or(|(_, capacity)| *capacity < needed) {
            let capacity = needed.next_power_of_two();
            let buffer = device.create_buffer(&BufferDescriptor {
                label: Some("Sprixel draw list vertices"),
                size: capacity,
                usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.vertices = Some((buffer, capacity));
        }
        for (slot, picture) in pictures.iter().enumerate() {
            self.upload_picture(device, queue, slot, picture);
        }
        let Some((buffer, _)) = &self.vertices else { return };
        queue.write_buffer(buffer, 0, &bytes);

        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("Sprixel draw list"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load: LoadOp::Load, store: StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        let Some((_, atlas)) = &self.atlas else { return };
        pass.set_vertex_buffer(0, buffer.slice(..needed));
        for step in &steps {
            match *step {
                Step::Quads { first, count } => {
                    pass.set_pipeline(&self.pipeline);
                    pass.set_bind_group(0, atlas, &[]);
                    pass.draw(first..first + count, 0..1);
                }
                Step::Picture { first, slot } => {
                    pass.set_pipeline(&self.picture_pipeline);
                    pass.set_bind_group(0, &self.pictures[slot].group, &[]);
                    pass.draw(first..first + 6, 0..1);
                }
            }
        }
    }

    /// Uploads the atlas if it differs from the one on the GPU.
    fn upload_atlas(&mut self, device: &Device, queue: &Queue, atlas: &IconAtlas) {
        if self.atlas.as_ref().is_some_and(|(version, _)| *version == atlas.version()) {
            return;
        }
        let size = Extent3d { width: atlas.width(), height: atlas.height(), depth_or_array_layers: 1 };
        let texture = device.create_texture(&TextureDescriptor {
            label: Some("Sprixel icon atlas"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::R8Unorm,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            texture.as_image_copy(),
            atlas.alpha(),
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(atlas.width()),
                rows_per_image: Some(atlas.height()),
            },
            size,
        );
        let group = self.group(device, &texture);
        self.atlas = Some((atlas.version(), group));
    }

    /// Uploads `picture` into pool slot `slot`. Slots are used in order, so a new slot is always the next one. The
    /// texture is reused while the picture keeps its size.
    fn upload_picture(&mut self, device: &Device, queue: &Queue, slot: usize, picture: &Picture) {
        let size = (picture.w as u32, picture.h as u32);
        let extent = Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 };
        if self.pictures.get(slot).is_none_or(|existing| existing.size != size) {
            let texture = device.create_texture(&TextureDescriptor {
                label: Some("Sprixel picture"),
                size: extent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::Rgba8Unorm,
                usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let group = self.group(device, &texture);
            let fresh = PictureSlot { size, texture, group };
            if slot < self.pictures.len() {
                self.pictures[slot] = fresh;
            } else {
                self.pictures.push(fresh);
            }
        }
        let bytes: Vec<u8> =
            picture.pixels.iter().flat_map(|&p| [(p >> 16) as u8, (p >> 8) as u8, p as u8, 255]).collect();
        queue.write_texture(
            self.pictures[slot].texture.as_image_copy(),
            &bytes,
            TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size.0 * 4), rows_per_image: Some(size.1) },
            extent,
        );
    }

    fn group(&self, device: &Device, texture: &Texture) -> BindGroup {
        let view = texture.create_view(&TextureViewDescriptor::default());
        device.create_bind_group(&BindGroupDescriptor {
            label: Some("Sprixel texture"),
            layout: &self.layout,
            entries: &[
                BindGroupEntry { binding: 0, resource: BindingResource::TextureView(&view) },
                BindGroupEntry { binding: 1, resource: BindingResource::Sampler(&self.sampler) },
            ],
        })
    }
}

/// The vertices of `ops` in drawing order, as floats, for a `w` by `h` target. Each run of solid and atlas
/// primitives becomes a `Step::Quads`, and each picture a `Step::Picture` that samples `pictures[slot]`. Icons whose
/// atlas entry is missing, or which are fully clipped, draw nothing.
fn vertices(
    ops: &[Op],
    atlas: &IconAtlas,
    w: i32,
    h: i32,
    steps: &mut Vec<Step>,
    pictures: &mut Vec<Rc<Picture>>,
) -> Vec<f32> {
    let mut out = Vec::new();
    let mut run = 0u32;
    for op in ops {
        if let Op::Picture { picture, x, y, bw, bh, clip } = op {
            if vertex_count(&out) > run {
                steps.push(Step::Quads { first: run, count: vertex_count(&out) - run });
            }
            let first = vertex_count(&out);
            let whole = Rect::new(*x, *y, bw * picture.w as i32, bh * picture.h as i32);
            let r = whole.intersect(clip);
            if !r.is_empty() {
                // Picture pixel (i, j) covers screen pixels from x + i·bw, as on the software path.
                let (tw, th) = ((bw * picture.w as i32) as f32, (bh * picture.h as i32) as f32);
                let uv = [
                    (r.x - x) as f32 / tw,
                    (r.y - y) as f32 / th,
                    (r.right() - x) as f32 / tw,
                    (r.bottom() - y) as f32 / th,
                ];
                push_rect(&mut out, r, (w, h), Some(uv), [1.0; 4]);
                steps.push(Step::Picture { first, slot: pictures.len() });
                pictures.push(picture.clone());
            }
            run = vertex_count(&out);
            continue;
        }
        match op {
            Op::Clear(color) => push_rect(&mut out, Rect::new(0, 0, w, h), (w, h), None, solid(*color, 255)),
            Op::Fill { r, color } => push_rect(&mut out, *r, (w, h), None, solid(*color, 255)),
            Op::Blend { r, color, a } => push_rect(&mut out, *r, (w, h), None, solid(*color, *a)),
            Op::BlendPx { x, y, color, a } => {
                push_rect(&mut out, Rect::new(*x, *y, 1, 1), (w, h), None, solid(*color, *a))
            }
            Op::Icon { icon, size, x, y, color, clip } => {
                let Some(place) = atlas.place(*icon, *size) else { continue };
                let s = *size as i32;
                let r = Rect::new(*x, *y, s, s).intersect(clip);
                if r.is_empty() {
                    continue;
                }
                // Texel centres sit on pixel centres, so the nearest sample is the texel the mask has at that pixel.
                let (tw, th) = (atlas.width() as f32, atlas.height() as f32);
                let (u0, v0) = ((place.x as i32 + r.x - x) as f32, (place.y as i32 + r.y - y) as f32);
                let uv = [u0 / tw, v0 / th, (u0 + r.w as f32) / tw, (v0 + r.h as f32) / th];
                let [cr, cg, cb] = rgb(*color);
                push_rect(&mut out, r, (w, h), Some(uv), [cr, cg, cb, 1.0]);
            }
            Op::Picture { .. } => unreachable!("handled above"),
        }
    }
    let count = vertex_count(&out);
    if count > run {
        steps.push(Step::Quads { first: run, count: count - run });
    }
    out
}

/// The number of vertices in `out`.
fn vertex_count(out: &[f32]) -> u32 {
    (out.len() / FLOATS) as u32
}

/// A solid colour (`a` out of 255) for a rectangle, as the colour and alpha of the vertices.
fn solid(color: u32, a: u32) -> [f32; 4] {
    let [r, g, b] = rgb(color);
    [r, g, b, a as f32 / 255.0]
}

/// The red, green and blue of a 0xRRGGBB colour, each in 0..=1.
fn rgb(color: u32) -> [f32; 3] {
    [((color >> 16) & 255) as f32 / 255.0, ((color >> 8) & 255) as f32 / 255.0, (color & 255) as f32 / 255.0]
}

/// Appends rectangle `r` as two triangles. `uv` is the atlas rectangle it samples (left, top, right, bottom), or None
/// for a solid colour. The vertices' solid flag is 1 for a solid colour and 0 when the atlas supplies the coverage.
fn push_rect(out: &mut Vec<f32>, r: Rect, target: (i32, i32), uv: Option<[f32; 4]>, color: [f32; 4]) {
    let (fw, fh) = (target.0 as f32, target.1 as f32);
    let (x0, y0, x1, y1) = (r.x as f32, r.y as f32, r.right() as f32, r.bottom() as f32);
    let (uv, solid) = match uv {
        Some(uv) => (uv, 0.0),
        None => ([0.0; 4], 1.0),
    };
    let corners = [
        ([x0, y0], [uv[0], uv[1]]),
        ([x1, y0], [uv[2], uv[1]]),
        ([x0, y1], [uv[0], uv[3]]),
        ([x1, y1], [uv[2], uv[3]]),
    ];
    for i in [0, 1, 2, 2, 1, 3] {
        let (p, t) = corners[i];
        out.extend_from_slice(&[
            p[0] / fw * 2.0 - 1.0,
            1.0 - p[1] / fh * 2.0,
            t[0],
            t[1],
            color[0],
            color[1],
            color[2],
            color[3],
            solid,
        ]);
    }
}

pub(super) struct Gpu {
    surface: Surface<'static>,
    device: Device,
    queue: Queue,
    config: SurfaceConfiguration,
    /// The presentation modes this surface supports, for `set_vsync`.
    present_modes: Vec<PresentMode>,
    blitter: util::TextureBlitter,
    replay: Replay,
    target: Option<Target>,
    failed: Arc<AtomicBool>,
}

/// The offscreen texture a frame is drawn into, viewed for drawing and for the copy to the window.
struct Target {
    render: TextureView,
    sample: TextureView,
}

impl Gpu {
    pub(super) fn new(window: Arc<Window>, allow_cpu: bool) -> Result<Self, String> {
        let instance = Instance::new(&InstanceDescriptor { backends: Backends::PRIMARY, ..Default::default() });
        let surface = instance.create_surface(window).map_err(|e| e.to_string())?;
        let adapter = pollster::block_on(
            instance
                .request_adapter(&RequestAdapterOptions { compatible_surface: Some(&surface), ..Default::default() }),
        )
        .map_err(|e| e.to_string())?;
        if adapter.get_info().device_type == DeviceType::Cpu && !allow_cpu {
            return Err("no hardware GPU adapter available".into());
        }
        let present_modes = surface.get_capabilities(&adapter).present_modes;
        let mut config = surface.get_default_config(&adapter, 1, 1).ok_or("no compatible surface format")?;
        config.present_mode = present_mode_for(true, &present_modes);
        let (device, queue) = pollster::block_on(adapter.request_device(&DeviceDescriptor {
            required_limits: Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;
        let failed = Arc::new(AtomicBool::new(false));
        let lost = failed.clone();
        device.set_device_lost_callback(move |_, _| lost.store(true, Ordering::Relaxed));
        let error = failed.clone();
        device.on_uncaptured_error(Arc::new(move |e| {
            eprintln!("sprixel: GPU error: {e}");
            error.store(true, Ordering::Relaxed);
        }));
        let blitter = util::TextureBlitter::new(&device, config.format);
        let replay = Replay::new(&device);
        Ok(Self { surface, device, queue, config, present_modes, blitter, replay, target: None, failed })
    }

    /// Switches between waiting for the display's refresh (`on`) and presenting as soon as a frame is ready.
    /// The surface is only reconfigured when the mode actually changes.
    pub(super) fn set_vsync(&mut self, on: bool) {
        let mode = present_mode_for(on, &self.present_modes);
        if self.config.present_mode != mode {
            self.config.present_mode = mode;
            self.surface.configure(&self.device, &self.config);
        }
    }

    /// Returns false if presentation failed permanently and should switch to software.
    pub(super) fn present(&mut self, window: &Window, cv: &Canvas) -> bool {
        let (w, h) = (cv.w as u32, cv.h as u32);
        let limit = self.device.limits().max_texture_dimension_2d;
        let atlas = cv.atlas();
        if self.failed.load(Ordering::Relaxed)
            || w > limit
            || h > limit
            || atlas.width() > limit
            || atlas.height() > limit
            || cv.ops().iter().any(|op| match op {
                Op::Picture { picture, .. } => picture.w as u32 > limit || picture.h as u32 > limit,
                _ => false,
            })
        {
            return false;
        }
        if self.target.is_none() || (self.config.width, self.config.height) != (w, h) {
            self.config.width = w;
            self.config.height = h;
            self.surface.configure(&self.device, &self.config);
            // The list's colours are display-encoded values. The surface may be sRGB, which converts on write, so
            // the copy samples the target through a view in the matching format and keeps the values unchanged.
            let srgb = self.config.format.is_srgb();
            let view_formats: &[TextureFormat] = if srgb { &[TextureFormat::Rgba8UnormSrgb] } else { &[] };
            let texture = self.device.create_texture(&TextureDescriptor {
                label: Some("Sprixel frame"),
                size: Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::Rgba8Unorm,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats,
            });
            let sample_format = if srgb { TextureFormat::Rgba8UnormSrgb } else { TextureFormat::Rgba8Unorm };
            self.target = Some(Target {
                render: texture.create_view(&TextureViewDescriptor::default()),
                sample: texture
                    .create_view(&TextureViewDescriptor { format: Some(sample_format), ..Default::default() }),
            });
        }
        if self.failed.load(Ordering::Relaxed) {
            return false;
        }
        let frame = match self.surface.get_current_texture() {
            Ok(frame) => frame,
            Err(SurfaceError::Timeout) => return true,
            Err(SurfaceError::Lost | SurfaceError::Outdated) => {
                self.target = None;
                return true;
            }
            Err(e) => {
                eprintln!("sprixel: GPU surface: {e}");
                return false;
            }
        };
        let Some(target) = &self.target else { return false };
        let mut encoder = self.device.create_command_encoder(&CommandEncoderDescriptor::default());
        self.replay.draw(&self.device, &self.queue, &mut encoder, &target.render, cv);
        self.blitter.copy(
            &self.device,
            &mut encoder,
            &target.sample,
            &frame.texture.create_view(&TextureViewDescriptor::default()),
        );
        self.queue.submit([encoder.finish()]);
        window.pre_present_notify();
        frame.present();
        !self.failed.load(Ordering::Relaxed)
    }
}

/// The presentation mode for a surface. With VSync, FIFO waits for the display's refresh; it is supported on
/// every surface. Without it, the first of Immediate and Mailbox that the surface supports, else FIFO.
fn present_mode_for(vsync: bool, supported: &[PresentMode]) -> PresentMode {
    if vsync {
        return PresentMode::Fifo;
    }
    [PresentMode::Immediate, PresentMode::Mailbox]
        .into_iter()
        .find(|m| supported.contains(m))
        .unwrap_or(PresentMode::Fifo)
}

/// The layer compositor's shader. `channel` follows `core::BlendMode::channel` and `blend_px` follows
/// `core::blend`, in the same order of operations, so the two agree to within rounding.
const COMPOSITE_SHADER: &str = "
struct Params {
    opacity: u32,
    mode: u32,
    pad: vec2<u32>,
};

@group(0) @binding(0) var layer: texture_2d<f32>;
@group(0) @binding(1) var below: texture_2d<f32>;
@group(0) @binding(2) var<uniform> params: Params;

@vertex
fn full_screen(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32(i32(i & 1u) * 4 - 1);
    let y = f32(i32(i >> 1u) * 4 - 1);
    return vec4<f32>(x, y, 0.0, 1.0);
}

fn multiply_c(b: f32, s: f32) -> f32 {
    return b * s;
}

fn screen_c(b: f32, s: f32) -> f32 {
    return b + s - b * s;
}

fn hard_light_c(b: f32, s: f32) -> f32 {
    if (s <= 0.5) {
        return multiply_c(b, 2.0 * s);
    }
    return screen_c(b, 2.0 * s - 1.0);
}

// The blended value of one channel, for mode index `mode` (the order of `BlendMode::ALL`).
fn channel(mode: u32, b: f32, s: f32) -> f32 {
    switch mode {
        case 1u: { return multiply_c(b, s); }
        case 2u: { return screen_c(b, s); }
        case 3u: { return hard_light_c(s, b); }
        case 4u: { return min(b, s); }
        case 5u: { return max(b, s); }
        case 6u: {
            if (b <= 0.0) { return 0.0; }
            if (s >= 1.0) { return 1.0; }
            return min(b / (1.0 - s), 1.0);
        }
        case 7u: {
            if (b >= 1.0) { return 1.0; }
            if (s <= 0.0) { return 0.0; }
            return 1.0 - min((1.0 - b) / s, 1.0);
        }
        case 8u: { return hard_light_c(b, s); }
        case 9u: {
            if (s <= 0.5) { return b - (1.0 - 2.0 * s) * b * (1.0 - b); }
            var d: f32;
            if (b <= 0.25) {
                d = ((16.0 * b - 12.0) * b + 4.0) * b;
            } else {
                d = sqrt(b);
            }
            return b + (2.0 * s - 1.0) * (d - b);
        }
        case 10u: { return abs(b - s); }
        case 11u: { return b + s - 2.0 * b * s; }
        case 12u: { return min(b + s, 1.0); }
        case 13u: { return max(b - s, 0.0); }
        case 14u: {
            if (s <= 0.0) {
                if (b > 0.0) { return 1.0; }
                return 0.0;
            }
            return min(b / s, 1.0);
        }
        default: { return s; }
    }
}

// `core::over` on 8-bit channels, with its integer arithmetic.
fn over_px(d: vec4<u32>, s: vec4<u32>) -> vec4<u32> {
    let sa = s.a;
    if (sa == 255u || d.a == 0u) {
        return s;
    }
    if (sa == 0u) {
        return d;
    }
    let da = d.a * (255u - sa) / 255u;
    let oa = sa + da;
    let rgb = (s.rgb * sa + d.rgb * da) / oa;
    return vec4<u32>(rgb, oa);
}

// `core::blend` on 8-bit channels. Mode 0 is Normal, which is `over`.
fn blend_px(d: vec4<u32>, s: vec4<u32>, mode: u32) -> vec4<u32> {
    if (mode == 0u || d.a == 0u || s.a == 0u) {
        return over_px(d, s);
    }
    let a_s = f32(s.a) / 255.0;
    let a_b = f32(d.a) / 255.0;
    let a_o = a_s + a_b * (1.0 - a_s);
    var out = vec3<f32>(0.0, 0.0, 0.0);
    for (var i = 0u; i < 3u; i = i + 1u) {
        let cs = f32(s[i]) / 255.0;
        let cb = f32(d[i]) / 255.0;
        let mixed = (1.0 - a_b) * cs + a_b * clamp(channel(mode, cb, cs), 0.0, 1.0);
        let co = a_s * mixed + a_b * cb * (1.0 - a_s);
        out[i] = clamp(round(co / a_o * 255.0), 0.0, 255.0);
    }
    let alpha = clamp(round(a_o * 255.0), 0.0, 255.0);
    return vec4<u32>(vec4<f32>(out, alpha));
}

fn to_bytes(c: vec4<f32>) -> vec4<u32> {
    return vec4<u32>(round(c * 255.0));
}

@fragment
fn blend_layer(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let xy = vec2<i32>(floor(pos.xy));
    let s = to_bytes(textureLoad(layer, xy, 0));
    let d = to_bytes(textureLoad(below, xy, 0));
    // The layer's alpha is scaled by its opacity, as `doc::with_opacity` does.
    let scaled = vec4<u32>(s.rgb, s.a * params.opacity / 255u);
    return vec4<f32>(blend_px(d, scaled, params.mode)) / 255.0;
}
";

// Used by the tests until the sprite canvas composites its layers on the GPU.
#[allow(dead_code)]
/// One layer for `Compositor::composite`: its pixels, row by row, and how it is shown.
pub(super) struct Layer<'a> {
    pub pixels: &'a [Rgba],
    pub opacity: u8,
    pub mode: BlendMode,
}

/// Blends layers on the GPU, one pass per layer, in the same order and with the same rounding as the CPU's
/// `composite_layers`. Each pass reads the result so far and writes the result with one layer added.
#[allow(dead_code)]
pub(super) struct Compositor {
    pipeline: RenderPipeline,
    layout: BindGroupLayout,
}

#[allow(dead_code)]
impl Compositor {
    pub(super) fn new(device: &Device) -> Self {
        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("Sprixel layer compositing"),
            source: ShaderSource::Wgsl(COMPOSITE_SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("Sprixel layer compositing"),
            entries: &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: false },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: false },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 2,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Buffer {
                        ty: BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("Sprixel layer compositing"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("Sprixel layer compositing"),
            layout: Some(&pipeline_layout),
            vertex: VertexState {
                module: &shader,
                entry_point: Some("full_screen"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: PrimitiveState::default(),
            depth_stencil: None,
            multisample: MultisampleState::default(),
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: Some("blend_layer"),
                compilation_options: Default::default(),
                // The shader writes the whole blended pixel, so the target is replaced, not blended.
                targets: &[Some(ColorTargetState {
                    format: TextureFormat::Rgba8Unorm,
                    blend: None,
                    write_mask: ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });
        Self { pipeline, layout }
    }

    /// Blends `layers`, bottom first, into a new `w` by `h` texture, which is returned. Starts from clear pixels,
    /// as the CPU composite does.
    pub(super) fn composite(&self, device: &Device, queue: &Queue, w: u32, h: u32, layers: &[Layer]) -> Texture {
        let size = Extent3d { width: w, height: h, depth_or_array_layers: 1 };
        let make = |usage: TextureUsages| {
            device.create_texture(&TextureDescriptor {
                label: Some("Sprixel composite"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::Rgba8Unorm,
                usage,
                view_formats: &[],
            })
        };
        let usage = TextureUsages::RENDER_ATTACHMENT
            | TextureUsages::TEXTURE_BINDING
            | TextureUsages::COPY_SRC
            | TextureUsages::COPY_DST;
        let mut below = make(usage);
        let mut above = make(usage);
        let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
        // Start from clear pixels with a pass that does nothing but clear.
        let below_view = below.create_view(&TextureViewDescriptor::default());
        let clear = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("Sprixel composite start"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &below_view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load: LoadOp::Clear(Color::TRANSPARENT), store: StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        drop(clear);
        for layer in layers {
            let pixels = device.create_texture(&TextureDescriptor {
                label: Some("Sprixel layer"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::Rgba8Unorm,
                usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
                view_formats: &[],
            });
            queue.write_texture(
                pixels.as_image_copy(),
                layer.pixels.as_flattened(),
                TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
                size,
            );
            let mode = BlendMode::ALL.iter().position(|&m| m == layer.mode).unwrap_or(0) as u32;
            let mut params = [0u8; 16];
            params[..4].copy_from_slice(&(layer.opacity as u32).to_le_bytes());
            params[4..8].copy_from_slice(&mode.to_le_bytes());
            let params = device.create_buffer_init(&util::BufferInitDescriptor {
                label: Some("Sprixel layer parameters"),
                contents: &params,
                usage: BufferUsages::UNIFORM,
            });
            let pixels_view = pixels.create_view(&TextureViewDescriptor::default());
            let below_view = below.create_view(&TextureViewDescriptor::default());
            let group = device.create_bind_group(&BindGroupDescriptor {
                label: Some("Sprixel layer compositing"),
                layout: &self.layout,
                entries: &[
                    BindGroupEntry { binding: 0, resource: BindingResource::TextureView(&pixels_view) },
                    BindGroupEntry { binding: 1, resource: BindingResource::TextureView(&below_view) },
                    BindGroupEntry { binding: 2, resource: params.as_entire_binding() },
                ],
            });
            let above_view = above.create_view(&TextureViewDescriptor::default());
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("Sprixel layer compositing"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &above_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations { load: LoadOp::Load, store: StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
            drop(pass);
            std::mem::swap(&mut below, &mut above);
        }
        queue.submit([encoder.finish()]);
        below
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vsync_always_uses_fifo() {
        assert_eq!(present_mode_for(true, &[PresentMode::Immediate, PresentMode::Fifo]), PresentMode::Fifo);
        assert_eq!(present_mode_for(true, &[]), PresentMode::Fifo);
    }

    #[test]
    fn without_vsync_the_fastest_supported_mode_is_chosen() {
        let all = [PresentMode::Fifo, PresentMode::Mailbox, PresentMode::Immediate];
        assert_eq!(present_mode_for(false, &all), PresentMode::Immediate);
        assert_eq!(present_mode_for(false, &[PresentMode::Fifo, PresentMode::Mailbox]), PresentMode::Mailbox);
        // A surface that only offers FIFO keeps it.
        assert_eq!(present_mode_for(false, &[PresentMode::Fifo]), PresentMode::Fifo);
    }

    #[test]
    fn a_solid_rectangle_is_two_triangles_in_pixel_order() {
        let mut out = Vec::new();
        push_rect(&mut out, Rect::new(0, 0, 4, 2), (4, 2), None, [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(out.len(), 6 * FLOATS);
        // The top-left corner is at the top-left of clip space.
        assert_eq!((out[0], out[1]), (-1.0, 1.0));
        // The solid flag is set on every vertex.
        assert!(out.chunks(FLOATS).all(|v| v[8] == 1.0));
    }
}

#[cfg(test)]
mod replay_tests {
    use super::*;
    use crate::icons::Icon;

    /// A device for drawing offscreen, or None when this machine has no adapter.
    fn offscreen_device() -> Option<(Device, Queue)> {
        let instance = Instance::new(&InstanceDescriptor { backends: Backends::PRIMARY, ..Default::default() });
        let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions::default())).ok()?;
        pollster::block_on(adapter.request_device(&DeviceDescriptor::default())).ok()
    }

    /// Draws the frame on the GPU and reads the target back as 0xRRGGBB pixels.
    fn draw_on_gpu(device: &Device, queue: &Queue, cv: &Canvas) -> Vec<u32> {
        let (w, h) = (cv.w as u32, cv.h as u32);
        let target = device.create_texture(&TextureDescriptor {
            label: Some("Sprixel test target"),
            size: Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&TextureViewDescriptor::default());
        let mut replay = Replay::new(device);
        let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
        replay.draw(device, queue, &mut encoder, &view, cv);
        let row = (w * 4).next_multiple_of(256);
        let readback = device.create_buffer(&BufferDescriptor {
            label: Some("Sprixel test readback"),
            size: (row * h) as u64,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            TexelCopyTextureInfo { texture: &target, mip_level: 0, origin: Origin3d::ZERO, aspect: TextureAspect::All },
            TexelCopyBufferInfo {
                buffer: &readback,
                layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) },
            },
            Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        queue.submit([encoder.finish()]);
        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        device.poll(PollType::wait_indefinitely()).expect("GPU poll");
        rx.recv().expect("map callback").expect("map readback");
        let data = slice.get_mapped_range();
        let mut pixels = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                let i = (y * row + x * 4) as usize;
                pixels.push(((data[i] as u32) << 16) | ((data[i + 1] as u32) << 8) | data[i + 2] as u32);
            }
        }
        drop(data);
        readback.unmap();
        pixels
    }

    fn largest_difference(a: u32, b: u32) -> u32 {
        (0..3).map(|i| ((a >> (8 * i)) & 255).abs_diff((b >> (8 * i)) & 255)).max().unwrap_or(0)
    }

    #[test]
    fn the_gpu_draws_a_frame_like_the_software_path() {
        let Some((device, queue)) = offscreen_device() else {
            eprintln!("no GPU adapter on this machine: the GPU comparison was not run");
            return;
        };
        let mut cv = Canvas::new(96, 72);
        cv.clear(0x202838);
        cv.fill(Rect::new(4, 4, 30, 20), 0xc04040);
        cv.blend_fill(Rect::new(10, 10, 40, 30), 0x40c080, 128);
        cv.blend_px(60, 20, 0xffffff, 90);
        cv.panel(Rect::new(50, 40, 40, 24), 6, 0x304050, 0xe0e0e0);
        cv.icon(Icon::Lasso, 2, 40, 16, 0xffffff);
        let old = cv.push_clip(Rect::new(0, 0, 30, 60));
        cv.icon(Icon::MagicWand, 14, 30, 24, 0x80ff80);
        cv.pop_clip(old);
        // A larger UI scale needs a larger icon size, so the atlas is packed again in the middle of the frame.
        cv.scale = 1.5;
        cv.icon(Icon::Pencil, 6, 6, 16, 0xffd040);
        // A picture of blocks, clipped on one side, drawn over the panel.
        let pixels = vec![0xff0000, 0x00ff00, 0x0000ff, 0xffff00, 0x00ffff, 0xff00ff];
        let old = cv.push_clip(Rect::new(52, 0, 40, 40));
        cv.picture(Rc::new(Picture { w: 3, h: 2, pixels }), 50, 2, 5, 4);
        cv.pop_clip(old);
        let software = cv.buffer().to_vec();
        let gpu = draw_on_gpu(&device, &queue, &cv);
        let worst = software.iter().zip(&gpu).map(|(&a, &b)| largest_difference(a, b)).max().unwrap_or(0);
        // The GPU blends in floating point and the software path in integers, so they may differ by one level.
        assert!(worst <= 1, "the GPU differs from the software path by {worst} levels");
    }
}

#[cfg(test)]
mod compositor_tests {
    use super::*;
    use crate::doc::with_opacity;

    fn offscreen_device() -> Option<(Device, Queue)> {
        let instance = Instance::new(&InstanceDescriptor { backends: Backends::PRIMARY, ..Default::default() });
        let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions::default())).ok()?;
        pollster::block_on(adapter.request_device(&DeviceDescriptor::default())).ok()
    }

    /// Reads a texture back as RGBA pixels.
    fn read_rgba(device: &Device, queue: &Queue, texture: &Texture, w: u32, h: u32) -> Vec<Rgba> {
        let row = (w * 4).next_multiple_of(256);
        let readback = device.create_buffer(&BufferDescriptor {
            label: Some("Sprixel test readback"),
            size: (row * h) as u64,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            TexelCopyTextureInfo { texture, mip_level: 0, origin: Origin3d::ZERO, aspect: TextureAspect::All },
            TexelCopyBufferInfo {
                buffer: &readback,
                layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) },
            },
            Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        queue.submit([encoder.finish()]);
        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        device.poll(PollType::wait_indefinitely()).expect("GPU poll");
        rx.recv().expect("map callback").expect("map readback");
        let data = slice.get_mapped_range();
        let mut pixels = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                let i = (y * row + x * 4) as usize;
                pixels.push([data[i], data[i + 1], data[i + 2], data[i + 3]]);
            }
        }
        drop(data);
        readback.unmap();
        pixels
    }

    /// The CPU compositing of `doc::composite_layers`, for the same layers.
    fn cpu_composite(n: usize, layers: &[(Vec<Rgba>, u8, BlendMode)]) -> Vec<Rgba> {
        let mut out = vec![[0u8; 4]; n];
        for (pixels, opacity, mode) in layers {
            for (i, &s) in pixels.iter().enumerate() {
                if s[3] > 0 {
                    out[i] = crate::core::blend(out[i], with_opacity(s, *opacity), *mode);
                }
            }
        }
        out
    }

    #[test]
    fn the_gpu_composites_every_blend_mode_like_the_cpu() {
        let Some((device, queue)) = offscreen_device() else {
            eprintln!("no GPU adapter on this machine: the GPU layer comparison was not run");
            return;
        };
        let (w, h) = (24u32, 16u32);
        let n = (w * h) as usize;
        // A fixed pattern, so the test is the same every run.
        let mut seed = 0x9e37_79b9u32;
        let mut next = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 24) as u8
        };
        let mut layers =
            vec![((0..n).map(|_| [next(), next(), next(), 255]).collect::<Vec<Rgba>>(), 255u8, BlendMode::Normal)];
        for (k, &mode) in BlendMode::ALL.iter().enumerate() {
            let pixels = (0..n).map(|_| [next(), next(), next(), next()]).collect::<Vec<Rgba>>();
            let opacity = if k % 2 == 0 { 255 } else { 170 };
            layers.push((pixels, opacity, mode));
        }

        let expected = cpu_composite(n, &layers);
        let compositor = Compositor::new(&device);
        let borrowed: Vec<Layer> =
            layers.iter().map(|(pixels, opacity, mode)| Layer { pixels, opacity: *opacity, mode: *mode }).collect();
        let texture = compositor.composite(&device, &queue, w, h, &borrowed);
        let got = read_rgba(&device, &queue, &texture, w, h);

        let mut worst = 0u8;
        for (g, e) in got.iter().zip(&expected) {
            for c in 0..4 {
                worst = worst.max(g[c].abs_diff(e[c]));
            }
        }
        eprintln!("largest difference after {} layers: {worst} levels", layers.len());
        // Each layer is rounded to 8 bits on both sides, and float rounding can land one level away.
        assert!(worst <= 2, "the GPU differs from the CPU by {worst} levels");
    }
}
