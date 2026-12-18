use libretro::{
    Environment, HwContextType, HwRenderConfig, HwRenderContextNegotiationInterfaceType, HwRenderInterfaceType,
};
use thiserror::Error as ThisError;

pub mod opengl;
pub mod vulkan;
mod wgpu;

#[derive(ThisError, Debug)]
pub enum HardwareRenderError {
    #[error("Couldn't use the provided environment callback")]
    InvalidEnvironmentCallback,

    #[error("Frontend prefers unrecognized hardware context type {0}")]
    UnknownContextType(u32),

    #[error("Frontend didn't say which hardware context type it prefers")]
    NoPreferredContextType,

    #[error("Couldn't set the renderer to type {0:?} (does the frontend support it?)")]
    FailedToSetRenderer(HwContextType),

    #[error("Couldn't set the context negotiation to type {0:?} (does the frontend support it?)")]
    FailedToSetNegotiationInterface(HwRenderContextNegotiationInterfaceType),

    #[error("Video driver switching is disabled or unavailable, you get no choice")]
    DriverSwitchingNotAvailable,

    #[error("Rendering with {0:?} is not currently supported")]
    UnsupportedHardwareContext(HwContextType),

    #[error("Expected a render interface of type {0:?}, got one of type {1:?}")]
    WrongRenderInterfaceType(HwRenderInterfaceType, HwRenderInterfaceType),

    #[error("Failed to get a render interface of type {0:?}")]
    FailedToGetRenderInterface(HwRenderInterfaceType),

    #[error("Expected a render interface of type {0:?}, got a null pointer")]
    NullRenderInterface(HwRenderInterfaceType),

    #[error("Expected version {1} or later of the {0:?} render interface, got version {2}")]
    RenderInterfaceTooOld(HwRenderInterfaceType, u32, u32),

    #[error("Render interface function {0} was null")]
    NullInterfaceFunction(&'static str),
}

pub fn enable_hw_render(env: &mut Environment<'_>, preferred_renderer: HwContextType) -> anyhow::Result<()> {
    let context_type = match preferred_renderer {
        HwContextType::None => Err(HardwareRenderError::NoPreferredContextType)?,
        HwContextType::OpenGl => HwContextType::OpenGlEs2,
        HwContextType::OpenGlEsVersion | HwContextType::OpenGlCore => HwContextType::OpenGlEs3,
        // wgpu supports OpenGL ES, but *not* plain OpenGL.
        _ => preferred_renderer,
    };

    let config = HwRenderConfig {
        context_type,
        bottom_left_origin: true,
        version_major: match preferred_renderer {
            HwContextType::OpenGlEs3 => 3,
            HwContextType::OpenGlEs2 | HwContextType::OpenGl => 2,
            HwContextType::D3d11 => 11, // Direct3D 12 is buggy in RetroArch
            HwContextType::Vulkan => ash::vk::API_VERSION_1_3,
            _ => 0, // Other video contexts don't need a major version number
        },
        version_minor: match preferred_renderer {
            HwContextType::OpenGlEs3 => 1,
            _ => 0, // Other video contexts don't need a minor version number
        },
        cache_context: true,
        debug_context: true,

        depth: false,   // obsolete
        stencil: false, // obsolete
    };

    if !env.set_hw_render(config) {
        Err(HardwareRenderError::FailedToSetRenderer(context_type))?;
    }

    Ok(())
}

pub fn enable_hw_render_negotiation_interface(
    env: &mut Environment<'_>,
    preferred_renderer: HwContextType,
) -> anyhow::Result<()> {
    if preferred_renderer == HwContextType::Vulkan {
        vulkan::negotiation::enable(env)?;
    }

    // Enable the Vulkan context negotiation interface if using Vulkan,
    // otherwise do nothing.

    Ok(())
}
