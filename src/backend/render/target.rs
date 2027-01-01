//! What Ruffle draws on.

use std::cell::RefCell;
use std::fmt::Debug;
use std::iter;
use std::rc::Rc;

#[cfg(feature = "profiler")]
use profiling;
use ruffle_render_wgpu::target::{RenderTarget, RenderTargetFrame};

use super::RenderContext;
use super::opengl::GlFramebuffer;
use super::ui::UiPainter;
use super::vulkan::target::RetroImage;
use crate::backend::ui::UiOutput;

/// What the frontend shows, with the UI over the movie.
#[derive(Debug)]
pub struct RetroTarget {
    surface: Surface,
    /// In a cell, as [`RenderTarget::submit`] draws the UI but only gets `&self`.
    ui: RefCell<UiPainter>,
}

#[derive(Debug)]
pub enum Surface {
    /// The players before and after this one draw on it too.
    Vulkan(Rc<RetroImage>),
    OpenGl(GlFramebuffer),
}

#[derive(Debug)]
pub struct RetroTargetFrame(wgpu::TextureView);

impl RenderTargetFrame for RetroTargetFrame {
    fn view(&self) -> &wgpu::TextureView {
        &self.0
    }

    fn into_view(self) -> wgpu::TextureView {
        self.0
    }
}

impl RetroTarget {
    pub fn new(context: &RenderContext) -> Self {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroTarget::new");
        let surface = match context {
            RenderContext::Vulkan(context) => Surface::Vulkan(context.image.clone()),
            RenderContext::OpenGl(context) => Surface::OpenGl(GlFramebuffer::new(context)),
        };
        let ui = RefCell::new(UiPainter::new(&context.descriptors().device, surface.format()));

        Self { surface, ui }
    }

    /// Sets the UI that goes over the frames from the next submission on.
    pub fn set_ui(&self, device: &wgpu::Device, queue: &wgpu::Queue, ui: UiOutput) {
        self.ui.borrow_mut().set(device, queue, ui);
    }

    pub fn surface(&self) -> &Surface {
        &self.surface
    }
}

impl Surface {
    fn format(&self) -> wgpu::TextureFormat {
        match self {
            Self::Vulkan(image) => image.texture().format(),
            Self::OpenGl(_) => GlFramebuffer::FORMAT,
        }
    }

    fn size(&self) -> (u32, u32) {
        match self {
            Self::Vulkan(image) => (image.texture().width(), image.texture().height()),
            Self::OpenGl(framebuffer) => framebuffer.size(),
        }
    }
}

impl RenderTarget for RetroTarget {
    type Frame = RetroTargetFrame;

    fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroTarget::resize");
        if (width, height) == self.surface.size() {
            // Every new player sets its size, while the frontend may still show the last one's frame.
            return;
        }

        let format = self.format();
        match &mut self.surface {
            Surface::Vulkan(image) => {
                let new_image = RetroImage::new(device, (width, height), format);
                *image = Rc::new(new_image.expect("Ruffle should've kept the size within the device's limits"));
            }
            Surface::OpenGl(framebuffer) => framebuffer.set_size((width, height)),
        }
    }

    fn format(&self) -> wgpu::TextureFormat {
        self.surface.format()
    }

    fn width(&self) -> u32 {
        self.surface.size().0
    }

    fn height(&self) -> u32 {
        self.surface.size().1
    }

    fn get_next_texture(&mut self) -> Option<Self::Frame> {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroTarget::get_next_texture");
        let view = match &self.surface {
            Surface::Vulkan(image) => image.texture().create_view(&Default::default()),
            Surface::OpenGl(framebuffer) => framebuffer.texture().create_view(&Default::default()),
        };
        Some(RetroTargetFrame(view))
    }

    fn submit<I: IntoIterator<Item = wgpu::CommandBuffer>>(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        command_buffers: I,
        frame: Self::Frame,
    ) -> wgpu::SubmissionIndex {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroTarget::submit");

        let mut ui = self.ui.borrow_mut();
        let mut encoder = device.create_command_encoder(&Default::default());
        let size = [self.width(), self.height()];
        let ui_commands = ui.paint(device, queue, &mut encoder, frame.view(), size);

        match &self.surface {
            // Leaves the image in the layout that the frontend samples it in.
            Surface::Vulkan(image) => encoder.transition_resources(
                iter::empty(),
                iter::once(wgpu::TextureTransition {
                    texture: image.texture(),
                    selector: None,
                    state: wgpu::TextureUses::RESOURCE,
                }),
            ),
            Surface::OpenGl(_) => {}
        }

        // One submission, so that the frontend's video thread can't draw between the steps.
        let commands = command_buffers.into_iter().chain(ui_commands).chain([encoder.finish()]);
        let index = queue.submit(commands);
        ui.free_textures();
        index
    }
}
