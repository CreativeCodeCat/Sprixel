//! wgpu presentation. Each frame's draw list is replayed on the GPU into a texture, which is then copied to the window.
//! Window and surface ownership stay in the platform layer, and the software path can still render without a GPU.

use crate::core::{BlendMode, Rect, Rgba, CLEAR};
#[cfg(test)]
use crate::doc::BlendedLayer;
use crate::doc::Image;
use crate::effects::{Filter, Kernel, BLUR, SHARPEN};
use crate::renderer::{Canvas, IconAtlas, Op, Picture, SpriteLayers};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use wgpu::util::DeviceExt;
use wgpu::*;
use winit::window::Window;

/// Floats per vertex: position (2), texture coordinate (2), colour with alpha (4), and whether the vertex is solid (1).
const FLOATS: usize = 9;

/// The most GPU memory one sprite's textures may take, in bytes. A sprite over it is drawn from its CPU pixels
/// instead, so a large import cannot fill the graphics memory.
const SCENE_TEXTURE_BUDGET: u64 = 1 << 30;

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
    /// where the frame draws nothing, as the software framebuffer does. A picture of the sprite samples the sprite
    /// as the GPU renders it from its parts (`sprites`); other pictures are uploaded.
    pub(super) fn draw(
        &mut self,
        device: &Device,
        queue: &Queue,
        sprites: &mut Sprites,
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
        // One bind group per picture, in the order of `pictures`. Scenes are rendered before the pass begins.
        let mut groups = Vec::with_capacity(pictures.len());
        let mut pooled = 0;
        for picture in &pictures {
            let group = match &picture.scene {
                Some(scene) if scene_fits(scene) => {
                    let Some(texture) = sprites.render(device, queue, scene) else { return };
                    self.group(device, texture)
                }
                _ => {
                    self.upload_picture(device, queue, pooled, picture);
                    pooled += 1;
                    self.pictures[pooled - 1].group.clone()
                }
            };
            groups.push(group);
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
                    pass.set_bind_group(0, &groups[slot], &[]);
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
            picture.pixels().iter().flat_map(|&p| [(p >> 16) as u8, (p >> 8) as u8, p as u8, 255]).collect();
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
                // Picture pixel (i, j) covers screen pixels from x + i·bw, as on the software path. The drawn part
                // starts at `origin` within the source texture, so texel coordinates are offset and then scaled.
                let (sw, sh) = (picture.source.0 as f32, picture.source.1 as f32);
                let (fbw, fbh) = (*bw as f32, *bh as f32);
                let u = |sx: i32| (picture.origin.0 as f32 + (sx - *x) as f32 / fbw) / sw;
                let v = |sy: i32| (picture.origin.1 as f32 + (sy - *y) as f32 / fbh) / sh;
                let uv = [u(r.x), v(r.y), u(r.right()), v(r.bottom())];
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
            Op::Glyph { ch, unit, x, y, color, clip } => {
                let Some(place) = atlas.place_glyph(*ch, *unit) else { continue };
                let unit = *unit as i32;
                let r = Rect::new(*x, *y, 5 * unit, 7 * unit).intersect(clip);
                if r.is_empty() {
                    continue;
                }
                // The same texel mapping as an icon mask: the glyph's mask is sampled at each pixel's centre.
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

/// Whether the GPU textures of a sprite drawn from `scene` stay within `SCENE_TEXTURE_BUDGET`. They are one blank
/// picture, one composite and one cel for each layer, the filtered cels (at most one per layer), and the stages
/// (the ghosts and two more). Each is a full picture of the sprite's size at four bytes a pixel.
fn scene_fits(scene: &SpriteLayers) -> bool {
    let layers = scene.layers.len() as u64;
    let textures = 3 * layers + scene.ghosts.len() as u64 + 3;
    let bytes = scene.w as u64 * scene.h as u64 * 4 * textures;
    bytes <= SCENE_TEXTURE_BUDGET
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
    sprites: Sprites,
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
        let sprites = Sprites::new(&device);
        Ok(Self { surface, device, queue, config, present_modes, blitter, replay, sprites, target: None, failed })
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
                Op::Picture { picture, .. } => picture.source.0 as u32 > limit || picture.source.1 as u32 > limit,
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
        self.replay.draw(&self.device, &self.queue, &mut self.sprites, &mut encoder, &target.render, cv);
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
// `ints`: the layer's opacity, its blend mode, an onion skin strength (0 to 100) and the checker's cell size (0 for
// none). `light` and `dark` hold the checker colours in their first word, 0xRRGGBB. `bg` is the background's red,
// green, blue and alpha.
struct Params {
    ints: vec4<u32>,
    light: vec4<u32>,
    dark: vec4<u32>,
    bg: vec4<u32>,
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
    let scaled = vec4<u32>(s.rgb, s.a * params.ints.x / 255u);
    return vec4<f32>(blend_px(d, scaled, params.ints.y)) / 255.0;
}

// `core::mix` on 8-bit channels: `d` laid under `s` with alpha `a` (0 to 255).
fn mix_px(d: vec3<u32>, s: vec3<u32>, a: u32) -> vec3<u32> {
    if (a == 0u) {
        return d;
    }
    if (a >= 255u) {
        return s;
    }
    return (s * a + d * (255u - a)) / 255u;
}

fn unpack_rgb(c: u32) -> vec3<u32> {
    return vec3<u32>((c >> 16u) & 255u, (c >> 8u) & 255u, c & 255u);
}

// The sprite's backdrop: the checker (or white), with the background mixed over it. Opaque.
@fragment
fn base_colours(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let xy = vec2<u32>(floor(pos.xy));
    var col = vec3<u32>(255u, 255u, 255u);
    let cell = params.ints.w;
    if (cell > 0u) {
        if (((xy.x / cell) + (xy.y / cell)) % 2u == 0u) {
            col = unpack_rgb(params.light.x);
        } else {
            col = unpack_rgb(params.dark.x);
        }
    }
    col = mix_px(col, params.bg.rgb, params.bg.a);
    return vec4<f32>(vec3<f32>(col), 255.0) / 255.0;
}

// `source` (the layer texture) mixed over `below`, with its alpha scaled by the strength, as `canvas::shade` does.
@fragment
fn mix_over(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let xy = vec2<i32>(floor(pos.xy));
    let s = to_bytes(textureLoad(layer, xy, 0));
    let d = to_bytes(textureLoad(below, xy, 0));
    let col = mix_px(d.rgb, s.rgb, s.a * params.ints.z / 100u);
    return vec4<f32>(vec3<f32>(col), 255.0) / 255.0;
}
";

/// The settings of one compositing pass, as the shader's `Params`: four vectors of four words. See `words`.
type Settings4 = [u32; 16];

/// The settings of a pass. `ints` holds the layer's opacity, its blend mode, the strength of an onion skin ghost (0
/// to 100), and the checker's cell size (0 for none). `light` and `dark` hold the checker's colours in their first
/// word, and `bg` the background's red, green, blue and alpha.
fn words(ints: [u32; 4], light: u32, dark: u32, bg: [u32; 4]) -> Settings4 {
    let mut out = [0u32; 16];
    out[..4].copy_from_slice(&ints);
    out[4] = light;
    out[8] = dark;
    out[12..].copy_from_slice(&bg);
    out
}

fn view(texture: &Texture) -> TextureView {
    texture.create_view(&TextureViewDescriptor::default())
}

/// A `w` by `h` texture for the sprite's intermediate images. It can be drawn to, sampled and copied.
fn sprite_texture(device: &Device, w: u32, h: u32, label: &str) -> Texture {
    device.create_texture(&TextureDescriptor {
        label: Some(label),
        size: Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsages::RENDER_ATTACHMENT
            | TextureUsages::TEXTURE_BINDING
            | TextureUsages::COPY_SRC
            | TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

/// A texture holding `pixels` as a `w` by `h` image. Pixels of the wrong count are read as clear, so that a bad
/// image cannot break the upload.
fn upload_pixels(device: &Device, queue: &Queue, w: u32, h: u32, pixels: &[Rgba]) -> Texture {
    let texture = sprite_texture(device, w, h, "Sprixel image");
    let count = (w * h) as usize;
    let pixels: std::borrow::Cow<[Rgba]> =
        if pixels.len() == count { pixels.into() } else { vec![CLEAR; count].into() };
    queue.write_texture(
        texture.as_image_copy(),
        pixels.as_flattened(),
        TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
        Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    texture
}

/// Draws the sprite's layers, backdrop and onion skin on the GPU. The shaders follow `core::blend`, `core::over`
/// and `core::mix` in the same order of operations, so the results agree with the CPU to within rounding. Every
/// pass writes only the rectangle it is given, so a part of a texture can be drawn again without touching the rest.
pub(super) struct Compositor {
    blend: RenderPipeline,
    base: RenderPipeline,
    mix: RenderPipeline,
    layout: BindGroupLayout,
}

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
        let pipeline = |entry: &str| {
            device.create_render_pipeline(&RenderPipelineDescriptor {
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
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    // Each shader writes the whole pixel, so the target is replaced, not blended.
                    targets: &[Some(ColorTargetState {
                        format: TextureFormat::Rgba8Unorm,
                        blend: None,
                        write_mask: ColorWrites::ALL,
                    })],
                }),
                multiview: None,
                cache: None,
            })
        };
        Self { blend: pipeline("blend_layer"), base: pipeline("base_colours"), mix: pipeline("mix_over"), layout }
    }

    /// Clears all of `target` to transparent.
    pub(super) fn clear(&self, encoder: &mut CommandEncoder, target: &Texture) {
        let target = view(target);
        drop(encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("Sprixel clear"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &target,
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load: LoadOp::Clear(Color::TRANSPARENT), store: StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        }));
    }

    /// `layer`, scaled by `opacity` and blended with `mode`, laid over `below` into `target`, within `clip`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn blend_into(
        &self,
        device: &Device,
        encoder: &mut CommandEncoder,
        layer: &Texture,
        opacity: u8,
        mode: BlendMode,
        below: &Texture,
        target: &Texture,
        clip: Rect,
    ) {
        let mode = BlendMode::ALL.iter().position(|&m| m == mode).unwrap_or(0) as u32;
        let settings = words([opacity as u32, mode, 0, 0], 0, 0, [0; 4]);
        self.pass(device, encoder, &self.blend, &view(layer), &view(below), &settings, &view(target), clip);
    }

    /// The sprite's backdrop into `target`: the checker, or white without one, with the background over it. `scratch`
    /// is any texture of the same size. The pass binds it but does not read it.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn base_into(
        &self,
        device: &Device,
        encoder: &mut CommandEncoder,
        scratch: &Texture,
        checker: Option<(i32, u32, u32)>,
        background: Option<Rgba>,
        target: &Texture,
        clip: Rect,
    ) {
        let (cell, light, dark) = match checker {
            Some((cell, light, dark)) => (cell.max(1) as u32, light, dark),
            None => (0, 0xffffff, 0xffffff),
        };
        let bg = background.unwrap_or([0; 4]).map(u32::from);
        let scratch_view = view(scratch);
        let settings = words([0, 0, 0, cell], light, dark, bg);
        self.pass(device, encoder, &self.base, &scratch_view, &scratch_view, &settings, &view(target), clip);
    }

    /// `source` laid over `below` into `target`, with its alpha scaled by `strength` (0 to 100), as `canvas::shade`
    /// lays the onion skin ghosts and the composite over the backdrop.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn over_into(
        &self,
        device: &Device,
        encoder: &mut CommandEncoder,
        below: &Texture,
        source: &Texture,
        strength: u32,
        target: &Texture,
        clip: Rect,
    ) {
        let settings = words([0, 0, strength, 0], 0, 0, [0; 4]);
        self.pass(device, encoder, &self.mix, &view(source), &view(below), &settings, &view(target), clip);
    }

    /// One pass: `pipeline` reads `layer` and `below` with `settings` as its uniform, and writes `target` inside
    /// `clip`, which must lie within the target.
    #[allow(clippy::too_many_arguments)]
    fn pass(
        &self,
        device: &Device,
        encoder: &mut CommandEncoder,
        pipeline: &RenderPipeline,
        layer: &TextureView,
        below: &TextureView,
        settings: &Settings4,
        target: &TextureView,
        clip: Rect,
    ) {
        let bytes: Vec<u8> = settings.iter().flat_map(|word| word.to_le_bytes()).collect();
        let uniform = device.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("Sprixel compositing settings"),
            contents: &bytes,
            usage: BufferUsages::UNIFORM,
        });
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("Sprixel layer compositing"),
            layout: &self.layout,
            entries: &[
                BindGroupEntry { binding: 0, resource: BindingResource::TextureView(layer) },
                BindGroupEntry { binding: 1, resource: BindingResource::TextureView(below) },
                BindGroupEntry { binding: 2, resource: uniform.as_entire_binding() },
            ],
        });
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("Sprixel layer compositing"),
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
        pass.set_scissor_rect(clip.x as u32, clip.y as u32, clip.w as u32, clip.h as u32);
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// The effect filters' shader. Each entry point is one filter, with the formulas and constants of `effects.rs`.
/// Pixels outside the image are clear, as `Image::get` gives them.
const FILTER_SHADER: &str = "
struct Params {
    size: vec2<i32>,
    ints: vec2<i32>,
    colour0: vec4<u32>,
    colour1: vec4<u32>,
    kernel: array<vec4<f32>, 3>,
    extra: vec4<f32>,
};

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var<uniform> params: Params;

