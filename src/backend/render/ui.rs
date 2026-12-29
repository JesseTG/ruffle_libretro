//! Draws what `RetroUiBackend` wants on screen, with wgpu.

use std::fmt;

use egui_wgpu::{Renderer, RendererOptions, ScreenDescriptor};

use crate::backend::ui::UiOutput;

pub struct UiPainter {
    renderer: Renderer,
    /// What [`Self::paint`] draws.
    primitives: Vec<egui::ClippedPrimitive>,
    pixels_per_point: f32,
    /// Textures that the UI is done with, but may still be drawing.
    stale: Vec<egui::TextureId>,
}

impl UiPainter {
    /// `format` is that of the textures to draw on.
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        #[cfg(feature = "profiler")]
        profiling::scope!("UiPainter::new");

        Self {
            renderer: Renderer::new(device, format, RendererOptions::default()),
            primitives: Vec::new(),
            pixels_per_point: 1.0,
            stale: Vec::new(),
        }
    }

    /// Replaces what [`Self::paint`] draws, and takes in the textures that the UI made or changed.
    pub fn set(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, mut ui: UiOutput) {
        for (id, deltas) in ui.textures.set.drain() {
            for delta in &deltas {
                self.renderer.update_texture(device, queue, id, delta);
            }
        }
        self.stale.extend(ui.textures.free.drain());
        self.primitives = ui.primitives;
        self.pixels_per_point = ui.pixels_per_point;
    }

    /// Draws the UI over what `target` shows, which is `size` pixels wide and high.
    ///
    /// Returns the commands to submit before `encoder`'s.
    pub fn paint(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: [u32; 2],
    ) -> Vec<wgpu::CommandBuffer> {
        if self.primitives.is_empty() {
            return Vec::new();
        }

        #[cfg(feature = "profiler")]
        profiling::scope!("UiPainter::paint");

        let screen = ScreenDescriptor {
            size_in_pixels: size,
            pixels_per_point: self.pixels_per_point,
        };
        let commands = self
            .renderer
            .update_buffers(device, queue, encoder, &self.primitives, &screen);

        let mut pass = encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Ruffle UI"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            })
            .forget_lifetime(); // As egui-wgpu wants it. The pass still ends before the encoder goes on.
        self.renderer.render(&mut pass, &self.primitives, &screen);

        commands
    }

    /// Drops the textures that the UI is done with. Comes after the submission of what [`Self::paint`] recorded.
    pub fn free_textures(&mut self) {
        for id in self.stale.drain(..) {
            self.renderer.free_texture(&id);
        }
    }
}

// `RenderTarget` requires `Debug`, which egui-wgpu's renderer lacks.
impl fmt::Debug for UiPainter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UiPainter").finish_non_exhaustive()
    }
}
