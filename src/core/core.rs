use std::any::Any;
use std::error::Error;
use std::panic;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use euclid::Vector2D;
use libretro::{
    Core, CoreEventConfig, Environment, ExtendedMessage, FrameTime, GameGeometry, GameInfo, HwContextType,
    KeyboardEvent, LogLevel, MessageTarget, PixelFormat, Runtime, SystemAvInfo, SystemInfo, SystemTiming,
    VfsInterfaceVersion,
};
use log::{debug, error, info, warn};

#[cfg(feature = "profiler")]
use profiling;

#[cfg(feature = "profiler")]
use profiling::tracy_client;
use ruffle_core::backend::storage::MemoryStorageBackend;
use ruffle_core::config::Letterbox;
use ruffle_core::tag_utils::SwfMovieData;
use ruffle_core::{FloatDuration, LoadBehavior, Player, PlayerBuilder, PlayerEvent};
use ruffle_render::backend::ViewportDimensions;
use ruffle_video_software::backend::SoftwareVideoBackend;
use thiserror::Error as ThisError;

use crate::backend::audio::{to_i16, RetroAudioBackend};
use crate::backend::log::RetroLogBackend;
use crate::backend::render::vulkan::render_interface::get_hw_render_interface_vulkan;
use crate::backend::render::vulkan::VulkanWgpuRenderBackend;
use crate::backend::render::HardwareRenderError::UnsupportedHardwareContext;
use crate::backend::render::{enable_hw_render, enable_hw_render_negotiation_interface};
use crate::backend::storage::{RetroVfsStorageBackend, StorageError};
use crate::backend::ui::{RetroUiBackend, UiMessage};
use crate::core::config::defaults;
use crate::core::state::PlayerState::*;
use crate::core::{input, Ruffle};
use crate::options::{self, FileAccessPolicy, WebBrowserAccess};
use crate::{built_info, util};

#[derive(ThisError, Debug)]
pub enum CoreError {
    #[error("No game was provided")]
    NoGameProvided,

    #[error("Failed to load SWF")]
    FailedToLoadSwf,

    #[error("{0} failed")]
    EnvironmentCallFailed(&'static str),
}

/// What the frontend's frame time callback counts as one frame: 1/60 s.
const FRAME_TIME_REFERENCE: FrameTime = FrameTime::from_micros(16667);

/// The storage backend needs `stat`, which this version added.
const VFS_INTERFACE_VERSION: u32 = 3;

impl Core for Ruffle {
    fn system_info(&self) -> SystemInfo {
        SystemInfo {
            library_name: "Ruffle".to_string(),
            library_version: built_info::PKG_VERSION.to_string(),
            valid_extensions: Some("swf".to_string()),
            need_fullpath: false,
            block_extract: false,
        }
    }

    fn av_info(&self) -> SystemAvInfo {
        debug!("Ruffle::on_get_av_info");
        self.av_info.expect("Shouldn't be called until after on_load_game")
    }

    fn configure_events(&mut self, events: &mut CoreEventConfig<Self>) {
        events
            .add_keyboard_event_listener(Self::on_keyboard_event)
            .set_frame_time_callback(FRAME_TIME_REFERENCE, Self::on_frame_time);
    }

    fn on_set_environment(&mut self, env: &mut Environment<'_>) {
        util::logger::install(env.logger());

        #[cfg(feature = "profiler")]
        if self.tracy_client.is_none() {
            self.tracy_client = Some(tracy_client::Client::start());
            profiling::register_thread!("Main Thread");
        }

        #[cfg(feature = "profiler")]
        profiling::scope!("retro_set_environment");

        if let Err(e) = env.set_core_options(&options::core_options()) {
            warn!("Failed to set core options: {e:?}");
        }

        if !env.set_support_no_game(false) {
            warn!("RETRO_ENVIRONMENT_SET_SUPPORT_NO_GAME failed");
        }

        // RetroArch also probes a core, even a running one, with environment callbacks that answer few calls.
        // One of those mustn't cost the core the interface it has.
        match env.vfs_interface(VfsInterfaceVersion::new(VFS_INTERFACE_VERSION)) {
            Some(vfs) => self.vfs = Some(vfs),
            None if self.vfs.is_none() => warn!("RETRO_ENVIRONMENT_GET_VFS_INTERFACE failed"),
            None => {}
        }

        if !env.set_controller_info(&input::controller_info()) {
            warn!("RETRO_ENVIRONMENT_SET_CONTROLLER_INFO failed");
        }
    }