var<private> BAYER: array<f32, 16> = array<f32, 16>(
    0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0,
);

@vertex
fn full_screen(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32(i32(i & 1u) * 4 - 1);
    let y = f32(i32(i >> 1u) * 4 - 1);
    return vec4<f32>(x, y, 0.0, 1.0);
}

fn texel(x: i32, y: i32) -> vec4<u32> {
    return vec4<u32>(round(textureLoad(src, vec2<i32>(x, y), 0) * 255.0));
}

fn texel_or_clear(x: i32, y: i32) -> vec4<u32> {
    if (x < 0 || y < 0 || x >= params.size.x || y >= params.size.y) {
        return vec4<u32>(0u, 0u, 0u, 0u);
    }
    return texel(x, y);
}

fn to_u8(v: f32) -> u32 {
    return u32(clamp(round(v), 0.0, 255.0));
}

fn to_u8_rgb(v: vec3<f32>) -> vec3<u32> {
    return vec3<u32>(clamp(round(v), vec3<f32>(0.0), vec3<f32>(255.0)));
}

fn shown(c: vec4<u32>) -> vec4<f32> {
    return vec4<f32>(c) / 255.0;
}

fn coords(pos: vec4<f32>) -> vec2<i32> {
    return vec2<i32>(floor(pos.xy));
}

