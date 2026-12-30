use std::borrow::Cow;
use std::error::Error;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::Arc;

use libretro::GameGeometry;
use log::{debug, warn};
use ruffle_core::Color;
use ruffle_render::backend::{
    BitmapCacheEntry, Context3D, Context3DProfile, PixelBenderOutput, PixelBenderTarget, RenderBackend, ShapeHandle,
    ViewportDimensions,
};
use ruffle_render::bitmap::{Bitmap, BitmapHandle, BitmapSource, PixelRegion, RgbaBufRead, SyncHandle};
use ruffle_render::commands::CommandList;
use ruffle_render::error::Error as RuffleError;
use ruffle_render::filters::Filter;
use ruffle_render::pixel_bender::{PixelBenderShader, PixelBenderShaderHandle};
use ruffle_render::pixel_bender_support::PixelBenderShaderArgument;
use ruffle_render::quality::StageQuality;
use ruffle_render::shape_utils::DistilledShape;
use ruffle_render_wgpu::backend::WgpuRenderBackend;
use ruffle_render_wgpu::descriptors::Descriptors;

use crate::backend::render::vulkan::render_interface::VulkanRenderInterface;
use crate::backend::ui::UiOutput;

use self::ffi::retro_hw_render_interface_vulkan;
use self::target::{RetroImage, RetroTextureTarget};
use self::util::create_descriptors;

pub mod ffi;
mod global;
pub mod negotiation;
mod queue;
pub mod render_interface;
mod target;
mod util;

/// The frontend's hardware context, and the image that it shows.
///
/// Each player gets its own renderer, but they all share this.
pub struct VulkanContext {
    interface: VulkanRenderInterface,
    descriptors: Arc<Descriptors>,
    image: Rc<RetroImage>,
}

pub struct VulkanWgpuRenderBackend {
    backend: WgpuRenderBackend<RetroTextureTarget>,
    context: Rc<VulkanContext>,
}

impl VulkanContext {
    #[expect(static_mut_refs, reason = "the frontend calls the core from one thread at a time")]
    pub fn new(geometry: &GameGeometry, hw_render: &retro_hw_render_interface_vulkan) -> Result<Self, Box<dyn Error>> {
        #[cfg(feature = "profiler")]
        profiling::scope!("VulkanContext::new");
        let interface = VulkanRenderInterface::new(hw_render)?;

        unsafe {
            let instance = global::INSTANCE.as_ref().unwrap();
            let descriptors = create_descriptors(instance, &interface)?;
            let (width, height) = (geometry.base_width, geometry.base_height);
            let image = RetroImage::new(&descriptors.device, (width, height), wgpu::TextureFormat::Rgba8Unorm)?;

            Ok(Self {
                interface,
                descriptors: Arc::new(descriptors),
                image: Rc::new(image),
            })
        }
    }
}

impl VulkanWgpuRenderBackend {
    pub fn new(context: Rc<VulkanContext>) -> Result<Self, Box<dyn Error>> {
        #[cfg(feature = "profiler")]
        profiling::scope!("VulkanWgpuRenderBackend::new");
        let target = RetroTextureTarget::new(&context.descriptors.device, context.image.clone());
        let backend = WgpuRenderBackend::new(context.descriptors.clone(), target)?;

        Ok(Self { backend, context })
    }

    /// Sets the UI that goes over the movie from the next frame on.
    pub fn set_ui(&mut self, ui: UiOutput) {
        #[cfg(feature = "profiler")]
        profiling::scope!("VulkanWgpuRenderBackend::set_ui");
        let (device, queue) = (&self.context.descriptors.device, &self.context.descriptors.queue);
        self.backend.target().set_ui(device, queue, ui);
    }
}

impl RenderBackend for VulkanWgpuRenderBackend {
    fn viewport_dimensions(&self) -> ViewportDimensions {
        self.backend.viewport_dimensions()
    }

    fn set_viewport_dimensions(&mut self, dimensions: ViewportDimensions) {
        #[cfg(feature = "profiler")]
        profiling::scope!("VulkanWgpuRenderBackend::set_viewport_dimensions");
        self.backend.set_viewport_dimensions(dimensions)
    }

    fn register_shape(&mut self, shape: DistilledShape, bitmap_source: &dyn BitmapSource) -> ShapeHandle {
        #[cfg(feature = "profiler")]
        profiling::scope!("VulkanWgpuRenderBackend::register_shape");
        self.backend.register_shape(shape, bitmap_source)
    }

    fn register_shape_with_scale(
        &mut self,
        shape: DistilledShape,
        bitmap_source: &dyn BitmapSource,
        scale: f32,
    ) -> ShapeHandle {
        #[cfg(feature = "profiler")]
        profiling::scope!("VulkanWgpuRenderBackend::register_shape_with_scale");
        self.backend.register_shape_with_scale(shape, bitmap_source, scale)
    }

    fn render_offscreen(
        &mut self,
        handle: BitmapHandle,
        commands: CommandList,
        quality: StageQuality,
        bounds: PixelRegion,
    ) -> Option<Box<dyn SyncHandle>> {
        #[cfg(feature = "profiler")]
        profiling::scope!("VulkanWgpuRenderBackend::render_offscreen");
        self.backend.render_offscreen(handle, commands, quality, bounds)
    }

