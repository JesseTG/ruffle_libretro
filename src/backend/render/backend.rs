//! The renderer that the core gives each player.

use std::borrow::Cow;
use std::error::Error;
use std::num::NonZeroU32;
use std::rc::Rc;

use libretro::Runtime;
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

use crate::backend::ui::UiOutput;

use super::RenderContext;
use super::target::{RetroTarget, Surface};

/// Ruffle's wgpu renderer, drawing what the frontend shows.
pub struct RetroRenderBackend {
    backend: WgpuRenderBackend<RetroTarget>,
    context: Rc<RenderContext>,
}

impl RetroRenderBackend {
    /// `size` is the picture's, in pixels.
    pub fn new(context: Rc<RenderContext>, size: (u32, u32)) -> Result<Self, Box<dyn Error>> {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroRenderBackend::new");
        let target = RetroTarget::new(&context, size)?;
        let backend = WgpuRenderBackend::new(context.descriptors().clone(), target)?;

        Ok(Self { backend, context })
    }

    /// Gets ready for a frame with this UI over the movie.
    pub fn begin_frame(&mut self, ui: UiOutput, runtime: &Runtime<'_>) {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroRenderBackend::begin_frame");
        let descriptors = self.context.descriptors();
        let target = self.backend.target();
        target.set_ui(&descriptors.device, &descriptors.queue, ui);

        if let Surface::OpenGl(framebuffer) = target.surface() {
            framebuffer.set_name(runtime.current_framebuffer().unwrap_or(0));
        }
    }
}

impl RenderBackend for RetroRenderBackend {
    fn viewport_dimensions(&self) -> ViewportDimensions {
        self.backend.viewport_dimensions()
    }

    fn set_viewport_dimensions(&mut self, dimensions: ViewportDimensions) {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroRenderBackend::set_viewport_dimensions");
        self.backend.set_viewport_dimensions(dimensions)
    }

    fn register_shape(&mut self, shape: DistilledShape, bitmap_source: &dyn BitmapSource) -> ShapeHandle {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroRenderBackend::register_shape");
        self.backend.register_shape(shape, bitmap_source)
    }

    fn register_shape_with_scale(
        &mut self,
        shape: DistilledShape,
        bitmap_source: &dyn BitmapSource,
        scale: f32,
    ) -> ShapeHandle {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroRenderBackend::register_shape_with_scale");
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
        profiling::scope!("RetroRenderBackend::render_offscreen");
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
        profiling::scope!("RetroRenderBackend::apply_filter");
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
        profiling::scope!("RetroRenderBackend::submit_frame");
        self.backend.submit_frame(clear, commands, cache_entries);

        // OpenGL has drawn right into the frontend's framebuffer.
        if let (RenderContext::Vulkan(context), Surface::Vulkan(image)) =
            (&*self.context, self.backend.target().surface())
        {
            context.show(image);
        }
    }

    fn create_empty_texture(&mut self, width: NonZeroU32, height: NonZeroU32) -> Result<BitmapHandle, RuffleError> {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroRenderBackend::create_empty_texture");
        self.backend.create_empty_texture(width, height)
    }

    fn register_bitmap(&mut self, bitmap: Bitmap) -> Result<BitmapHandle, RuffleError> {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroRenderBackend::register_bitmap");
        self.backend.register_bitmap(bitmap)
    }

    fn update_texture(
        &mut self,
        handle: &BitmapHandle,
        bitmap: Bitmap,
        region: PixelRegion,
    ) -> Result<(), RuffleError> {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroRenderBackend::update_texture");
        self.backend.update_texture(handle, bitmap, region)
    }

    fn create_context3d(&mut self, profile: Context3DProfile) -> Result<Box<dyn Context3D>, RuffleError> {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroRenderBackend::create_context3d");
        self.backend.create_context3d(profile)
    }

    fn debug_info(&self) -> Cow<'static, str> {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroRenderBackend::debug_info");
        self.backend.debug_info()
    }

    fn set_quality(&mut self, quality: StageQuality) {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroRenderBackend::set_quality");
        self.backend.set_quality(quality)
    }

    fn name(&self) -> &'static str {
        match &*self.context {
            RenderContext::Vulkan(_) => "Vulkan (wgpu)",
            RenderContext::OpenGl(context) if context.is_embedded() => "OpenGL ES (wgpu)",
            RenderContext::OpenGl(_) => "OpenGL (wgpu)",
        }
    }

    fn compile_pixelbender_shader(
        &mut self,
        shader: PixelBenderShader,
    ) -> Result<PixelBenderShaderHandle, RuffleError> {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroRenderBackend::compile_pixelbender_shader");
        self.backend.compile_pixelbender_shader(shader)
    }

    fn run_pixelbender_shader(
        &mut self,
        handle: PixelBenderShaderHandle,
        arguments: &[PixelBenderShaderArgument],
        target: &PixelBenderTarget,
    ) -> Result<PixelBenderOutput, RuffleError> {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroRenderBackend::run_pixelbender_shader");
        self.backend.run_pixelbender_shader(handle, arguments, target)
    }

    fn resolve_sync_handle(&mut self, handle: Box<dyn SyncHandle>, with_rgba: RgbaBufRead) -> Result<(), RuffleError> {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroRenderBackend::resolve_sync_handle");
        self.backend.resolve_sync_handle(handle, with_rgba)
    }
}