fn hash(x: u32, y: u32) -> u32 {
    var h = (x * 0x9E3779B1u) ^ (y * 0x85EBCA77u);
    h = h ^ (h >> 15u);
    h = h * 0x2C1B3C6Du;
    return h ^ (h >> 12u);
}

// Convolve: sharpen and blur. Colours are weighted by alpha, as `effects::convolve` does.
@fragment
fn f_convolve(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let xy = coords(pos);
    let x = xy.x;
    let y = xy.y;
    let centre = texel(x, y);
    var weight = 0.0;
    var alpha = 0.0;
    var rgb = vec3<f32>(0.0, 0.0, 0.0);
    for (var dy = 0; dy < 3; dy = dy + 1) {
        for (var dx = 0; dx < 3; dx = dx + 1) {
            let k = params.kernel[dy][dx];
            if (k != 0.0) {
                let p = texel(clamp(x + dx - 1, 0, params.size.x - 1), clamp(y + dy - 1, 0, params.size.y - 1));
                let a = f32(p.a) / 255.0;
                weight = weight + k * a;
                alpha = alpha + k * a;
                rgb = rgb + k * a * vec3<f32>(f32(p.r), f32(p.g), f32(p.b));
            }
        }
    }
    var colour = vec3<f32>(f32(centre.r), f32(centre.g), f32(centre.b));
    if (abs(weight) > 0.000001) {
        colour = rgb / weight;
    }
    return shown(vec4<u32>(to_u8_rgb(colour), to_u8(alpha * 255.0 / params.extra.x)));
}

// Pixelate: each block becomes the average of its pixels.
@fragment
fn f_pixelate(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let xy = coords(pos);
    let block = max(params.ints.x, 1);
    let bx = (xy.x / block) * block;
    let by = (xy.y / block) * block;
    let x_end = min(bx + block, params.size.x);
    let y_end = min(by + block, params.size.y);
    let count = f32((x_end - bx) * (y_end - by));
    var alpha_sum = 0.0;
    var rgb = vec3<f32>(0.0, 0.0, 0.0);
    for (var y = by; y < y_end; y = y + 1) {
        for (var x = bx; x < x_end; x = x + 1) {
            let p = texel(x, y);
            let a = f32(p.a) / 255.0;
            alpha_sum = alpha_sum + a;
            rgb = rgb + a * vec3<f32>(f32(p.r), f32(p.g), f32(p.b));
        }
    }
    var colour = vec3<u32>(0u, 0u, 0u);
    if (alpha_sum > 0.0) {
        colour = to_u8_rgb(rgb / alpha_sum);
    }
    return shown(vec4<u32>(colour, to_u8(alpha_sum * 255.0 / count)));
}

// Outline: clear pixels next to the artwork take the outline colour.
@fragment
fn f_outline(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let xy = coords(pos);
    let x = xy.x;
    let y = xy.y;
    let p = texel(x, y);
    if (p.a != 0u) {
        return shown(p);
    }
    let touches = texel_or_clear(x + 1, y).a != 0u || texel_or_clear(x - 1, y).a != 0u
        || texel_or_clear(x, y + 1).a != 0u || texel_or_clear(x, y - 1).a != 0u;
    if (touches) {
        return shown(params.colour0);
    }
    return shown(p);
}

// Drop shadow: a clear pixel where the artwork would fall when moved by (ints.x, ints.y).
@fragment
fn f_drop_shadow(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let xy = coords(pos);
    let p = texel(xy.x, xy.y);
    if (p.a == 0u && texel_or_clear(xy.x - params.ints.x, xy.y - params.ints.y).a != 0u) {
        return shown(vec4<u32>(0u, 0u, 0u, 128u));
    }
    return shown(p);
}

