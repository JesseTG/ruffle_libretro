//! Renders with the OpenGL or OpenGL ES context that the frontend lends the core.
//!
//! wgpu takes itself for the only user of a context, but the frontend may draw with this one too.
//! So [`GlContext::enter`] and [`GlContext::leave`] go around everything that uses wgpu.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::num::NonZeroU32;
use std::ptr;
use std::rc::Rc;
use std::sync::Arc;

use libretro::Runtime;
use libretro::glow::{self, HasContext, NativeFramebuffer, NativeVertexArray};
use log::{debug, info};
use ruffle_render_wgpu::descriptors::Descriptors;
use thiserror::Error as ThisError;
use wgpu_core::api::Gles;
use wgpu_hal::Adapter;
use wgpu_hal::gles::{self, TextureInner};

use super::wgpu::{INSTANCE_FLAGS, required_limits};

#[derive(ThisError, Debug, PartialEq, Eq)]
pub enum OpenGlError {
    #[error("Couldn't load OpenGL: {0}")]
    FailedToLoad(String),

    #[error("Ruffle needs OpenGL 4.2 or OpenGL ES 3.0, but got {0}")]
    UnsupportedVersion(String),

    #[error("wgpu can't use this OpenGL context")]
    UnsupportedContext,
}

/// The size of the last picture in each of the frontend's framebuffers, whichever player drew it.
type Pictures = Rc<RefCell<HashMap<Option<NativeFramebuffer>, (u32, u32)>>>;

/// The frontend's OpenGL context, and what wgpu made in it.
pub struct GlContext {
    pub(super) descriptors: Arc<Descriptors>,
    pictures: Pictures,
    /// For the state that wgpu shares with the frontend unknowingly.
    ///
    /// In a box, as it holds the address of every OpenGL function.
    gl: Box<glow::Context>,
    /// wgpu's only vertex array.
    vertex_array: Option<NativeVertexArray>,
}

impl GlContext {
    /// Only works in `hw_context_reset`.
    pub fn new(runtime: &Runtime<'_>) -> Result<Self, Box<dyn Error>> {
        #[cfg(feature = "profiler")]
        profiling::scope!("GlContext::new");
        let gl = runtime.create_glow_context().map_err(OpenGlError::FailedToLoad)?;
        check_version(gl.version(), gl.supported_extensions())?;
        info!("Rendering with {} on {}", describe(gl.version()), unsafe {
            gl.get_parameter_string(glow::RENDERER)
        });

        let descriptors = create_descriptors(runtime, &gl).inspect_err(|_| reset_state(&gl))?;
        // Opening the device bound it.
        let vertex_array = unsafe { gl.get_parameter_vertex_array(glow::VERTEX_ARRAY_BINDING) };

        Ok(Self {
            descriptors: Arc::new(descriptors),
            pictures: Pictures::default(),
            gl: Box::new(gl),
            vertex_array,
        })
    }

    pub(super) fn is_embedded(&self) -> bool {
        self.gl.version().is_embedded
    }

    /// Restores what wgpu only sets as it opens a device.
    pub(super) fn enter(&self) {
        unsafe {
            self.gl.bind_vertex_array(self.vertex_array);
            self.gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            self.gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
        }
    }

    /// Returns what wgpu changes to OpenGL's defaults, as a frontend expects of a core.
    pub(super) fn leave(&self) {
        reset_state(&self.gl);
    }
}

impl Drop for GlContext {
    fn drop(&mut self) {
        debug!("GlContext::drop");
    }
}

/// The framebuffer that the frontend shows, which Ruffle draws right into.
#[derive(Debug)]
pub struct GlFramebuffer {
    device: wgpu::Device,
    /// The picture's size. The framebuffer may be larger.
    size: (u32, u32),
    /// Differs from frame to frame in some frontends. `None` is the default framebuffer, which OpenGL calls 0.
    ///
    /// In a cell, as Ruffle's backend doesn't lend its target out as `&mut`.
    name: Cell<Option<NativeFramebuffer>>,
    pictures: Pictures,
}

