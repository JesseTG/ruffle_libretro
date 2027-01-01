use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use euclid::Size2D;
use libretro::{HwContextType, SystemAvInfo, VfsInterface};
#[cfg(feature = "profiler")]
use profiling::tracy_client::Client;
use ruffle_core::tag_utils::SwfMovieData;
use ruffle_core::{PlayerEvent, StageAlign, StageScaleMode};

use crate::backend::render::RenderContext;
use crate::backend::ui::UiMessageQueue;
use crate::core::config::Config;
use crate::core::state::PlayerState;
use crate::core::viewport::{Display, Viewport};
use crate::util::math::Pixels;
use crate::util::mouse::MouseState;

pub struct Ruffle {
    player: PlayerState,
    /// The loaded game, which each reset plays from the start.
    movie: Option<SwfMovieData>,
    /// What every player renders with, for as long as the frontend's hardware context exists.
    render_context: Option<Rc<RenderContext>>,
    reset_requested: bool,
    av_info: Option<SystemAvInfo>,
    /// What `av_info` goes back to if the frontend turns down a new sample rate.
    old_av_info: Option<SystemAvInfo>,
    display: Display,
    /// What an active player has. A pending one gets it once it's built.
    viewport: Viewport,
    /// The size of the picture that the frontend got last.
    last_picture: Size2D<u32, Pixels>,
    vfs: Option<VfsInterface>,
    config: Config,
    /// The movie's own, from before the core option overrode it.
    movie_scale_mode: StageScaleMode,
    /// The same for the alignment.
    movie_align: StageAlign,
    /// Whether the frontend takes samples as `f32`, which it decides once per game.
    float_audio: bool,
    queued_events: VecDeque<PlayerEvent>,
    mouse_state: MouseState,
    /// The time since the previous frame in microseconds, until `run` uses it.
    frame_delta: Option<i64>,
    ui_messages: UiMessageQueue,
    /// What the player sets when the movie asks to quit, until `run` acts on it.
    quit_requested: Arc<AtomicBool>,
    #[cfg(feature = "profiler")]
    tracy_client: Option<Client>,
}

// SAFETY: The player and its backends aren't `Send`, but nothing outside of `Ruffle` refers to them,
// so they only change threads together. A frontend calls a core from one thread at a time.
unsafe impl Send for Ruffle {}

impl Ruffle {
    pub fn new() -> Ruffle {
        Ruffle {
            player: PlayerState::Uninitialized,
            movie: None,
            render_context: None,
            reset_requested: false,
            av_info: None,
            old_av_info: None,
            display: Display::default(),
            viewport: Viewport::default(),
            last_picture: Size2D::default(),
            vfs: None,
            config: Config::new(),
            movie_scale_mode: StageScaleMode::default(),
            movie_align: StageAlign::default(),
            float_audio: false,
            queued_events: VecDeque::with_capacity(16),
            mouse_state: MouseState::default(),
            frame_delta: None,
            ui_messages: UiMessageQueue::default(),
            quit_requested: Arc::default(),
            #[cfg(feature = "profiler")]
            tracy_client: None,
        }
    }
}

pub mod config;
#[expect(clippy::module_inception, reason = "it holds the `Core` implementation")]
mod core;
mod input;
mod state;
mod viewport;