// Glow: clear pixels within `radius` of the artwork take a fading share of the glow colour.
@fragment
fn f_glow(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let xy = coords(pos);
    let x = xy.x;
    let y = xy.y;
    let p = texel(x, y);
    if (p.a != 0u) {
        return shown(p);
    }
    let radius = params.ints.x;
    var found = 0;
    for (var d = 1; d <= radius; d = d + 1) {
        if (found != 0) {
            break;
        }
        for (var dy = -d; dy <= d; dy = dy + 1) {
            for (var dx = -d; dx <= d; dx = dx + 1) {
                if (texel_or_clear(x + dx, y + dy).a != 0u) {
                    found = d;
                }
            }
        }
    }
    if (found != 0) {
        let alpha = (params.colour0.w * u32(radius + 1 - found)) / u32(radius + 1);
        return shown(vec4<u32>(params.colour0.rgb, alpha));
    }
    return shown(p);
}

// Gradient map: brightness mapped onto a ramp from colour0 to colour1. Alpha is kept.
@fragment
fn f_gradient_map(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let xy = coords(pos);
    let p = texel(xy.x, xy.y);
    let t = (0.299 * f32(p.r) + 0.587 * f32(p.g) + 0.114 * f32(p.b)) / 255.0;
    let dark = vec3<f32>(f32(params.colour0.r), f32(params.colour0.g), f32(params.colour0.b));
    let light = vec3<f32>(f32(params.colour1.r), f32(params.colour1.g), f32(params.colour1.b));
    return shown(vec4<u32>(to_u8_rgb(dark + (light - dark) * t), p.a));
}

// Noise: opaque pixels move by up to ints.x either way, by a hash of their position. ints.y is the hash range.
@fragment
fn f_noise(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let xy = coords(pos);
    let p = texel(xy.x, xy.y);
    if (p.a == 0u) {
        return shown(p);
    }
    let h = hash(u32(xy.x), u32(xy.y));
    let delta = i32(h % u32(params.ints.y)) - params.ints.x;
    let channels = vec3<i32>(i32(p.r), i32(p.g), i32(p.b)) + vec3<i32>(delta);
    let shifted = vec3<u32>(clamp(channels, vec3<i32>(0), vec3<i32>(255)));
    return shown(vec4<u32>(shifted, p.a));
}

// Dither: an ordered (Bayer) pattern chooses the step of each channel. extra.y is the step size.
@fragment
fn f_dither(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let xy = coords(pos);
    let x = xy.x;
    let y = xy.y;
    let p = texel(x, y);
    if (p.a == 0u) {
        return shown(p);
    }
    let t = (BAYER[(y % 4) * 4 + (x % 4)] + 0.5) / 16.0;
    let step = params.extra.y;
    let v = vec3<f32>(f32(p.r), f32(p.g), f32(p.b));
    let q = to_u8_rgb(floor(v / step + vec3<f32>(t)) * step);
    return shown(vec4<u32>(q, p.a));
}
";

/// The settings of one filter pass, as the shader's `Params` uniform: 112 bytes.
struct FilterParams {
    size: [i32; 2],
    ints: [i32; 2],
    colour0: [u32; 4],
    colour1: [u32; 4],
    kernel: [[f32; 4]; 3],
    extra: [f32; 4],
}

impl FilterParams {
    fn bytes(&self) -> [u8; 112] {
        let mut b = [0u8; 112];
        let mut put = |at: usize, v: [u8; 4]| b[at..at + 4].copy_from_slice(&v);
        put(0, self.size[0].to_le_bytes());
        put(4, self.size[1].to_le_bytes());
        put(8, self.ints[0].to_le_bytes());
        put(12, self.ints[1].to_le_bytes());
        for i in 0..4 {
            put(16 + 4 * i, self.colour0[i].to_le_bytes());
            put(32 + 4 * i, self.colour1[i].to_le_bytes());
        }
        for (r, row) in self.kernel.iter().enumerate() {
            for (c, v) in row.iter().enumerate() {
                put(48 + 16 * r + 4 * c, v.to_le_bytes());
            }
        }
        for (i, v) in self.extra.iter().enumerate() {
            put(96 + 4 * i, v.to_le_bytes());
        }
        b
    }
}

/// The shader entry point and settings that run `step` on a `w` by `h` image.
fn filter_plan(step: Filter, w: u32, h: u32) -> (&'static str, FilterParams) {
    let base = FilterParams {
        size: [w as i32, h as i32],
        ints: [0, 0],
        colour0: [0; 4],
        colour1: [0; 4],
        kernel: [[0.0; 4]; 3],
        extra: [1.0, 0.0, 0.0, 0.0],
    };
    let rgba = |c: Rgba| c.map(u32::from);
    let with_kernel = |(rows, divisor): &Kernel| {
        let mut p = FilterParams { kernel: [[0.0; 4]; 3], ..base };
        for r in 0..3 {
            for c in 0..3 {
                p.kernel[r][c] = rows[r][c];
            }
        }
        p.extra[0] = *divisor;
        p
    };
    match step {
        Filter::Sharpen => ("f_convolve", with_kernel(&SHARPEN)),
        Filter::Blur => ("f_convolve", with_kernel(&BLUR)),
        Filter::Outline(c) => FilterParams { colour0: rgba(c), ..base }.with("f_outline"),
        Filter::DropShadow => FilterParams { ints: [1, 1], ..base }.with("f_drop_shadow"),
        Filter::Glow(c) => FilterParams { ints: [2, 0], colour0: rgba(c), ..base }.with("f_glow"),
        Filter::GradientMap(dark, light) => {
            FilterParams { colour0: rgba(dark), colour1: rgba(light), ..base }.with("f_gradient_map")
        }
        Filter::Noise(amount) => {
            let span = 2 * amount.clamp(0, 100) as u32 + 1;
            FilterParams { ints: [amount, span as i32], ..base }.with("f_noise")
        }
        Filter::Dither(levels) => {
            let levels = levels.clamp(2, 16) as f32;
            FilterParams { extra: [1.0, 255.0 / (levels - 1.0), 0.0, 0.0], ..base }.with("f_dither")
        }
        Filter::Pixelate(block) => FilterParams { ints: [block.max(1) as i32, 0], ..base }.with("f_pixelate"),
    }
}

impl FilterParams {
    fn with(self, entry: &'static str) -> (&'static str, FilterParams) {
        (entry, self)
    }
}

const FILTER_ENTRIES: [&str; 8] =
    ["f_convolve", "f_pixelate", "f_outline", "f_drop_shadow", "f_glow", "f_gradient_map", "f_noise", "f_dither"];

