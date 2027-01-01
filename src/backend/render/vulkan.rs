use std::error::Error;
use std::rc::Rc;
use std::sync::Arc;

use libretro::GameGeometry;
use log::{debug, warn};
use ruffle_render_wgpu::descriptors::Descriptors;
use wgpu_core::api::Vulkan;

use crate::backend::render::vulkan::render_interface::VulkanRenderInterface;

use self::ffi::retro_hw_render_interface_vulkan;
use self::target::{RetroImage, get_vk_device};
use self::util::{create_descriptors, load_instance};

pub mod ffi;
pub mod negotiation;
mod queue;
pub mod render_interface;
pub(super) mod target;
mod util;

/// The frontend's Vulkan device, and the image that it shows.
pub struct VulkanContext {
    interface: VulkanRenderInterface,
    pub(super) descriptors: Arc<Descriptors>,
    pub(super) image: Rc<RetroImage>,
}

impl VulkanContext {
    pub fn new(geometry: &GameGeometry, hw_render: &retro_hw_render_interface_vulkan) -> Result<Self, Box<dyn Error>> {
        #[cfg(feature = "profiler")]
        profiling::scope!("VulkanContext::new");
        let interface = VulkanRenderInterface::new(hw_render)?;

        unsafe {
            let instance = load_instance(interface.get_instance_proc_addr(), interface.instance())?;
            let instance = wgpu::Instance::from_hal::<Vulkan>(instance);
            let descriptors = create_descriptors(&instance, &interface)?;
            let (width, height) = (geometry.base_width, geometry.base_height);
            let image = RetroImage::new(&descriptors.device, (width, height), wgpu::TextureFormat::Rgba8Unorm)?;

            Ok(Self {
                interface,
                descriptors: Arc::new(descriptors),
                image: Rc::new(image),
            })
        }
    }

    /// Has the frontend show this image from now on.
    pub(super) fn show(&self, image: &RetroImage) {
        self.interface
            .set_image(image.retro_image(), &[], self.interface.queue_index());
    }
}

impl Drop for VulkanContext {
    fn drop(&mut self) {
        debug!("VulkanContext::drop");
        #[cfg(feature = "profiler")]
        profiling::scope!("VulkanContext::drop");

        let device = unsafe { get_vk_device(&self.descriptors.device) };
        {
            #[cfg(feature = "profiler")]
            profiling::scope!("vkDeviceWaitIdle");
            self.interface.lock_queue();
            let result = unsafe { device.device_wait_idle() };
            self.interface.unlock_queue();
            if let Err(e) = result {
                warn!("vkDeviceWaitIdle({:?}) failed with {e}", device.handle());
            }
        }

        // The image goes after this function, once nothing draws it anymore.
        self.interface.wait_sync_index();

        // Don't destroy the underlying VkInstance or VkDevice.
        // We created them, but RetroArch took ownership of them,
        // so it's responsible for cleanup.
    }
}