    fn apply_filter(
        &mut self,
        source: BitmapHandle,
        source_point: (u32, u32),
        source_size: (u32, u32),
        destination: BitmapHandle,
        dest_point: (i32, i32),
        filter: Filter,
    ) -> Option<Box<dyn SyncHandle>> {
        #[cfg(feature = "profiler")]
        profiling::scope!("VulkanWgpuRenderBackend::apply_filter");
        self.backend
            .apply_filter(source, source_point, source_size, destination, dest_point, filter)
    }

    fn is_filter_supported(&self, _filter: &Filter) -> bool {
        false
    }

    fn is_offscreen_supported(&self) -> bool {
        self.backend.is_offscreen_supported()
    }

    fn submit_frame(&mut self, clear: Color, commands: CommandList, cache_entries: Vec<BitmapCacheEntry>) {
        #[cfg(feature = "profiler")]
        profiling::scope!("VulkanWgpuRenderBackend::submit_frame");
        self.backend.submit_frame(clear, commands, cache_entries);
        let target = self.backend.target();
        let interface = &self.context.interface;
        interface.set_image(target.get_retro_image(), &[], interface.queue_index());
    }

    fn create_empty_texture(&mut self, width: NonZeroU32, height: NonZeroU32) -> Result<BitmapHandle, RuffleError> {
        #[cfg(feature = "profiler")]
        profiling::scope!("VulkanWgpuRenderBackend::create_empty_texture");
        self.backend.create_empty_texture(width, height)
    }

    fn register_bitmap(&mut self, bitmap: Bitmap) -> Result<BitmapHandle, RuffleError> {
        #[cfg(feature = "profiler")]
        profiling::scope!("VulkanWgpuRenderBackend::register_bitmap");
        self.backend.register_bitmap(bitmap)
    }

    fn update_texture(
        &mut self,
        handle: &BitmapHandle,
        bitmap: Bitmap,
        region: PixelRegion,
    ) -> Result<(), RuffleError> {
        #[cfg(feature = "profiler")]
        profiling::scope!("VulkanWgpuRenderBackend::update_texture");
        self.backend.update_texture(handle, bitmap, region)
    }

    fn create_context3d(&mut self, profile: Context3DProfile) -> Result<Box<dyn Context3D>, RuffleError> {
        #[cfg(feature = "profiler")]
        profiling::scope!("VulkanWgpuRenderBackend::create_context3d");
        self.backend.create_context3d(profile)
    }

    fn debug_info(&self) -> Cow<'static, str> {
        #[cfg(feature = "profiler")]
        profiling::scope!("VulkanWgpuRenderBackend::debug_info");
        self.backend.debug_info()
    }

    fn set_quality(&mut self, quality: StageQuality) {
        #[cfg(feature = "profiler")]
        profiling::scope!("VulkanWgpuRenderBackend::set_quality");
        self.backend.set_quality(quality)
    }

    fn name(&self) -> &'static str {
        "Vulkan (wgpu)"
    }

    fn compile_pixelbender_shader(
        &mut self,
        shader: PixelBenderShader,
    ) -> Result<PixelBenderShaderHandle, RuffleError> {
        #[cfg(feature = "profiler")]
        profiling::scope!("VulkanWgpuRenderBackend::compile_pixelbender_shader");
        self.backend.compile_pixelbender_shader(shader)
    }

    fn run_pixelbender_shader(
        &mut self,
        handle: PixelBenderShaderHandle,
        arguments: &[PixelBenderShaderArgument],
        target: &PixelBenderTarget,
    ) -> Result<PixelBenderOutput, RuffleError> {
        #[cfg(feature = "profiler")]
        profiling::scope!("VulkanWgpuRenderBackend::run_pixelbender_shader");
        self.backend.run_pixelbender_shader(handle, arguments, target)
    }

    fn resolve_sync_handle(&mut self, handle: Box<dyn SyncHandle>, with_rgba: RgbaBufRead) -> Result<(), RuffleError> {
        #[cfg(feature = "profiler")]
        profiling::scope!("VulkanWgpuRenderBackend::resolve_sync_handle");
        self.backend.resolve_sync_handle(handle, with_rgba)
    }
}

impl Drop for VulkanContext {
    #[expect(static_mut_refs, reason = "the frontend calls the core from one thread at a time")]
    fn drop(&mut self) {
        debug!("VulkanContext::drop");
        #[cfg(feature = "profiler")]
        profiling::scope!("VulkanContext::drop");
        unsafe {
            if global::DEVICE.is_none() {
                return;
            }

            {
                let device = global::DEVICE.as_ref().unwrap();
                {
                    #[cfg(feature = "profiler")]
                    profiling::scope!("vkDeviceWaitIdle");
                    self.interface.lock_queue();
                    let result = device.device_wait_idle();
                    self.interface.unlock_queue();
                    if let Err(e) = result {
                        warn!("vkDeviceWaitIdle({:?}) failed with {e}", device.handle());
                    }
                }

                // The image goes after this function, once nothing draws it anymore.
                self.interface.wait_sync_index();
            } // Scoped to prevent misuse after being dropped

            // Also, don't destroy the underlying VkInstance or VkDevice.
            // We created them, but RetroArch took ownership of them,
            // so it's responsible for cleanup.

            global::DEVICE = None;
            global::INSTANCE = None;
            global::ENTRY = None;

            #[cfg(debug_assertions)]
            {
                global::DEBUG_UTILS = None;
            }
        }
    }
}