/// Runs effect filters on the GPU, one pass per filter, in the same order and with the same rounding as
/// `effects::run_pipeline`.
pub(super) struct Filters {
    pipelines: Vec<(&'static str, RenderPipeline)>,
    layout: BindGroupLayout,
}

impl Filters {
    pub(super) fn new(device: &Device) -> Self {
        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("Sprixel filters"),
            source: ShaderSource::Wgsl(FILTER_SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("Sprixel filters"),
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
            label: Some("Sprixel filters"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipelines = FILTER_ENTRIES
            .iter()
            .map(|&entry| {
                let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
                    label: Some("Sprixel filters"),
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
                        entry_point: Some(entry),
                        compilation_options: Default::default(),
                        targets: &[Some(ColorTargetState {
                            format: TextureFormat::Rgba8Unorm,
                            blend: None,
                            write_mask: ColorWrites::ALL,
                        })],
                    }),
                    multiview: None,
                    cache: None,
                });
                (entry, pipeline)
            })
            .collect();
        Self { pipelines, layout }
    }

    /// Runs `steps` in order on `input`, a `w` by `h` texture, recording the passes into `encoder`. Returns the
    /// result, which is `input` itself when there are no steps.
    pub(super) fn run(
        &self,
        device: &Device,
        encoder: &mut CommandEncoder,
        input: Texture,
        w: u32,
        h: u32,
        steps: &[Filter],
    ) -> Texture {
        let mut current = input;
        if steps.is_empty() {
            return current;
        }
        let mut next = sprite_texture(device, w, h, "Sprixel filtered image");
        for &step in steps {
            let (entry, params) = filter_plan(step, w, h);
            let Some((_, pipeline)) = self.pipelines.iter().find(|(name, _)| *name == entry) else { continue };
            let settings = device.create_buffer_init(&util::BufferInitDescriptor {
                label: Some("Sprixel filter settings"),
                contents: &params.bytes(),
                usage: BufferUsages::UNIFORM,
            });
            let source = current.create_view(&TextureViewDescriptor::default());
            let group = device.create_bind_group(&BindGroupDescriptor {
                label: Some("Sprixel filters"),
                layout: &self.layout,
                entries: &[
                    BindGroupEntry { binding: 0, resource: BindingResource::TextureView(&source) },
                    BindGroupEntry { binding: 1, resource: settings.as_entire_binding() },
                ],
            });
            let target = next.create_view(&TextureViewDescriptor::default());
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("Sprixel filter"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations { load: LoadOp::Load, store: StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
            drop(pass);
            std::mem::swap(&mut current, &mut next);
        }
        current
    }
}

/// The settings a sprite's textures are made for. When any of them changes, the textures are made again from the
/// start.
#[derive(PartialEq)]
struct Settings {
    w: u32,
    h: u32,
    layers: Vec<(Vec<Filter>, u8, BlendMode)>,
    checker: Option<(i32, u32, u32)>,
    background: Option<Rgba>,
    ghosts: Vec<u32>,
    ghosts_in_front: bool,
}

impl Settings {
    fn of(s: &SpriteLayers) -> Self {
        Self {
            w: s.w as u32,
            h: s.h as u32,
            layers: s.layers.iter().map(|l| (l.filters.clone(), l.opacity, l.mode)).collect(),
            checker: s.checker,
            background: s.background,
            ghosts: s.ghosts.iter().map(|(_, strength)| *strength).collect(),
            ghosts_in_front: s.ghosts_in_front,
        }
    }
}

/// A texture that follows one image: a layer's cel, or an onion skin ghost. The image it was made from is kept, so
/// that the next frame can tell which of its tiles changed.
struct Slot {
    cel: Arc<Image>,
    filters: Vec<Filter>,
    texture: Texture,
}

/// The textures of one sprite, made for `settings`. Each frame only the parts that changed are drawn again.
struct Drawn {
    settings: Settings,
    layers: Vec<Option<Slot>>,
    ghosts: Vec<Option<Slot>>,
    /// Transparent pixels, which the first layer is blended over.
    blank: Texture,
    /// The composite after each layer.
    stack: Vec<Texture>,
    /// The sprite after each stage of the backdrop and onion skin. The last one is the sprite's colours.
    stages: Vec<Texture>,
}

impl Drawn {
    fn new(device: &Device, settings: Settings) -> Self {
        let (w, h) = (settings.w, settings.h);
        let layers = settings.layers.iter().map(|_| None).collect();
        let ghosts = settings.ghosts.iter().map(|_| None).collect();
        let blank = sprite_texture(device, w, h, "Sprixel blank");
        let stack = settings.layers.iter().map(|_| sprite_texture(device, w, h, "Sprixel composite")).collect();
        let stages = (0..settings.ghosts.len() + 2).map(|_| sprite_texture(device, w, h, "Sprixel sprite")).collect();
        Self { settings, layers, ghosts, blank, stack, stages }
    }
}

/// One step of the sprite's backdrop and onion skin, in the order they are laid down.
#[derive(Clone, Copy)]
enum Stage {
    Base,
    /// An onion skin ghost, by its index, at this strength.
    Ghost(usize, u32),
    Composite,
}

/// Brings `slot` up to date with `cel`, drawn with `steps` into a texture of `size`. Returns the part of the texture
/// that changed, or None when nothing did. A new slot, or any change to filtered content, draws the whole texture.
/// A change to plain pixels copies only the tiles that changed.
#[allow(clippy::too_many_arguments)]
fn refresh(
    device: &Device,
    queue: &Queue,
    filters: &Filters,
    encoder: &mut CommandEncoder,
    size: (u32, u32),
    slot: &mut Option<Slot>,
    cel: &Arc<Image>,
    steps: &[Filter],
) -> Option<Rect> {
    let (w, h) = size;
    if let Some(current) = slot.as_mut() {
        if Arc::ptr_eq(&current.cel, cel) && current.filters == steps {
            return None;
        }
        let same_size = cel.w == w as usize && cel.h == h as usize;
        if same_size && current.filters.is_empty() && steps.is_empty() {
            let changed = cel.changed_rect(&current.cel);
            current.cel = cel.clone();
            let rect = changed?;
            write_region(queue, &current.texture, cel, rect);
            return Some(rect);
        }
    }
    let input = upload_pixels(device, queue, w, h, &cel.to_pixels());
    let texture = filters.run(device, encoder, input, w, h, steps);
    *slot = Some(Slot { cel: cel.clone(), filters: steps.to_vec(), texture });
    Some(Rect::new(0, 0, w as i32, h as i32))
}

/// Writes the pixels of `image` inside `rect` into `texture`, which is the size of the image.
fn write_region(queue: &Queue, texture: &Texture, image: &Image, rect: Rect) {
    let pixels: Vec<Rgba> =
        (rect.y..rect.bottom()).flat_map(|y| (rect.x..rect.right()).map(move |x| image.get(x, y))).collect();
    queue.write_texture(
        TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: Origin3d { x: rect.x as u32, y: rect.y as u32, z: 0 },
            aspect: TextureAspect::All,
        },
        pixels.as_flattened(),
        TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(rect.w as u32 * 4),
            rows_per_image: Some(rect.h as u32),
        },
        Extent3d { width: rect.w as u32, height: rect.h as u32, depth_or_array_layers: 1 },
    );
}