    fn init(&mut self, env: &mut Environment<'_>) {
        // In case the frontend has a log interface only now.
        util::logger::install(env.logger());

        #[cfg(feature = "profiler")]
        info!("Profiling with tracy is enabled in this build");

        #[cfg(feature = "profiler")]
        profiling::scope!("retro_init");

        let existing_panic_handler = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            error!("{info}");
            existing_panic_handler(info);
        }));

        self.frontend_preferred_hw_render = match env.preferred_hw_render() {
            Some(preferred) => preferred.context_type,
            None => {
                warn!("RETRO_ENVIRONMENT_GET_PREFERRED_HW_RENDER named no hardware context type");
                HwContextType::None
            }
        };
    }

    fn deinit(&mut self) {
        debug!("Core::on_deinit()");

        // libretro-core drops the core next.
        // What's left of the player has to go before the profiler does.
        self.player = Uninitialized;

        #[cfg(feature = "profiler")]
        {
            self.tracy_client = None;

            unsafe {
                tracy_client::sys::___tracy_shutdown_profiler();
            }
        }
    }

    fn reset(&mut self) {
        debug!("Core::on_reset()");
    }

    fn run(&mut self, runtime: &mut Runtime<'_>) {
        #[cfg(feature = "profiler")]
        let run_span = tracy_client::span!("retro_run", 0);

        if runtime.environment().variables_updated() {
            self.update_options(&mut runtime.environment());
        }

        {
            #[cfg(feature = "profiler")]
            profiling::scope!("retro_input_poll_t");
            runtime.poll_input();
        }

        let delta_us = self.frame_delta.take();

        if let Exiting = self.player {
            error!("Hardware context lost, core will now exit.");
            let mut env = runtime.environment();
            Self::notify_context_lost(&mut env);
            env.shutdown();
            return;
        }

        #[cfg(feature = "profiler")]
        if let Some(delta) = delta_us {
            run_span.emit_value(delta as u64);
        }

        if let (Active(player), Some(delta)) = (&self.player, delta_us) {
            // A handle of our own, so that the rest of `self` can change while the player is locked.
            let player = Arc::clone(player);
            let Ok(mut player) = player.lock() else {
                // libretro-core caught a panic that left the player in an unknown state.
                // The player stays until `hw_context_destroy`, because the frontend can still draw its last frame.
                error!("The player panicked earlier, core will now exit.");
                runtime.environment().shutdown();
                return;
            };
            let geometry = self
                .av_info
                .as_ref()
                .expect("av_info should've been initialized")
                .geometry;
            self.handle_input(&mut player, &geometry, runtime);

            {
                #[cfg(feature = "profiler")]
                profiling::scope!("Player::tick");

                player.tick(FloatDuration::from_millis((delta as f64) / 1000.0));
                // Ruffle wants milliseconds, we have microseconds.
            }

            Self::render_graphics(&mut player, &geometry, runtime);

            self.send_audio(&mut player, runtime);

            // TODO: React to changed settings
        }

        self.send_ui_messages(&mut runtime.environment());

        #[cfg(feature = "profiler")]
        profiling::finish_frame!();
    }

    fn load_game(&mut self, game: Option<GameInfo<'_>>, runtime: &mut Runtime<'_>) -> bool {
        // TODO: Catch panics in here to we can exit gracefully

        self.update_options(&mut runtime.environment());

        match self.load_movie(game, &mut runtime.environment()) {
            Ok(()) => true,
            Err(err) => {
                error!("Failed to load game: {err:?}");
                false
            }
        }
    }

    fn unload_game(&mut self) {
        // TODO: Call vfs_flush
        #[cfg(feature = "profiler")]
        profiling::scope!("retro_unload_game");
        debug!("Ruffle::on_unload_game()");
        self.player = Uninitialized;
    }

    fn hw_context_reset(&mut self, runtime: &mut Runtime<'_>) {
        debug!("Core::on_hw_context_reset()");
        #[cfg(feature = "profiler")]
        profiling::scope!("retro_hw_render_callback::context_reset");
        match &self.player {
            Active(_) => {
                // Game is already running
                self.player = Exiting;
                runtime.environment().shutdown();
            }
            Pending(builder) => {
                // Game is waiting for hardware context to be ready
                self.player = match self.finalize_player(builder.take(), runtime) {
                    // We take ownership of the builder, then throw it out after the player is built
                    Ok(player) => {
                        info!("Initialized render backend and finalized player");
                        Active(player)
                    }
                    Err(error) => {
                        error!("Failed to initialize render backend: {error}");
                        Uninitialized
                    }
                };
            }
            Uninitialized => {
                warn!("Resetting hardware context before core is ready");
            }
            Exiting => {
                warn!("Resetting hardware context after a fatal error");
            }
        };

        self.send_ui_messages(&mut runtime.environment());
    }

    fn hw_context_destroy(&mut self, runtime: &mut Runtime<'_>) {
        debug!("Core::on_hw_context_destroyed()");
        #[cfg(feature = "profiler")]
        profiling::scope!("retro_hw_render_callback::context_destroy");
        match &self.player {
            Active(_) => {
                self.player = Exiting;
                runtime.environment().shutdown();
            }
            _ => {
                warn!("Destroying hardware context without an active player");
            }
        }
    }
}

