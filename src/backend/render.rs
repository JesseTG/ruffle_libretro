use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;

use libretro::{
    Environment, ExtendedMessage, HwContextType, HwRenderConfig, HwRenderContextNegotiationInterfaceType,
    HwRenderInterfaceType, LogLevel,
};
use log::{debug, warn};
use ruffle_render_wgpu::descriptors::Descriptors;
use thiserror::Error as ThisError;

use crate::options::Renderer;

use self::opengl::GlContext;
use self::vulkan::VulkanContext;

pub mod backend;
pub mod opengl;
mod target;
mod ui;
pub mod vulkan;
mod wgpu;

/// What the frontend lends the core to draw with.
///
/// Each player gets its own renderer, but they all share this.
pub enum RenderContext {
    Vulkan(VulkanContext),
    OpenGl(GlContext),
}

impl RenderContext {
    fn descriptors(&self) -> &Arc<Descriptors> {
        match self {
            Self::Vulkan(context) => &context.descriptors,
            Self::OpenGl(context) => &context.descriptors,
        }
    }

    /// How many pixels wide or high the GPU can draw.
    pub fn max_side(&self) -> u32 {
        self.descriptors().limits.max_texture_dimension_2d
    }

    /// Lets the core use its renderer until the guard goes. The frontend mustn't draw before then.
    pub fn enter(self: &Rc<Self>) -> RenderGuard {
        if let Self::OpenGl(context) = &**self {
            context.enter();
        }
        RenderGuard(self.clone())
    }
}

/// See [`RenderContext::enter`].
#[must_use]
pub struct RenderGuard(Rc<RenderContext>);

impl Drop for RenderGuard {
    fn drop(&mut self) {
        if let RenderContext::OpenGl(context) = &*self.0 {
            context.leave();
        }
    }
}

#[derive(ThisError, Debug)]
pub enum HardwareRenderError {
    #[error("Couldn't use the provided environment callback")]
    InvalidEnvironmentCallback,

    #[error("Frontend prefers unrecognized hardware context type {0}")]
    UnknownContextType(u32),