/// The rectangle covering both `a` and `b`, either of which may be absent.
fn union(a: Option<Rect>, b: Option<Rect>) -> Option<Rect> {
    match (a, b) {
        (Some(a), Some(b)) => {
            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
            Some(Rect::new(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y))
        }
        (a, None) => a,
        (None, b) => b,
    }
}

/// Draws a sprite from its parts on the GPU, in the order `canvas::shade` composes them. Each image is uploaded
/// once and kept. A change to a cel's plain pixels copies only the tiles that changed, and only the part of the
/// sprite that the change reaches is composed again. When nothing changed, the last colours are used as they are.
pub(super) struct Sprites {
    compositor: Compositor,
    filters: Filters,
    drawn: Option<Drawn>,
}

impl Sprites {
    pub(super) fn new(device: &Device) -> Self {
        Self { compositor: Compositor::new(device), filters: Filters::new(device), drawn: None }
    }

    /// The sprite's colours as a texture of the sprite's size. The texture is kept until the sprite changes, so the
    /// caller must not hold it across a later call. None if a part of the sprite could not be drawn.
    pub(super) fn render(&mut self, device: &Device, queue: &Queue, s: &SpriteLayers) -> Option<&Texture> {
        self.update(device, queue, s)?;
        self.drawn.as_ref()?.stages.last()
    }

    /// Brings the sprite's textures up to date with `s`. None if a part of the sprite could not be drawn.
    fn update(&mut self, device: &Device, queue: &Queue, s: &SpriteLayers) -> Option<()> {
        let settings = Settings::of(s);
        let fresh = !self.drawn.as_ref().is_some_and(|d| d.settings == settings);
        if fresh {
            self.drawn = Some(Drawn::new(device, settings));
        }
        let Sprites { compositor, filters, drawn } = self;
        let Drawn { layers, ghosts, blank, stack, stages, .. } = drawn.as_mut()?;
        let (w, h) = (s.w as u32, s.h as u32);
        let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
        let mut damage = None;
        if fresh {
            compositor.clear(&mut encoder, blank);
            damage = Some(Rect::new(0, 0, s.w as i32, s.h as i32));
        }
        for (slot, layer) in layers.iter_mut().zip(&s.layers) {
            let changed = refresh(device, queue, filters, &mut encoder, (w, h), slot, &layer.cel, &layer.filters);
            damage = union(damage, changed);
        }
        for (slot, (ghost, _)) in ghosts.iter_mut().zip(&s.ghosts) {
            let changed = refresh(device, queue, filters, &mut encoder, (w, h), slot, ghost, &[]);
            damage = union(damage, changed);
        }
        let Some(clip) = damage else { return Some(()) };

        // The layers, each blended over the composite below it, within the damaged part only.
        for (k, layer) in s.layers.iter().enumerate() {
            let (done, rest) = stack.split_at_mut(k);
            let below = done.last().unwrap_or(&*blank);
            let (Some(Some(slot)), Some(target)) = (layers.get(k), rest.first()) else { return None };
            compositor.blend_into(device, &mut encoder, &slot.texture, layer.opacity, layer.mode, below, target, clip);
        }
        let composed = stack.last().unwrap_or(&*blank);

        // The backdrop, then the onion skin, behind or in front of the composite as the sprite asks.
        let ghost_stages: Vec<Stage> =
            s.ghosts.iter().enumerate().map(|(i, (_, strength))| Stage::Ghost(i, *strength)).collect();
        let mut order = vec![Stage::Base];
        if !s.ghosts_in_front {
            order.extend_from_slice(&ghost_stages);
        }
        order.push(Stage::Composite);
        if s.ghosts_in_front {
            order.extend_from_slice(&ghost_stages);
        }
        for (j, stage) in order.into_iter().enumerate() {
            let (done, rest) = stages.split_at_mut(j);
            let target = rest.first()?;
            let below = done.last();
            match stage {
                Stage::Base => {
                    compositor.base_into(device, &mut encoder, composed, s.checker, s.background, target, clip)
                }
                Stage::Ghost(i, strength) => {
                    let (Some(below), Some(Some(ghost))) = (below, ghosts.get(i)) else { return None };
                    compositor.over_into(device, &mut encoder, below, &ghost.texture, strength, target, clip);
                }
                Stage::Composite => {
                    let below = below?;
                    compositor.over_into(device, &mut encoder, below, composed, 100, target, clip);
                }
            }
        }
        queue.submit([encoder.finish()]);
        Some(())
    }
}

#[cfg(test)]
mod scene_budget_tests {
    use super::*;

    fn scene(w: usize, h: usize, layers: usize) -> SpriteLayers {
        let cel = Arc::new(crate::doc::Image::new(w, h));
        SpriteLayers {
            w,
            h,
            layers: (0..layers)
                .map(|index| crate::doc::BlendedLayer {
                    index,
                    cel: Arc::clone(&cel),
                    filters: Vec::new(),
                    opacity: 255,
                    mode: crate::core::BlendMode::Normal,
                })
                .collect(),
            checker: None,
            background: None,
            ghosts: Vec::new(),
            ghosts_in_front: false,
        }
    }

    #[test]
    fn ordinary_sprites_stay_on_the_gpu() {
        assert!(scene_fits(&scene(2048, 2048, 8)), "a 2048 sprite with 8 layers is well within the budget");
        assert!(scene_fits(&scene(4096, 4096, 4)), "a 4096 sprite with 4 layers fits");
    }