const CONTEXT_LOST_MESSAGE: &str = "Hardware context lost, and Ruffle can't reinitialize it.\nPlease reload the game.";
const CONTEXT_LOST_PRIORITY: u32 = 32;
const CONTEXT_LOST_DURATION: u32 = 3000;

impl Ruffle {
    fn load_movie(&mut self, game: Option<GameInfo<'_>>, env: &mut Environment<'_>) -> anyhow::Result<()> {
        #[cfg(feature = "profiler")]
        profiling::scope!("retro_load_game");
        require(
            env.set_pixel_format(PixelFormat::Xrgb8888),
            "RETRO_ENVIRONMENT_SET_PIXEL_FORMAT",
        )?;

        // libretro-core has asked for this callback and the keyboard's, without checking the frontend's answer.
        // The player can't run without them, so ask again.
        require(
            env.set_frame_time_callback(FRAME_TIME_REFERENCE),
            "RETRO_ENVIRONMENT_SET_FRAME_TIME_CALLBACK",
        )?;

        enable_hw_render(env, self.frontend_preferred_hw_render)?;
        enable_hw_render_negotiation_interface(env, self.frontend_preferred_hw_render)?;

        require(
            env.set_input_descriptors(&input::input_descriptors()),
            "RETRO_ENVIRONMENT_SET_INPUT_DESCRIPTORS",
        )?;
        require(env.set_keyboard_callback(), "RETRO_ENVIRONMENT_SET_KEYBOARD_CALLBACK")?;

        let game = game.ok_or(CoreError::NoGameProvided)?;

        // TODO: log the game's name to the profiler with Span.emit_value

        let buffer = game.data.ok_or(CoreError::NoGameProvided)?;
        let movie = SwfMovieData::from_data(buffer, "http://localhost".to_string(), None, None)
            .ok()
            .ok_or(CoreError::FailedToLoadSwf)?;

        let dimensions = ViewportDimensions {
            width: movie.width().to_pixels().round() as u32,
            height: movie.height().to_pixels().round() as u32,
            scale_factor: 1.0f64, // TODO: figure this out
        };

        self.av_info = Some(SystemAvInfo {
            geometry: GameGeometry {
                base_width: dimensions.width,
                base_height: dimensions.height,
                max_width: dimensions.width,
                max_height: dimensions.height,
                aspect_ratio: (dimensions.width as f32) / (dimensions.height as f32),
            },
            timing: SystemTiming {
                fps: f64::from(movie.frame_rate()),
                sample_rate: self.config.sample_rate as f64,
            },
        });

        self.float_audio = env.negotiate_float_audio();
        debug!("Sending samples as {}", if self.float_audio { "f32" } else { "i16" });

        let builder = PlayerBuilder::new()
            .with_movie(movie)
            .with_ui(RetroUiBackend::new(self.ui_messages.clone()))
            .with_log(RetroLogBackend::new())
            .with_audio(RetroAudioBackend::new(2, self.config.sample_rate))
            .with_video(SoftwareVideoBackend::new())
            .with_autoplay(self.config.autoplay)
            .with_letterbox(self.config.letterbox)
            .with_max_execution_duration(self.config.max_execution_duration)
            .with_viewport_dimensions(dimensions.width, dimensions.height, dimensions.scale_factor)
            .with_fullscreen(true)
            .with_load_behavior(self.config.load_behavior)
            .with_spoofed_url(self.config.spoofed_url.clone());

        let builder = match env.save_directory() {
            Some(base_path) => {
                let vfs = self
                    .vfs
                    .ok_or(StorageError::FailedToGetInterface(VFS_INTERFACE_VERSION))?;

                builder.with_storage(Box::new(RetroVfsStorageBackend::new(Path::new(&base_path), vfs)?))
            }
            None => builder.with_storage(Box::new(MemoryStorageBackend::new())),
        };

        // Renderer not initialized here, because we can't do so
        // until the frontend calls on_hw_context_reset

        self.player = Pending(builder.into());

        Ok(())
    }

