//! wgpu presentation of the editor framebuffer. Window and surface ownership
//! stay in the platform layer, and the editor can still render without a GPU.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use wgpu::*;
use winit::window::Window;

pub(super) struct Gpu {
    surface: Surface<'static>,
    device: Device,
    queue: Queue,
    config: SurfaceConfiguration,
    /// The presentation modes this surface supports, for `set_vsync`.
    present_modes: Vec<PresentMode>,
    blitter: util::TextureBlitter,
    texture: Option<Texture>,
    previous: Vec<u32>,
    pixels: Vec<u8>,
    failed: Arc<AtomicBool>,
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
        Ok(Self {
            surface,
            device,
            queue,
            config,
            present_modes,
            blitter,
            texture: None,
            previous: Vec::new(),
            pixels: Vec::new(),
            failed,
        })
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
    pub(super) fn present(&mut self, window: &Window, buf: &[u32], w: u32, h: u32) -> bool {
        let limit = self.device.limits().max_texture_dimension_2d;
        if self.failed.load(Ordering::Relaxed) || w > limit || h > limit {
            return false;
        }
        if self.texture.is_none() || (self.config.width, self.config.height) != (w, h) {
            self.previous.clear();
            self.config.width = w;
            self.config.height = h;
            self.surface.configure(&self.device, &self.config);
            // The CPU framebuffer contains display-encoded RGB values. Match the
            // surface's transfer function so the blit preserves those values.
            let format =
                if self.config.format.is_srgb() { TextureFormat::Rgba8UnormSrgb } else { TextureFormat::Rgba8Unorm };
            self.texture = Some(self.device.create_texture(&TextureDescriptor {
                label: Some("Sprixel framebuffer"),
                size: Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format,
                usage: TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            }));
        }
        if self.failed.load(Ordering::Relaxed) {
            return false;
        }
        let frame = match self.surface.get_current_texture() {
            Ok(frame) => frame,
            Err(SurfaceError::Timeout) => return true,
            Err(SurfaceError::Lost | SurfaceError::Outdated) => {
                self.texture = None;
                return true;
            }
            Err(e) => {
                eprintln!("sprixel: GPU surface: {e}");
                return false;
            }
        };
        let Some(texture) = &self.texture else { return false };
        if let Some(rect) = super::changed_rect(buf, &self.previous, w as usize, h as usize) {
            self.pixels.clear();
            self.pixels.reserve(rect.w as usize * rect.h as usize * 4);
            for y in rect.y as usize..rect.bottom() as usize {
                let start = y * w as usize + rect.x as usize;
                let end = start + rect.w as usize;
                for &pixel in &buf[start..end] {
                    self.pixels.extend_from_slice(&[(pixel >> 16) as u8, (pixel >> 8) as u8, pixel as u8, 255]);
                }
            }
            self.queue.write_texture(
                TexelCopyTextureInfo {
                    origin: Origin3d { x: rect.x as u32, y: rect.y as u32, z: 0 },
                    ..texture.as_image_copy()
                },
                &self.pixels,
                TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(rect.w as u32 * 4),
                    rows_per_image: Some(rect.h as u32),
                },
                Extent3d { width: rect.w as u32, height: rect.h as u32, depth_or_array_layers: 1 },
            );
            // Remember exactly what is in the retained texture. Recreate the
            // entire snapshot only on the first frame or after a resize.
            if self.previous.len() != buf.len() {
                self.previous.extend_from_slice(buf);
            } else {
                for y in rect.y as usize..rect.bottom() as usize {
                    let start = y * w as usize + rect.x as usize;
                    let end = start + rect.w as usize;
                    self.previous[start..end].copy_from_slice(&buf[start..end]);
                }
            }
        }
        let mut encoder = self.device.create_command_encoder(&CommandEncoderDescriptor::default());
        self.blitter.copy(
            &self.device,
            &mut encoder,
            &texture.create_view(&TextureViewDescriptor::default()),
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
}