    #[test]
    fn a_very_large_sprite_is_drawn_from_its_cpu_pixels() {
        assert!(!scene_fits(&scene(8192, 8192, 1)), "one 8192 layer needs more than the budget");
        assert!(!scene_fits(&scene(8192, 8192, 4)));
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

/// A device for drawing offscreen, or None when this machine has no adapter.
#[cfg(test)]
fn offscreen_device() -> Option<(Device, Queue)> {
    let instance = Instance::new(&InstanceDescriptor { backends: Backends::PRIMARY, ..Default::default() });
    let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions::default())).ok()?;
    pollster::block_on(adapter.request_device(&DeviceDescriptor::default())).ok()
}

/// Reads a texture back as RGBA pixels.
#[cfg(test)]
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

/// The largest difference in any channel between two 0xRRGGBB colours.
#[cfg(test)]
fn largest_difference(a: u32, b: u32) -> u32 {
    (0..3).map(|i| ((a >> (8 * i)) & 255).abs_diff((b >> (8 * i)) & 255)).max().unwrap_or(0)
}

/// A fixed pattern with some clear pixels, so the tests are the same every run.
#[cfg(test)]
fn pattern(w: usize, h: usize, seed: u32) -> Vec<Rgba> {
    let mut seed = seed;
    let mut next = move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 24) as u8
    };
    (0..w * h)
        .map(|_| {
            let (r, g, b, a) = (next(), next(), next(), next());
            if a < 80 {
                [0, 0, 0, 0]
            } else {
                [r, g, b, 255]
            }
        })
        .collect()
}

/// A sprite of 40 by 30 pixels with two visible layers (the upper one blurred and multiplied at 180), a checker,
/// a translucent background and one onion skin ghost, in front of the composite or behind it.
#[cfg(test)]
fn sample_scene(ghosts_in_front: bool) -> SpriteLayers {
    let (w, h) = (40usize, 30usize);
    let layer = |index: usize, cel: Vec<Rgba>, filters: Vec<Filter>, opacity: u8, mode: BlendMode| BlendedLayer {
        index,
        cel: Arc::new(Image::from_pixels(w, h, cel)),
        filters,
        opacity,
        mode,
    };
    SpriteLayers {
        w,
        h,
        layers: vec![
            layer(0, pattern(w, h, 0x9e37_79b9), vec![], 255, BlendMode::Normal),
            layer(1, pattern(w, h, 0x2545_f491), vec![Filter::Blur], 180, BlendMode::Multiply),
        ],
        checker: Some((4, 0xf0f0f0, 0xd0d0d0)),
        background: Some([10, 200, 90, 120]),
        ghosts: vec![(Arc::new(Image::from_pixels(w, h, pattern(w, h, 0x0bad_f00d))), 60)],
        ghosts_in_front,
    }
}

#[cfg(test)]
mod replay_tests {
    use super::*;
    use crate::canvas::shade;
    use crate::icons::Icon;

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
        let mut sprites = Sprites::new(device);
        let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
        replay.draw(device, queue, &mut sprites, &mut encoder, &view, cv);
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
        // Pixel text at two scales, one of them over the panel and partly clipped.
        cv.pixel_text(8, 52, "GPU TEXT 1", 1, 0xe0e0ff);
        cv.pixel_text(50, 30, "Big", 2, 0xffe080);
        // A picture of blocks, clipped on one side, drawn over the panel.
        let pixels = vec![0xff0000, 0x00ff00, 0x0000ff, 0xffff00, 0x00ffff, 0xff00ff];
        let old = cv.push_clip(Rect::new(52, 0, 40, 40));
        cv.picture(Rc::new(Picture::from_pixels(3, 2, pixels)), 50, 2, 5, 4);
        cv.pop_clip(old);
        let software = cv.buffer().to_vec();
        let gpu = draw_on_gpu(&device, &queue, &cv);
        let worst = software.iter().zip(&gpu).map(|(&a, &b)| largest_difference(a, b)).max().unwrap_or(0);
        // The GPU blends in floating point and the software path in integers, so they may differ by one level.
        assert!(worst <= 1, "the GPU differs from the software path by {worst} levels");
    }

    #[test]
    fn the_gpu_draws_a_sprite_picture_like_the_software_path() {
        let Some((device, queue)) = offscreen_device() else {
            eprintln!("no GPU adapter on this machine: the GPU sprite comparison was not run");
            return;
        };
        // Only a part of the sprite is drawn, from its own origin, with two screen pixels to each picture pixel.
        let scene = Rc::new(sample_scene(true));
        let cpu_scene = scene.clone();
        let picture = Picture::lazy(20, 15, (5, 3), scene, move || shade(&cpu_scene, 5, 3, 25, 18));
        let mut cv = Canvas::new(64, 48);
        cv.clear(0x101010);
        cv.picture(Rc::new(picture), 10, 8, 2, 2);
        let software = cv.buffer().to_vec();
        let gpu = draw_on_gpu(&device, &queue, &cv);
        let worst = software.iter().zip(&gpu).map(|(&a, &b)| largest_difference(a, b)).max().unwrap_or(0);
        eprintln!("sprite picture: largest difference {worst} levels");
        assert!(worst <= 2, "the GPU sprite differs from the software path by {worst} levels");
    }
}

#[cfg(test)]
mod compositor_tests {
    use super::*;
    use crate::canvas::shade;
    use crate::doc::with_opacity;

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

