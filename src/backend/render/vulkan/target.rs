use ash::vk;
#[cfg(feature = "profiler")]
use profiling;
use wgpu_core::api::Vulkan;

use super::ffi::retro_vulkan_image;

type Error = Box<dyn std::error::Error>;

/// An image that the core draws on and the frontend shows.
#[derive(Debug)]
pub struct RetroImage {
    device: wgpu::Device,
    texture: wgpu::Texture,
    /// The frontend keeps a pointer to this until it gets another image.
    retro_image: retro_vulkan_image,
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

    pub fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }

    pub fn retro_image(&self) -> &retro_vulkan_image {
        &self.retro_image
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

pub(super) unsafe fn get_vk_device(device: &wgpu::Device) -> ash::Device {
    device.as_hal::<Vulkan>().unwrap().raw_device().clone()
}