    #[error("The frontend has none of the hardware contexts that the core can use: {0:?}")]
    NoUsableContext(Vec<HwContextType>),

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

/// Asks the frontend for a hardware context that `renderer` or its substitute can draw with.
///
/// The frontend creates it later. `hw_context_reset` tells the core when it's there.
pub fn request_renderer(env: &mut Environment<'_>, renderer: Renderer) -> anyhow::Result<()> {
    let preferred = env.preferred_hw_render().map(|preferred| preferred.context_type);
    let mut rounds = candidates(renderer, preferred);
    let tried = rounds.iter().flatten().map(|config| config.context_type).collect();

    while let Some(round) = rounds.pop_front() {
        let Some(accepted) = env.set_hw_render_from_candidates(&round) else {
            continue;
        };

        let is_vulkan = accepted.context_type == HwContextType::Vulkan;
        if is_vulkan && let Err(error) = vulkan::negotiation::enable(env) {
            warn!("The frontend has Vulkan, but doesn't let the core set it up: {error}");
            let untried: Vec<_> = round
                .into_iter()
                .skip_while(|config| *config != accepted)
                .skip(1)
                .collect();
            if !untried.is_empty() {
                rounds.push_front(untried);
            }
            continue;
        }

        if !is_vulkan && !env.set_hw_shared_context() {
            debug!("RETRO_ENVIRONMENT_SET_HW_SHARED_CONTEXT failed, so the core draws in the frontend's own context");
        }

        match renderer {
            Renderer::Vulkan if !is_vulkan => warn_of_substitute(env, "Vulkan", "OpenGL"),
            Renderer::OpenGl if is_vulkan => warn_of_substitute(env, "OpenGL", "Vulkan"),
            _ => {}
        }
        return Ok(());
    }

    Err(HardwareRenderError::NoUsableContext(tried))?
}

/// The contexts to ask for.
///
/// Within a round, `set_hw_render_from_candidates` asks for the frontend's favorite first.
/// So what the user picked gets a round of its own, before its substitute.
fn candidates(renderer: Renderer, preferred: Option<HwContextType>) -> VecDeque<Vec<HwRenderConfig>> {
    let vulkan = vec![vulkan_candidate()];
    let opengl = opengl_candidates();

    match renderer {
        Renderer::Vulkan => VecDeque::from([vulkan, opengl]),
        Renderer::OpenGl => VecDeque::from([opengl, vulkan]),
        // A frontend on OpenGL ES says that it prefers OpenGL too, so the preference counts for the whole family.
        Renderer::Auto if preferred.is_some_and(HwContextType::is_opengl_family) => {
            VecDeque::from([[opengl, vulkan].concat()])
        }
        Renderer::Auto => VecDeque::from([[vulkan, opengl].concat()]),
    }
}

fn vulkan_candidate() -> HwRenderConfig {
    HwRenderConfig::new(HwContextType::Vulkan)
        .with_version(ash::vk::API_VERSION_1_3, 0)
        .with_bottom_left_origin(true)
        .with_cache_context(true)
        .with_debug_context(true)
}

/// Desktop OpenGL and OpenGL ES, of which a frontend has only one.
///
/// No OpenGL ES 2, as wgpu can't use it.
fn opengl_candidates() -> Vec<HwRenderConfig> {
    let candidates = if cfg!(target_os = "macos") {
        // The newest that Apple has. Its compatibility contexts stop at 2.1.
        vec![HwRenderConfig::opengl_core(4, 1), HwRenderConfig::opengles3()]
    } else {
        vec![
            HwRenderConfig::opengl_core(4, 3),
            HwRenderConfig::opengl(),
            HwRenderConfig::opengles3(),
        ]
    };

    candidates
        .into_iter()
        .map(|config| {
            config
                .with_bottom_left_origin(false) // wgpu puts the picture's top row first, as everywhere else.
                .with_cache_context(true)
                .with_debug_context(cfg!(debug_assertions))
        })
        .collect()
}

fn warn_of_substitute(env: &mut Environment<'_>, wanted: &str, got: &str) {
    let text = format!("Couldn't use {wanted}, so Ruffle renders with {got}.");
    warn!("{text}");
    let message = ExtendedMessage::new(text.as_str())
        .with_duration_millis(5000u32)
        .with_level(LogLevel::Warn);
    if !env.set_message_ext(message) {
        warn!("RETRO_ENVIRONMENT_SET_MESSAGE_EXT failed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use HwContextType::{D3d11, OpenGl, OpenGlCore, OpenGlEs3, Vulkan};

    #[cfg(not(target_os = "macos"))]
    const ANY_OPENGL: &[HwContextType] = &[OpenGlCore, OpenGl, OpenGlEs3];
    #[cfg(target_os = "macos")]
    const ANY_OPENGL: &[HwContextType] = &[OpenGlCore, OpenGlEs3];

    fn context_types(renderer: Renderer, preferred: Option<HwContextType>) -> Vec<Vec<HwContextType>> {
        candidates(renderer, preferred)
            .into_iter()
            .map(|round| round.into_iter().map(|config| config.context_type).collect())
            .collect()
    }

    #[test]
    fn auto_starts_with_vulkan() {
        for preferred in [None, Some(Vulkan), Some(D3d11)] {
            assert_eq!(
                context_types(Renderer::Auto, preferred),
                [[&[Vulkan], ANY_OPENGL].concat()]
            );
        }
    }

    #[test]
    fn auto_starts_with_opengl_if_the_frontend_prefers_it() {
        for preferred in [OpenGl, OpenGlCore, OpenGlEs3] {
            assert_eq!(
                context_types(Renderer::Auto, Some(preferred)),
                [[ANY_OPENGL, &[Vulkan]].concat()]
            );
        }
    }

    #[test]
    fn a_picked_renderer_comes_before_its_substitute() {
        // Even if the frontend prefers the other one.
        assert_eq!(
            context_types(Renderer::Vulkan, Some(OpenGlCore)),
            [&[Vulkan], ANY_OPENGL]
        );
        assert_eq!(context_types(Renderer::OpenGl, Some(Vulkan)), [ANY_OPENGL, &[Vulkan]]);
    }
}