    /// Reads the core options, which the frontend has in full once it loads a game.
    fn update_options(&mut self, env: &mut Environment<'_>) {
        #[cfg(feature = "profiler")]
        profiling::scope!("Ruffle::on_options_changed");
        self.config.autoplay = match env.get_variable("ruffle_autoplay").as_deref() {
            Some("true") => true,
            Some("false") => false,
            _ => defaults::AUTOPLAY,
        };

        self.config.letterbox = match env.get_variable("ruffle_letterbox").as_deref() {
            Some("off") => Letterbox::Off,
            Some("fullscreen") => Letterbox::Fullscreen,
            Some("on") => Letterbox::On,
            _ => defaults::LETTERBOX,
        }; // TODO: Should I reset the driver if this changed?

        self.config.max_execution_duration = env
            .get_variable("ruffle_max_execution_duration")
            .and_then(|s| s.parse::<u64>().ok())
            .map(Duration::from_secs)
            .unwrap_or(defaults::MAX_EXECUTION_DURATION);

        self.config.msaa = env
            .get_variable("ruffle_msaa")
            .and_then(|s| s.parse::<u8>().ok())
            .unwrap_or(defaults::MSAA);

        self.config.file_access_policy = match env.get_variable("ruffle_file_access_policy").as_deref() {
            Some("never") => FileAccessPolicy::Never,
            Some("notify") => FileAccessPolicy::Notify,
            Some("always") => FileAccessPolicy::Always,
            _ => defaults::FILE_ACCESS_POLICY,
        };

        self.config.web_browser_access = match env.get_variable("ruffle_web_browser_access").as_deref() {
            Some("off") => WebBrowserAccess::Ignore,
            Some("off-notify") => WebBrowserAccess::Notify,
            Some("external") => WebBrowserAccess::OpenInBrowser,
            _ => defaults::WEB_BROWSER_ACCESS,
        };

        self.config.sample_rate = env
            .get_variable("ruffle_audio_sample_rate")
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(defaults::SAMPLE_RATE);

        self.config.load_behavior = match env.get_variable("ruffle_load_behavior").as_deref() {
            Some("streaming") => LoadBehavior::Streaming,
            Some("blocking") => LoadBehavior::Blocking,
            Some("delayed") => LoadBehavior::Delayed,
            _ => defaults::LOAD_BEHAVIOR,
        };

        if let Active(player) = &self.player {
            let mut player = player.lock().unwrap();

            player.set_letterbox(self.config.letterbox); // TODO: What if old letterbox == new letterbox?
            player.set_max_execution_duration(self.config.max_execution_duration);
        }
    }

