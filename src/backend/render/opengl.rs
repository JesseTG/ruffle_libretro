use std::borrow::Cow;
use std::error::Error;
use std::path::Path;
use std::ptr;
use std::sync::Arc;

use libretro::{GameGeometry, Runtime};
use log::trace;
use ruffle_core::Color;
use ruffle_core::swf::Glyph;
use ruffle_render::backend::{Context3D, Context3DCommand, RenderBackend, ShapeHandle, ViewportDimensions};
use ruffle_render::bitmap::{Bitmap, BitmapHandle, BitmapSource, SyncHandle};
use ruffle_render::commands::CommandList;
use ruffle_render::error::Error as RuffleError;
use ruffle_render::quality::StageQuality;
use ruffle_render::shape_utils::DistilledShape;
use ruffle_render_wgpu::backend::WgpuRenderBackend;
use ruffle_render_wgpu::descriptors::Descriptors;
use ruffle_render_wgpu::target::TextureTarget;
use wgpu_types::InstanceDescriptor;

use crate::backend::render::wgpu::required_limits;

pub struct OpenGlWgpuRenderBackend {
    backend: WgpuRenderBackend<TextureTarget>,
}

impl OpenGlWgpuRenderBackend {
    pub async fn new(
        runtime: &Runtime<'_>,
        geometry: &GameGeometry,
    ) -> Result<OpenGlWgpuRenderBackend, Box<dyn Error>> {
        let descriptors = unsafe {
            Self::build_descriptors_for_gl(
                |sym| {
                    // Get the function address from libretro,
                    // or if all else fails, return a null pointer (gl will handle it)
                    let address = runtime.hw_proc_address(sym).unwrap_or(ptr::null());
                    trace!("get_proc_address({sym:?}) = {address:?}");
                    address
                },
                None,
            )
        }.await?;
        let target = TextureTarget::new(&descriptors.device, (geometry.base_width, geometry.max_height))?;

        Ok(Self {
            backend: WgpuRenderBackend::new(Arc::new(descriptors), target)?,
            // TODO: Get the sample count from the core config
        })
    }

      async unsafe fn build_descriptors_for_gl(
        fun: impl FnMut(&str) -> *const core::ffi::c_void,
        trace_path: Option<&Path>,
    ) -> Result<Descriptors, Box<dyn Error>> {
        use wgpu_hal::api::Gles;
        use wgpu_hal::Api;

        let instance = wgpu::Instance::new(InstanceDescriptor {
            backends: wgpu::Backends::GL,
            dx12_shader_compiler: Default::default(),
        });
        let adapter_hal =
            <Gles as Api>::Adapter::new_external(fun).expect("expose_adapter should be infallible");
        let adapter = instance.create_adapter_from_hal(adapter_hal);
        let (limits, features) = required_limits(&adapter);
        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: None,
                    features,
                    limits,
                },
                trace_path,
            )
            .await?;

        Ok(Descriptors::new(adapter, device, queue))
    }
}

impl RenderBackend for OpenGlWgpuRenderBackend {
    fn viewport_dimensions(&self) -> ViewportDimensions {
        self.backend.viewport_dimensions()
    }

    fn set_viewport_dimensions(&mut self, dimensions: ViewportDimensions) {
        self.backend.set_viewport_dimensions(dimensions)
    }

    fn register_shape(&mut self, shape: DistilledShape, bitmap_source: &dyn BitmapSource) -> ShapeHandle {
        self.backend.register_shape(shape, bitmap_source)
    }

    fn submit_frame(&mut self, clear: Color, commands: CommandList) {
        self.backend.submit_frame(clear, commands)
    }

    fn register_bitmap(&mut self, bitmap: Bitmap) -> Result<BitmapHandle, RuffleError> {
        self.backend.register_bitmap(bitmap)
    }

    fn create_context3d(&mut self) -> Result<Box<dyn Context3D>, RuffleError> {
        self.backend.create_context3d()
    }

    fn set_quality(&mut self, quality: StageQuality) {
        self.backend.set_quality(quality)
    }

    fn name(&self) -> &'static str {
        self.backend.name()
    }

    fn render_offscreen(
        &mut self,
        handle: BitmapHandle,
        commands: CommandList,
        quality: StageQuality,
        bounds: ruffle_render::bitmap::PixelRegion,
    ) -> Option<Box<dyn SyncHandle>> {
        self.backend.render_offscreen(handle, commands, quality, bounds)
    }

    fn update_texture(
        &mut self,
        handle: &BitmapHandle,
        bitmap: Bitmap,
        region: ruffle_render::bitmap::PixelRegion,
    ) -> Result<(), RuffleError> {
        self.backend.update_texture(handle, bitmap, region)
    }

    fn context3d_present(&mut self, context: &mut dyn Context3D) -> Result<(), RuffleError> {
        self.backend.context3d_present(context)
    }

    fn debug_info(&self) -> Cow<'static, str> {
        self.backend.debug_info()
    }

    fn apply_filter(
        &mut self,
        source: BitmapHandle,
        source_point: (u32, u32),
        source_size: (u32, u32),
        destination: BitmapHandle,
        dest_point: (u32, u32),
        filter: ruffle_render::filters::Filter,
    ) -> Option<Box<dyn SyncHandle>> {
        self.backend.apply_filter(source, source_point, source_size, destination, dest_point, filter)
    }

    fn is_filter_supported(&self, filter: &ruffle_render::filters::Filter) -> bool {
        self.backend.is_filter_supported(filter)
    }
}
