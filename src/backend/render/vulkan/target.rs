use std::cell::RefCell;
use std::fmt::Debug;
use std::iter;
use std::rc::Rc;

use ash::vk;
#[cfg(feature = "profiler")]
use profiling;
use ruffle_render_wgpu::target::RenderTarget;
use ruffle_render_wgpu::target::RenderTargetFrame;
use wgpu_core::api::Vulkan;

use super::ffi::retro_vulkan_image;
use crate::backend::render::ui::UiPainter;
use crate::backend::ui::UiOutput;

type Error = Box<dyn std::error::Error>;

#[derive(Debug)]
pub struct RetroTextureTarget {
    /// The players before and after this one draw on it too.
    image: Rc<RetroImage>,
    /// In a cell, as [`RenderTarget::submit`] draws the UI but only gets `&self`.
    ui: RefCell<UiPainter>,
}

/// An image that the core draws on and the frontend shows.
#[derive(Debug)]
pub struct RetroImage {
    device: wgpu::Device,
    texture: wgpu::Texture,
    /// The frontend keeps a pointer to this until it gets another image.
    retro_image: retro_vulkan_image,
}

#[derive(Debug)]
pub struct RetroTextureTargetFrame(wgpu::TextureView);

impl RenderTargetFrame for RetroTextureTargetFrame {
    fn view(&self) -> &wgpu::TextureView {
        &self.0
    }

    fn into_view(self) -> wgpu::TextureView {
        self.0
    }
}

const TARGET_DEBUG_LABEL: &str = "Ruffle Intermediate Texture";

impl RetroImage {
    pub fn new(device: &wgpu::Device, size: (u32, u32), format: wgpu::TextureFormat) -> Result<Self, Error> {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroImage::new");

        let device_limits = device.limits();
        if size.0 > device_limits.max_texture_dimension_2d
            || size.1 > device_limits.max_texture_dimension_2d
            || size.0 < 1
            || size.1 < 1
        {
            return Err(format!(
                "Texture target cannot be smaller than 1 or larger than {}px on either dimension (requested {} x {})",
                device_limits.max_texture_dimension_2d, size.0, size.1
            )
            .into());
        }
        let size = wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(TARGET_DEBUG_LABEL),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            view_formats: &[format],
            // libretro_vulkan.h requires the last two.
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
        });

        let (create_info, image_view) = unsafe { Self::create_image_view(&get_vk_device(device), &texture) };
        let retro_image = retro_vulkan_image {
            image_view,
            image_layout: vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            create_info,
        };

        Ok(Self {
            device: device.clone(),
            texture,
            retro_image,
        })
    }

    unsafe fn get_vk_image(texture: &wgpu::Texture) -> Option<vk::Image> {
        texture.as_hal::<Vulkan>().map(|t| t.raw_handle())
    }

    unsafe fn create_image_view(
        device: &ash::Device,
        texture: &wgpu::Texture,
    ) -> (vk::ImageViewCreateInfo<'static>, vk::ImageView) {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroImage::create_image_view");
        let image = Self::get_vk_image(texture).unwrap();

        let create_info = vk::ImageViewCreateInfo::default()
            .image(image)
            .view_type(vk::ImageViewType::TYPE_2D)
            .format(vk::Format::R8G8B8A8_UNORM)
            .subresource_range(vk::ImageSubresourceRange {
                base_mip_level: 0,
                base_array_layer: 0,
                level_count: 1,
                layer_count: 1,
                aspect_mask: vk::ImageAspectFlags::COLOR,
            })
            .components(vk::ComponentMapping {
                r: vk::ComponentSwizzle::R,
                g: vk::ComponentSwizzle::G,
                b: vk::ComponentSwizzle::B,
                a: vk::ComponentSwizzle::A,
            });

        let image_view = device.create_image_view(&create_info, None).unwrap();

        (create_info, image_view)
    }
}

impl Drop for RetroImage {
    fn drop(&mut self) {
        // Do *not* destroy the VkImage associated with this VkImageView; we didn't create it, wgpu did
        unsafe { get_vk_device(&self.device).destroy_image_view(self.retro_image.image_view, None) };
    }
}

impl RetroTextureTarget {
    pub fn new(device: &wgpu::Device, image: Rc<RetroImage>) -> Self {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroTextureTarget::new");
        let ui = RefCell::new(UiPainter::new(device, image.texture.format()));

        Self { image, ui }
    }

    /// Sets the UI that goes over the frames from the next submission on.
    pub fn set_ui(&self, device: &wgpu::Device, queue: &wgpu::Queue, ui: UiOutput) {
        self.ui.borrow_mut().set(device, queue, ui);
    }

    pub fn get_texture(&self) -> &wgpu::Texture {
        &self.image.texture
    }

    pub fn get_retro_image(&self) -> &retro_vulkan_image {
        &self.image.retro_image
    }
}

impl RenderTarget for RetroTextureTarget {
    type Frame = RetroTextureTargetFrame;

    fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroTextureTarget::resize");
        if (width, height) == (self.width(), self.height()) {
            // Every new player sets its size, while the frontend may still show the last one's frame.
            return;
        }

        let image = RetroImage::new(device, (width, height), self.format());
        self.image = Rc::new(image.expect("Ruffle should've kept the size within the device's limits"));
    }

    fn format(&self) -> wgpu::TextureFormat {
        self.image.texture.format()
    }

    fn width(&self) -> u32 {
        self.image.texture.width()
    }

    fn height(&self) -> u32 {
        self.image.texture.height()
    }

    fn get_next_texture(&mut self) -> Option<Self::Frame> {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroTextureTarget::get_next_texture");
        let view = self.image.texture.create_view(&Default::default());
        Some(RetroTextureTargetFrame(view))
    }

    fn submit<I: IntoIterator<Item = wgpu::CommandBuffer>>(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        command_buffers: I,
        frame: Self::Frame,
    ) -> wgpu::SubmissionIndex {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroTextureTarget::submit");

        let mut ui = self.ui.borrow_mut();
        let mut encoder = device.create_command_encoder(&Default::default());
        let size = [self.width(), self.height()];
        let ui_commands = ui.paint(device, queue, &mut encoder, frame.view(), size);

        // Leaves the image in `retro_image.image_layout`, so that the frontend can sample it.
        encoder.transition_resources(
            iter::empty(),
            iter::once(wgpu::TextureTransition {
                texture: &self.image.texture,
                selector: None,
                state: wgpu::TextureUses::RESOURCE,
            }),
        );

        // One submission, so that the frontend's video thread can't draw between the steps.
        let commands = command_buffers.into_iter().chain(ui_commands).chain([encoder.finish()]);
        let index = queue.submit(commands);
        ui.free_textures();
        index
    }
}

pub(super) unsafe fn get_vk_device(device: &wgpu::Device) -> ash::Device {
    device.as_hal::<Vulkan>().unwrap().raw_device().clone()
}