    fn on_frame_time(&mut self, time: FrameTime) {
        self.frame_delta = Some(time.as_micros());
    }

    fn on_keyboard_event(&mut self, event: KeyboardEvent) {
        let KeyboardEvent {
            down,
            key: keycode,
            character,
            modifiers: key_modifiers,
        } = event;
        let character = character.as_raw();

        debug!("retro_keyboard_callback_fn(down = {down}, keycode = {keycode:?}, character = {character}, key_modifiers = {key_modifiers:?})");
        #[cfg(feature = "profiler")]
        profiling::scope!("retro_keyboard_callback::callback");
        let key = util::keyboard::to_key_descriptor(keycode, key_modifiers);
        if !down {
            self.queued_events.push_back(PlayerEvent::KeyUp { key });
            return;
        }

        self.queued_events.push_back(PlayerEvent::KeyDown { key });
        if let Some(code) = util::keyboard::to_text_control(key) {
            self.queued_events.push_back(PlayerEvent::TextControl { code });
        } else if let Some(codepoint) = util::keyboard::to_typed_char(key, character, key_modifiers) {
            self.queued_events.push_back(PlayerEvent::TextInput { codepoint });
        }
    }

    fn finalize_player(
        &self,
        mut builder: PlayerBuilder,
        runtime: &mut Runtime<'_>,
    ) -> Result<Arc<Mutex<Player>>, Box<dyn Error>> {
        #[cfg(feature = "profiler")]
        profiling::scope!("Ruffle::finalize_player");
        let av_info = &self
            .av_info
            .expect("av_info should've been initialized in on_load_game");

        let context_type = runtime
            .hw_context_type()
            .ok_or("The frontend reset a hardware context that the core never asked for")?;

        builder = match context_type {
            HwContextType::OpenGl
            | HwContextType::OpenGlEs2
            | HwContextType::OpenGlEs3
            | HwContextType::OpenGlCore
            | HwContextType::OpenGlEsVersion => todo!("OpenGL rendering"),
            HwContextType::Vulkan => {
                let render_interface = get_hw_render_interface_vulkan(&mut runtime.environment())?;
                builder.with_renderer(VulkanWgpuRenderBackend::new(&av_info.geometry, &render_interface)?)
            }
            other => Err(UnsupportedHardwareContext(other))?,
        };

        Ok(builder.build())
    }

    fn handle_input(&mut self, player: &mut Player, geometry: &GameGeometry, runtime: &Runtime<'_>) {
        #[cfg(feature = "profiler")]
        profiling::scope!("Ruffle::handle_input");

        let new_mouse_state = self.mouse_state.next_state(geometry, runtime);

        // A frontend may report keys as late as the first input query after a poll.
        // The player gets them in this frame, before what the mouse did.
        runtime.dispatch_keyboard_events(self);

        // The cursor shows up with the mouse's first move or click.
        if new_mouse_state.delta != Vector2D::zero() || new_mouse_state.button != self.mouse_state.button {
            ui_backend(player).move_pointer(new_mouse_state.position);
        }

        if self.mouse_state.delta != Vector2D::zero() {
            self.queued_events.push_back(PlayerEvent::MouseMove {
                x: new_mouse_state.position.x as f64,
                y: new_mouse_state.position.y as f64,
            });
        }

        match (self.mouse_state.button, new_mouse_state.button) {
            (Some(old_button), None) => self.queued_events.push_back(PlayerEvent::MouseUp {
                x: new_mouse_state.position.x as f64,
                y: new_mouse_state.position.y as f64,
                button: old_button,
            }),
            (None, Some(new_button)) => self.queued_events.push_back(PlayerEvent::MouseDown {
                x: new_mouse_state.position.x as f64,
                y: new_mouse_state.position.y as f64,
                button: new_button,
                index: None,
            }),
            (Some(old_button), Some(new_button)) if old_button != new_button => {
                self.queued_events.push_back(PlayerEvent::MouseUp {
                    x: new_mouse_state.position.x as f64,
                    y: new_mouse_state.position.y as f64,
                    button: old_button,
                });

                self.queued_events.push_back(PlayerEvent::MouseDown {
                    x: new_mouse_state.position.x as f64,
                    y: new_mouse_state.position.y as f64,
                    button: new_button,
                    index: None,
                });
            }
            _ => {}
        };

        for e in self.queued_events.drain(..) {
            player.handle_event(e);
        }

        self.mouse_state = new_mouse_state;
    }