    /// Blends `layers`, bottom first, on the GPU, from clear pixels, as the sprite's composite does.
    fn gpu_composite(
        compositor: &Compositor,
        device: &Device,
        queue: &Queue,
        w: u32,
        h: u32,
        layers: &[(Vec<Rgba>, u8, BlendMode)],
    ) -> Texture {
        let whole = Rect::new(0, 0, w as i32, h as i32);
        let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
        let mut below = sprite_texture(device, w, h, "Sprixel test composite");
        compositor.clear(&mut encoder, &below);
        for (pixels, opacity, mode) in layers {
            let layer = upload_pixels(device, queue, w, h, pixels);
            let above = sprite_texture(device, w, h, "Sprixel test composite");
            compositor.blend_into(device, &mut encoder, &layer, *opacity, *mode, &below, &above, whole);
            below = above;
        }
        queue.submit([encoder.finish()]);
        below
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
        let texture = gpu_composite(&compositor, &device, &queue, w, h, &layers);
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

    #[test]
    fn the_gpu_renders_a_sprite_like_the_cpu() {
        let Some((device, queue)) = offscreen_device() else {
            eprintln!("no GPU adapter on this machine: the GPU sprite render was not compared");
            return;
        };
        let mut sprites = Sprites::new(&device);
        for ghosts_in_front in [false, true] {
            let scene = sample_scene(ghosts_in_front);
            let got = sprite_colours(&mut sprites, &device, &queue, &scene);
            let expected = shade(&scene, 0, 0, scene.w as i32, scene.h as i32);
            let worst = got.iter().zip(&expected).map(|(&g, &e)| largest_difference(g, e)).max().unwrap_or(0);
            eprintln!("ghosts in front: {ghosts_in_front}: largest difference {worst} levels");
            assert!(worst <= 2, "the GPU sprite differs from the CPU by {worst} levels");
        }
    }

    /// Draws `scene` with `sprites` and reads its colours back as 0xRRGGBB.
    fn sprite_colours(sprites: &mut Sprites, device: &Device, queue: &Queue, scene: &SpriteLayers) -> Vec<u32> {
        let texture = sprites.render(device, queue, scene).expect("the sprite draws");
        let (w, h) = (scene.w as u32, scene.h as u32);
        read_rgba(device, queue, texture, w, h).iter().map(|&c| crate::core::rgba_to_u32(c)).collect()
    }

    #[test]
    fn an_edit_redraws_only_its_part_and_matches_a_full_redraw() {
        let Some((device, queue)) = offscreen_device() else {
            eprintln!("no GPU adapter on this machine: the GPU partial redraw was not compared");
            return;
        };
        let mut scene = sample_scene(true);
        let mut sprites = Sprites::new(&device);
        sprite_colours(&mut sprites, &device, &queue, &scene);
        // A plain bottom layer is edited first, then the blurred top layer, which is filtered again in full. Each
        // time the sprite is drawn from the last frame, and compared with one drawn from nothing.
        for (layer, colour) in [(0usize, [9u8, 250, 30, 255]), (1, [250, 10, 200, 255])] {
            let mut image = (*scene.layers[layer].cel).clone();
            for y in 6..11 {
                for x in 3..9 {
                    image.set(x, y, colour);
                }
            }
            scene.layers[layer].cel = Arc::new(image);
            let partial = sprite_colours(&mut sprites, &device, &queue, &scene);
            let full = sprite_colours(&mut Sprites::new(&device), &device, &queue, &scene);
            let expected = shade(&scene, 0, 0, scene.w as i32, scene.h as i32);
            let worst = partial.iter().zip(&full).map(|(&a, &b)| largest_difference(a, b)).max().unwrap_or(0);
            let against_cpu = partial.iter().zip(&expected).map(|(&a, &b)| largest_difference(a, b)).max().unwrap_or(0);
            eprintln!("edit to layer {layer}: partial against full {worst} levels, against CPU {against_cpu} levels");
            assert!(worst <= 1, "the partial redraw differs from a full redraw by {worst} levels");
            assert!(against_cpu <= 2, "the partial redraw differs from the CPU by {against_cpu} levels");
        }
        // Nothing changed: the same colours come back.
        let again = sprite_colours(&mut sprites, &device, &queue, &scene);
        let full = sprite_colours(&mut Sprites::new(&device), &device, &queue, &scene);
        let worst = again.iter().zip(&full).map(|(&a, &b)| largest_difference(a, b)).max().unwrap_or(0);
        assert!(worst <= 1, "an unchanged sprite differs from a full redraw by {worst} levels");
    }
}

#[cfg(test)]
mod filter_tests {
    use super::*;
    use crate::doc::Image;

    /// Runs `steps` on the GPU over `pixels` and returns the result as a texture.
    fn apply(
        filters: &Filters,
        device: &Device,
        queue: &Queue,
        w: u32,
        h: u32,
        pixels: &[Rgba],
        steps: &[Filter],
    ) -> Texture {
        let input = upload_pixels(device, queue, w, h, pixels);
        let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
        let output = filters.run(device, &mut encoder, input, w, h, steps);
        queue.submit([encoder.finish()]);
        output
    }

    #[test]
    fn the_gpu_runs_every_filter_like_the_cpu() {
        let Some((device, queue)) = offscreen_device() else {
            eprintln!("no GPU adapter on this machine: the GPU filter comparison was not run");
            return;
        };
        let (w, h) = (19usize, 13usize);
        let pixels = pattern(w, h, 0x2545_f491);
        let img = Image::from_pixels(w, h, pixels.clone());
        let filters = Filters::new(&device);
        let cases: Vec<(&str, Vec<Filter>)> = vec![
            ("sharpen", vec![Filter::Sharpen]),
            ("blur", vec![Filter::Blur]),
            ("outline", vec![Filter::Outline([255, 0, 128, 255])]),
            ("drop shadow", vec![Filter::DropShadow]),
            ("glow", vec![Filter::Glow([40, 200, 255, 200])]),
            ("gradient map", vec![Filter::GradientMap([10, 20, 60, 255], [250, 240, 180, 255])]),
            ("noise", vec![Filter::Noise(30)]),
            ("dither", vec![Filter::Dither(4)]),
            ("pixelate", vec![Filter::Pixelate(3)]),
            ("chain", vec![Filter::Blur, Filter::Noise(20), Filter::Pixelate(2)]),
        ];
        for (name, steps) in cases {
            let expected = crate::effects::run_pipeline(&steps, &img).to_pixels();
            let texture = apply(&filters, &device, &queue, w as u32, h as u32, &pixels, &steps);
            let got = read_rgba(&device, &queue, &texture, w as u32, h as u32);
            let mut worst = 0u8;
            for (g, e) in got.iter().zip(&expected) {
                for c in 0..4 {
                    worst = worst.max(g[c].abs_diff(e[c]));
                }
            }
            eprintln!("{name}: largest difference {worst} levels");
            // Float rounding at the halfway points can differ by one level between the two sides.
            assert!(worst <= 2, "{name}: the GPU differs from the CPU by {worst} levels");
        }
    }
}
