use std::collections::VecDeque;

use libretro::{HwContextType, SystemAvInfo, VfsInterface};
#[cfg(feature = "profiler")]
use profiling::tracy_client::Client;
use ruffle_core::PlayerEvent;

use crate::backend::ui::UiMessageQueue;
use crate::core::config::Config;
use crate::core::state::PlayerState;
use crate::util::mouse::MouseState;

pub struct Ruffle {
    player: PlayerState,
    av_info: Option<SystemAvInfo>,
    vfs: Option<VfsInterface>,
    config: Config,
    frontend_preferred_hw_render: HwContextType,
    /// Whether the frontend takes samples as `f32`, which it decides once per game.
    float_audio: bool,
    queued_events: VecDeque<PlayerEvent>,
    mouse_state: MouseState,
    /// The time since the previous frame in microseconds, until `run` uses it.
    frame_delta: Option<i64>,
    ui_messages: UiMessageQueue,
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
            av_info: None,
            vfs: None,
            config: Config::new(),
            frontend_preferred_hw_render: HwContextType::None,
            float_audio: false,
            queued_events: VecDeque::with_capacity(16),
            mouse_state: MouseState::default(),
            frame_delta: None,
            ui_messages: UiMessageQueue::default(),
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