    fn render_graphics(player: &mut Player, geometry: &GameGeometry, runtime: &Runtime<'_>) {
        let ui = ui_backend(player).run(geometry.base_width, geometry.base_height);
        (player.renderer_mut() as &mut dyn Any)
            .downcast_mut::<VulkanWgpuRenderBackend>()
            .expect("Unexpected RenderBackend implementation")
            .set_ui(ui);

        {
            #[cfg(feature = "profiler")]
            profiling::scope!("Player::render");
            player.render(); // Even if no movie frame ran, as the cursor may have moved.
        }

        {
            #[cfg(feature = "profiler")]
            profiling::scope!("retro_video_refresh_t");

            runtime.video_refresh_hw(geometry.max_width, geometry.max_height, 0);
        }
    }

    fn send_audio(&self, player: &mut Player, runtime: &Runtime<'_>) {
        #[cfg(feature = "profiler")]
        profiling::scope!("retro_run::handle_audio");
        let audio = (player.audio() as &dyn Any)
            .downcast_ref::<RetroAudioBackend>()
            .expect("Unexpected AudioBackend implementation");

        if let Some(samples) = audio.current_samples() {
            #[cfg(feature = "profiler")]
            profiling::scope!("retro_audio_sample_batch_t");

            let (frames, _) = samples.as_chunks::<2>();
            if self.float_audio {
                runtime.audio_sample_batch_float(frames);
            } else {
                let frames: Vec<_> = frames.iter().map(|frame| frame.map(to_i16)).collect();
                runtime.audio_sample_batch(&frames);
            }
        }
    }

    /// Gives the frontend the messages that the player's UI backend left for it.
    fn send_ui_messages(&self, env: &mut Environment<'_>) {
        let messages: Vec<UiMessage> = self
            .ui_messages
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .drain(..)
            .collect();

        for message in messages {
            let message_sent = env.set_message_ext(
                ExtendedMessage::new(message.text.as_str())
                    .with_duration_millis(message.duration)
                    .with_level(match message.level {
                        log::Level::Error => LogLevel::Error,
                        log::Level::Warn => LogLevel::Warn,
                        log::Level::Info => LogLevel::Info,
                        log::Level::Debug | log::Level::Trace => LogLevel::Debug,
                    })
                    .with_target(MessageTarget::All),
            );

            if !message_sent {
                log::log!(message.level, "{}", message.text);
                warn!("RETRO_ENVIRONMENT_SET_MESSAGE_EXT failed");
            }
        }
    }

    fn notify_context_lost(env: &mut Environment<'_>) {
        let message_sent = env.set_message_ext(
            ExtendedMessage::new(CONTEXT_LOST_MESSAGE)
                .with_duration_millis(CONTEXT_LOST_DURATION)
                .with_priority(CONTEXT_LOST_PRIORITY)
                .with_level(LogLevel::Error)
                .with_target(MessageTarget::All),
        );

        if !message_sent {
            error!("{CONTEXT_LOST_MESSAGE}");
            error!("Additionally, RETRO_ENVIRONMENT_SET_MESSAGE_EXT failed");
        }
    }
}

fn ui_backend(player: &mut Player) -> &mut RetroUiBackend {
    (player.ui_mut() as &mut dyn Any)
        .downcast_mut::<RetroUiBackend>()
        .expect("Unexpected UiBackend implementation")
}

/// Names the environment call that the frontend turned down.
fn require(succeeded: bool, environment_call: &'static str) -> Result<(), CoreError> {
    if succeeded {
        Ok(())
    } else {
        Err(CoreError::EnvironmentCallFailed(environment_call))
    }
}