impl GlFramebuffer {
    pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

    pub fn new(context: &GlContext, size: (u32, u32)) -> Self {
        Self {
            device: context.descriptors.device.clone(),
            size,
            name: Cell::new(None),
            pictures: context.pictures.clone(),
        }
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn set_size(&mut self, size: (u32, u32)) {
        self.size = size;
    }

    pub fn set_name(&self, name: u32) {
        self.name.set(NonZeroU32::new(name).map(NativeFramebuffer));
    }

    /// Returns what blanks the last picture, if the next one doesn't cover it. Comes before the next one is drawn.
    ///
    /// A frontend that smooths the picture would blend what's next to it into its edges.
    pub fn clear_last_picture(&self) -> Option<wgpu::CommandBuffer> {
        let last_size = self.pictures.borrow_mut().insert(self.name.get(), self.size)?;
        if last_size.0 <= self.size.0 && last_size.1 <= self.size.1 {
            return None;
        }

        let view = self.corner(last_size).create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Clear the last picture"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        Some(encoder.finish())
    }

    /// Wraps the part of the framebuffer that the picture goes in, for wgpu.
    ///
    /// This calls no OpenGL, so there's no need to keep the texture.
    /// wgpu only takes it as a render pass's one color attachment, without a depth buffer.
    pub fn texture(&self) -> wgpu::Texture {
        self.corner(self.size)
    }

    fn corner(&self, (width, height): (u32, u32)) -> wgpu::Texture {
        let mut texture = gles::Texture::default_framebuffer(Self::FORMAT);
        if let Some(inner) = self.name.get() {
            texture.inner = TextureInner::ExternalNativeFramebuffer { inner };
        }

        let desc = wgpu::TextureDescriptor {
            label: Some("The frontend's framebuffer"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: Self::FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        };

        unsafe {
            self.device
                .create_texture_from_hal::<Gles>(texture, &desc, wgpu::TextureUses::UNINITIALIZED)
        }
    }
}

/// Mirrors `create_descriptors` in the Vulkan renderer.
fn create_descriptors(runtime: &Runtime<'_>, gl: &glow::Context) -> Result<Descriptors, Box<dyn Error>> {
    #[cfg(feature = "profiler")]
    profiling::scope!("opengl::create_descriptors");
    let loader = |name: &str| runtime.hw_proc_address(name).unwrap_or(ptr::null());
    let adapter = unsafe { gles::Adapter::new_external(loader, Default::default()) };
    discard_errors(gl); // wgpu asks for a limit that Apple's OpenGL doesn't have.
    let adapter = adapter.ok_or(OpenGlError::UnsupportedContext)?;

    let (limits, features) = required_limits(&adapter.capabilities.limits, adapter.features);
    let open_device = unsafe { adapter.adapter.open(features, &limits, &Default::default())? };

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::empty(), // It would look for other contexts than the frontend's.
        flags: INSTANCE_FLAGS,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = unsafe { instance.create_adapter_from_hal(adapter) };
    let (device, queue) = unsafe {
        adapter.create_device_from_hal(
            open_device,
            &wgpu::DeviceDescriptor {
                label: Some("Ruffle-Selected Device"),
                required_features: features,
                required_limits: limits,
                ..Default::default()
            },
        )?
    };

    Ok(Descriptors::new(instance, adapter, device, queue))
}

/// Refuses a context that Ruffle can't draw with.
fn check_version(version: &glow::Version, extensions: &HashSet<String>) -> Result<(), OpenGlError> {
    let number = (version.major, version.minor);
    let is_supported = if version.is_embedded {
        number >= (3, 0)
    } else {
        // Between these versions, compute shaders make wgpu draw all black: https://github.com/gfx-rs/wgpu/issues/11427
        number >= (4, 2) || (number >= (3, 3) && !extensions.contains("GL_ARB_compute_shader"))
    };

    if is_supported {
        Ok(())
    } else {
        Err(OpenGlError::UnsupportedVersion(describe(version)))
    }
}

fn describe(version: &glow::Version) -> String {
    let api = if version.is_embedded { "OpenGL ES" } else { "OpenGL" };
    format!("{api} {}.{}", version.major, version.minor)
}

/// Or the frontend would find them.
fn discard_errors(gl: &glow::Context) {
    /// A lost context may never run out of them.
    const MAX_ERRORS: usize = 16;

    let errors = (0..MAX_ERRORS).map(|_| unsafe { gl.get_error() });
    for error in errors.take_while(|&error| error != glow::NO_ERROR) {
        debug!("Discarded OpenGL error {error:#06x}");
    }
}

fn reset_state(gl: &glow::Context) {
    /// As many as wgpu uses.
    const TEXTURE_UNITS: u32 = 16;

    unsafe {
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        gl.bind_vertex_array(None);
        gl.use_program(None);

        for buffer in [glow::ARRAY_BUFFER, glow::PIXEL_PACK_BUFFER, glow::PIXEL_UNPACK_BUFFER] {
            gl.bind_buffer(buffer, None);
        }

        for unit in 0..TEXTURE_UNITS {
            gl.bind_sampler(unit, None); // Or it would override how the frontend's textures are filtered.
        }
        gl.active_texture(glow::TEXTURE0);

        for (parameter, value) in [
            (glow::UNPACK_ALIGNMENT, 4),
            (glow::UNPACK_ROW_LENGTH, 0),
            (glow::UNPACK_IMAGE_HEIGHT, 0),
            (glow::PACK_ALIGNMENT, 4),
            (glow::PACK_ROW_LENGTH, 0),
        ] {
            gl.pixel_store_i32(parameter, value);
        }

        for capability in [
            glow::BLEND,
            glow::CULL_FACE,
            glow::DEPTH_TEST,
            glow::POLYGON_OFFSET_FILL,
            glow::SAMPLE_ALPHA_TO_COVERAGE,
            glow::SCISSOR_TEST,
            glow::STENCIL_TEST,
        ] {
            gl.disable(capability);
        }

        gl.blend_equation(glow::FUNC_ADD);
        gl.blend_func(glow::ONE, glow::ZERO);
        gl.color_mask(true, true, true, true);
        gl.cull_face(glow::BACK);
        gl.depth_func(glow::LESS);
        gl.depth_mask(true);
        gl.front_face(glow::CCW);
        gl.stencil_func(glow::ALWAYS, 0, !0);
        gl.stencil_mask(!0);
        gl.stencil_op(glow::KEEP, glow::KEEP, glow::KEEP);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(is_embedded: bool, major: u32, minor: u32, extensions: &[&str]) -> Result<(), OpenGlError> {
        let version = glow::Version {
            major,
            minor,
            is_embedded,
            revision: None,
            vendor_info: String::new(),
        };
        check_version(&version, &extensions.iter().map(ToString::to_string).collect())
    }

    #[test]
    fn takes_opengl_that_wgpu_draws_with() {
        const COMPUTE: &[&str] = &["GL_ARB_compute_shader"];

        assert_eq!(check(false, 4, 6, COMPUTE), Ok(()));
        assert_eq!(check(false, 4, 2, COMPUTE), Ok(()));
        assert_eq!(check(false, 4, 1, &[]), Ok(())); // Such as Apple's.
        assert_eq!(check(false, 3, 3, &[]), Ok(()));

        let too_old = |version: &str| Err(OpenGlError::UnsupportedVersion(version.to_string()));
        assert_eq!(check(false, 4, 1, COMPUTE), too_old("OpenGL 4.1"));
        assert_eq!(check(false, 2, 1, &[]), too_old("OpenGL 2.1"));
    }

    #[test]
    fn tells_opengl_es_from_opengl() {
        assert_eq!(check(true, 3, 0, &[]), Ok(()));
        assert_eq!(check(true, 3, 2, &[]), Ok(()));
        assert_eq!(
            check(true, 2, 0, &[]),
            Err(OpenGlError::UnsupportedVersion("OpenGL ES 2.0".to_string()))
        );
        assert!(check(false, 3, 0, &[]).is_err());
    }
}
