use std::any::Any;
use std::error::Error;
use std::mem;
use std::panic;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Once, PoisonError};
use std::time::Duration;

use euclid::{Vector2D, size2};
use libretro::{
    Core, CoreEventConfig, Environment, ExtendedMessage, FrameTime, GameInfo, HwContextType, KeyboardEvent, LogLevel,
    MessageTarget, PixelFormat, Runtime, SystemAvInfo, SystemAvInfoResponse, SystemInfo, SystemTiming,
    VfsInterfaceVersion,
};
use log::{debug, error, info, warn};

#[cfg(feature = "profiler")]
use profiling;

#[cfg(feature = "profiler")]
use profiling::tracy_client;
use ruffle_core::TickMode;
use ruffle_core::backend::storage::MemoryStorageBackend;
use ruffle_core::config::Letterbox;
use ruffle_core::events::{LogicalKey, MouseButton, NamedKey};
use ruffle_core::tag_utils::SwfMovieData;
use ruffle_core::{FloatDuration, LoadBehavior, Player, PlayerBuilder, PlayerEvent, StageAlign, StageScaleMode};
use ruffle_render::backend::ViewportDimensions;
use ruffle_video_software::backend::SoftwareVideoBackend;
use thiserror::Error as ThisError;

use crate::backend::audio::{RetroAudioBackend, to_i16};
use crate::backend::fscommand::RetroFsCommandProvider;
use crate::backend::log::RetroLogBackend;
use crate::backend::render::HardwareRenderError::UnsupportedHardwareContext;
use crate::backend::render::backend::RetroRenderBackend;
use crate::backend::render::opengl::GlContext;
use crate::backend::render::vulkan::VulkanContext;
use crate::backend::render::vulkan::render_interface::get_hw_render_interface_vulkan;
use crate::backend::render::{RenderContext, request_renderer};
use crate::backend::storage::{RetroVfsStorageBackend, StorageError};
use crate::backend::ui::{Closed, RetroUiBackend, UiMessage};
use crate::core::config::defaults;
use crate::core::state::PlayerState::*;
use crate::core::viewport::{Display, MAX_SIDE, Viewport};
use crate::core::{Ruffle, input};
use crate::options::{self, FileAccessPolicy, Renderer, WebBrowserAccess};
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

        // Only once, or a core that stays loaded would add a hook for each game.
        static PANIC_HOOK: Once = Once::new();
        PANIC_HOOK.call_once(|| {
            let existing_panic_handler = panic::take_hook();
            panic::set_hook(Box::new(move |info| {
                error!("{info}");
                existing_panic_handler(info);
            }));
        });
    }

    fn deinit(&mut self) {
        debug!("Core::on_deinit()");

        // libretro-core drops the core next.
        // What's left of the player has to go before the profiler does.
        self.player = Uninitialized;
        self.render_context = None;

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

        // Only `run` can read the core options, so it does the rest.
        self.reset_requested = true;
        self.queued_events.clear();
    }

    fn run(&mut self, runtime: &mut Runtime<'_>) {
        #[cfg(feature = "profiler")]
        let run_span = tracy_client::span!("retro_run", 0);

        {
            #[cfg(feature = "profiler")]
            profiling::scope!("retro_input_poll_t");
            runtime.poll_input();
        }

        // Goes before the frontend draws. Anything the player does can use the renderer.
        let render_guard = self.render_context.as_ref().map(RenderContext::enter);

        if runtime.environment().variables_updated() {
            self.update_options(&mut runtime.environment());
        }

        let delta_us = self.frame_delta.take();

        if let Exiting = self.player {
            error!("Hardware context lost, core will now exit.");
            let mut env = runtime.environment();
            notify_error(&mut env, CONTEXT_LOST_MESSAGE);
            env.shutdown();
            return;
        }

        let mut must_wait = false;
        if mem::take(&mut self.reset_requested) {
            must_wait = self.restart(runtime);
        } else {
            // For a restart that had to wait for the frontend.
            self.finalize_player();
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
            self.update_viewport(&mut player, runtime);
            self.handle_input(&mut player, runtime);

            {
                #[cfg(feature = "profiler")]
                profiling::scope!("Player::tick");

                player.tick(FloatDuration::from_millis((delta as f64) / 1000.0));
                // Ruffle wants milliseconds, we have microseconds.
            }

            // The frontend's time can be negative, but egui's can't.
            let frame_time = Duration::from_micros(delta.try_into().unwrap_or(0));
            self.render_graphics(&mut player, frame_time, runtime);
            self.finish_menu(&mut player, &mut runtime.environment());

            drop(render_guard);
            {
                #[cfg(feature = "profiler")]
                profiling::scope!("retro_video_refresh_t");
                self.last_picture = self.viewport.pixels;
                runtime.video_refresh_hw(self.last_picture.width, self.last_picture.height, 0);
            }

            self.send_audio(&mut player, runtime);

            // TODO: React to changed settings
        } else if must_wait {
            drop(render_guard);
            runtime.video_refresh_dupe(self.last_picture.width, self.last_picture.height);
        }

        self.send_ui_messages(&mut runtime.environment());

        // Last, so that the frontend has this frame's picture, sound, and messages.
        if self.quit_requested.swap(false, Ordering::Relaxed) {
            info!("The movie asked to quit");
            if !runtime.environment().shutdown() {
                warn!("RETRO_ENVIRONMENT_SHUTDOWN failed");
            }
        }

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
        self.render_context = None;
        self.movie = None;
        self.reset_requested = false;
    }

    fn system_av_info_response(&mut self, response: SystemAvInfoResponse, _runtime: &mut Runtime<'_>) {
        if !response.accepted {
            warn!("RETRO_ENVIRONMENT_SET_SYSTEM_AV_INFO failed, so the sample rate stays the same");
            self.av_info = self.old_av_info;
        }
    }

    fn hw_context_reset(&mut self, runtime: &mut Runtime<'_>) {
        debug!("Core::on_hw_context_reset()");
        #[cfg(feature = "profiler")]
        profiling::scope!("retro_hw_render_callback::context_reset");

        // Without a `context_destroy`, the old context and all that was in it are gone.
        // Freeing any of it now would free the new context's objects, as OpenGL reuses their names.
        mem::forget(self.render_context.take());

        match &self.player {
            Active(player) => {
                // Game is already running
                player
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .flush_shared_objects();
                mem::forget(mem::replace(&mut self.player, Exiting));
                runtime.environment().shutdown();
            }
            Pending(_) => {
                // Game is waiting for hardware context to be ready
                match self.create_render_context(runtime) {
                    Ok(context) => {
                        let _render_guard = context.enter();
                        self.render_context = Some(context);
                        // The frontend may only know the display by now, and the GPU has its own limit.
                        self.display = Display::ask(&mut runtime.environment());
                        self.viewport = self.fit_viewport();
                        self.finalize_player();
                    }
                    Err(error) => {
                        error!("Failed to initialize hardware context: {error}");
                        self.player = Uninitialized;
                        let mut env = runtime.environment();
                        notify_error(&mut env, &format!("{error}.\n{CONTEXT_REFUSED_ADVICE}"));
                        env.shutdown();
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

    fn hw_context_destroy(&mut self, _runtime: &mut Runtime<'_>) {
        debug!("Core::on_hw_context_destroyed()");
        #[cfg(feature = "profiler")]
        profiling::scope!("retro_hw_render_callback::context_destroy");

        // An active player still has it, so it goes when that does.
        self.render_context = None;

        match &self.player {
            Active(_) => {
                // Unloading the game starts with this too, and RetroArch 1.22.2 would shut down the next game instead.
                // If this one goes on, `run` shuts it down.
                self.player = Exiting;
            }
            Pending(_) => {} // `hw_context_reset` gives it another one.
            _ => {
                warn!("Destroying hardware context without an active player");
            }
        }
    }
}

const CONTEXT_LOST_MESSAGE: &str = "Hardware context lost, and Ruffle can't reinitialize it.\nPlease reload the game.";
const CONTEXT_REFUSED_ADVICE: &str = "Try another video driver, or another renderer in the core options.";
const ERROR_PRIORITY: u32 = 32;
const ERROR_DURATION: u32 = 3000;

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

        // Not in `Config`, because a new value means nothing to a game that's already loaded.
        let renderer = match env.get_variable("ruffle_renderer").as_deref() {
            Some("auto") => Renderer::Auto,
            Some("vulkan") => Renderer::Vulkan,
            Some("opengl") => Renderer::OpenGl,
            _ => defaults::RENDERER,
        };
        request_renderer(env, renderer)?;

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

        self.movie = Some(movie.clone());
        self.display = Display::ask(env);
        self.viewport = self.fit_viewport();
        self.last_picture = self.viewport.pixels;

        self.av_info = Some(SystemAvInfo {
            geometry: self.viewport.geometry(),
            timing: SystemTiming {
                fps: f64::from(movie.frame_rate()),
                sample_rate: self.config.sample_rate as f64,
            },
        });

        self.float_audio = env.negotiate_float_audio();
        debug!("Sending samples as {}", if self.float_audio { "f32" } else { "i16" });

        // Renderer not initialized here, because we can't do so
        // until the frontend calls on_hw_context_reset

        self.player = Pending(self.player_builder(movie, env)?.into());

        Ok(())
    }

    /// Sets up a player with the current core options and the frontend's language.
    /// `finalize_player` adds what depends on the frontend's audio and video.
    fn player_builder(&self, movie: SwfMovieData, env: &mut Environment<'_>) -> anyhow::Result<PlayerBuilder> {
        let language = util::language::to_language_identifier(env.language().unwrap_or_default());

        let builder = PlayerBuilder::new()
            .with_movie(movie)
            .with_ui(RetroUiBackend::new(self.ui_messages.clone(), language))
            .with_log(RetroLogBackend::new())
            .with_video(SoftwareVideoBackend::new())
            .with_fs_commands(Box::new(RetroFsCommandProvider {
                quit_requested: self.quit_requested.clone(),
            }))
            .with_autoplay(true)
            .with_tick_mode(TickMode::ConstantRate)
            .with_fullscreen(true)
            // .with_timer_clock(Ticks) Uncomment this next time we update the pinned Ruffle
            .with_scale_mode(
                self.config.scale_mode.unwrap_or_default(),
                self.config.scale_mode.is_some(),
            )
            .with_align(self.config.align.unwrap_or_default(), self.config.align.is_some())
            .with_letterbox(self.config.letterbox)
            .with_max_execution_duration(self.config.max_execution_duration)
            .with_quality(self.config.quality)
            .with_load_behavior(self.config.load_behavior)
            .with_spoofed_url(self.config.spoofed_url.clone())
            .with_player_version(Some(self.config.player_version))
            .with_player_runtime(self.config.player_runtime);

        let builder = match env.save_directory() {
            Some(base_path) => {
                let vfs = self
                    .vfs
                    .ok_or(StorageError::FailedToGetInterface(VFS_INTERFACE_VERSION))?;

                builder.with_storage(Box::new(RetroVfsStorageBackend::new(Path::new(&base_path), vfs)?))
            }
            None => {
                let message = ExtendedMessage::new("Couldn't get save directory, data won't be saved.")
                    .with_duration_millis(5000u32)
                    .with_level(LogLevel::Warn);

                env.set_message_ext(message);
                builder.with_storage(Box::new(MemoryStorageBackend::new()))
            }
        };

        Ok(builder)
    }

    /// Reads the core options, which the frontend has in full once it loads a game.
    fn update_options(&mut self, env: &mut Environment<'_>) {
        #[cfg(feature = "profiler")]
        profiling::scope!("Ruffle::on_options_changed");
        self.config.resolution = env
            .get_variable("ruffle_resolution")
            .and_then(|s| s.parse().ok())
            .unwrap_or(defaults::RESOLUTION);

        self.config.aspect_ratio = env
            .get_variable("ruffle_aspect_ratio")
            .and_then(|s| s.parse().ok())
            .unwrap_or(defaults::ASPECT_RATIO);

        // "movie" doesn't parse, and leaves these to the movie.
        let old_scale_mode = self.config.scale_mode;
        self.config.scale_mode = env.get_variable("ruffle_scale_mode").and_then(|s| s.parse().ok());

        let old_align = self.config.align;
        self.config.align = env.get_variable("ruffle_align").and_then(|s| s.parse().ok());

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

        let old_quality = self.config.quality;
        self.config.quality = env
            .get_variable("ruffle_quality")
            .and_then(|s| s.parse().ok())
            .unwrap_or(defaults::QUALITY);

        self.config.context_menu = match env.get_variable("ruffle_context_menu").as_deref() {
            Some("enabled") => true,
            Some("disabled") => false,
            _ => defaults::CONTEXT_MENU,
        };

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

        self.config.player_version = env
            .get_variable("ruffle_player_version")
            .and_then(|s| s.parse().ok())
            .unwrap_or(defaults::PLAYER_VERSION);

        self.config.player_runtime = env
            .get_variable("ruffle_player_runtime")
            .and_then(|s| s.parse().ok())
            .unwrap_or(defaults::PLAYER_RUNTIME);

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

        if let Active(player) = &self.player
            && let Ok(mut player) = player.lock()
        {
            player.set_letterbox(self.config.letterbox); // TODO: What if old letterbox == new letterbox?
            player.set_max_execution_duration(self.config.max_execution_duration);

            // The movie can change these too, so only a new value of the option overrides it.
            if self.config.quality != old_quality {
                player.set_quality(self.config.quality);
            }

            if self.config.scale_mode != old_scale_mode {
                if old_scale_mode.is_none() {
                    self.movie_scale_mode = player.scale_mode();
                }
                player.set_scale_mode(self.config.scale_mode.unwrap_or(self.movie_scale_mode));
                player.set_forced_scale_mode(self.config.scale_mode.is_some());
            }

            if self.config.align != old_align {
                player.mutate_with_update_context(|context| {
                    let stage = context.stage;
                    if old_align.is_none() {
                        self.movie_align = stage.align();
                    }
                    stage.set_forced_align(false); // Or the next line would do nothing.
                    stage.set_align(context, self.config.align.unwrap_or(self.movie_align));
                    stage.set_forced_align(self.config.align.is_some());
                });
            }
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

        debug!(
            "retro_keyboard_callback_fn(down = {down}, keycode = {keycode:?}, character = {character}, key_modifiers = {key_modifiers:?})"
        );
        #[cfg(feature = "profiler")]
        profiling::scope!("retro_keyboard_callback::callback");
        let key = util::keyboard::to_key_descriptor(keycode, key_modifiers);
        if !down {
            self.queued_events.push_back(PlayerEvent::KeyUp { key });
            return;
        }

        self.queued_events.push_back(PlayerEvent::KeyDown { key });
        if let Some(code) = util::keyboard::to_text_control(key, key_modifiers) {
            self.queued_events.push_back(PlayerEvent::TextControl { code });
        } else if let Some(codepoint) = util::keyboard::to_typed_char(key, character, key_modifiers) {
            self.queued_events.push_back(PlayerEvent::TextInput { codepoint });
        }
    }

    /// Starts the movie over in a new player, with the core options as they are now.
    ///
    /// Returns whether that player has to wait for the next frame.
    fn restart(&mut self, runtime: &mut Runtime<'_>) -> bool {
        #[cfg(feature = "profiler")]
        profiling::scope!("Ruffle::restart");
        let (Some(movie), Some(av_info)) = (self.movie.clone(), self.av_info) else {
            return false;
        };

        self.update_options(&mut runtime.environment());

        self.player = match self.player_builder(movie, &mut runtime.environment()) {
            // The old player saves its data as it's dropped here, before the new one can load it.
            Ok(builder) => Pending(builder.into()),
            Err(error) => {
                error!("Failed to reset: {error:?}");
                return false;
            }
        };

        self.display = Display::ask(&mut runtime.environment());
        self.viewport = self.fit_viewport();

        let timing = SystemTiming {
            sample_rate: self.config.sample_rate as f64,
            ..av_info.timing
        };

        if timing == av_info.timing {
            self.finalize_player();
            return false;
        }

        // The frontend may replace the hardware context while it's at it,
        // so the new player can't have it before the next frame.
        let geometry = self.viewport.geometry();
        let new_av_info = SystemAvInfo { geometry, timing };
        self.av_info = Some(new_av_info);
        self.old_av_info = Some(av_info);
        runtime.request_system_av_info(new_av_info);
        true
    }

    fn create_render_context(&self, runtime: &mut Runtime<'_>) -> Result<Rc<RenderContext>, Box<dyn Error>> {
        #[cfg(feature = "profiler")]
        profiling::scope!("Ruffle::create_render_context");
        let context_type = runtime
            .hw_context_type()
            .ok_or("The frontend reset a hardware context that the core never asked for")?;

        match context_type {
            HwContextType::Vulkan => {
                let render_interface = get_hw_render_interface_vulkan(&mut runtime.environment())?;
                let context = VulkanContext::new(&render_interface)?;
                Ok(Rc::new(RenderContext::Vulkan(context)))
            }
            opengl if opengl.is_opengl_family() => {
                let context = GlContext::new(runtime)?;
                Ok(Rc::new(RenderContext::OpenGl(context)))
            }
            other => Err(UnsupportedHardwareContext(other))?,
        }
    }

    /// Builds the pending player, if there's one and it can have a hardware context.
    fn finalize_player(&mut self) {
        let (Pending(builder), Some(context), Some(av_info)) = (&self.player, &self.render_context, &self.av_info)
        else {
            return;
        };
        #[cfg(feature = "profiler")]
        profiling::scope!("Ruffle::finalize_player");

        // We take ownership of the builder, then throw it out after the player is built
        let (width, height) = self.viewport.pixels.to_tuple();
        let builder = builder
            .take()
            .with_viewport_dimensions(width, height, self.viewport.scale());
        let renderer = RetroRenderBackend::new(context.clone(), (width, height));
        // Not the core option, because the frontend may have turned that down.
        let audio = RetroAudioBackend::new(2, av_info.timing.sample_rate as u32);

        self.player = Uninitialized; // It stays that way if building the player panics.
        match renderer {
            Ok(renderer) => {
                self.player = Active(builder.with_audio(audio).with_renderer(renderer).build());
                self.movie_scale_mode = StageScaleMode::default();
                self.movie_align = StageAlign::default();
                info!(
                    "Initialized render backend and finalized player, drawing at {:?} (display: {:?})",
                    self.viewport.pixels, self.display
                );
            }
            Err(error) => {
                error!("Failed to initialize render backend: {error}");
            }
        }
    }

    /// Fits the viewport to the movie, the display, and the core options, as they are now.
    fn fit_viewport(&self) -> Viewport {
        let movie = self.movie.as_ref().expect("movie should've been set in load_movie");
        let stage = size2(
            movie.width().to_pixels().round() as u32,
            movie.height().to_pixels().round() as u32,
        );
        let max_side = self
            .render_context
            .as_ref()
            .map_or(MAX_SIDE, |context| context.max_side());

        Viewport::fit(
            stage,
            self.display,
            self.config.resolution,
            self.config.aspect_ratio,
            max_side,
        )
    }

    /// Fits the viewport again, and tells the frontend and the player if that changed it.
    fn update_viewport(&mut self, player: &mut Player, runtime: &mut Runtime<'_>) {
        #[cfg(feature = "profiler")]
        profiling::scope!("Ruffle::update_viewport");

        // RetroArch 1.22.2 logs every question that it doesn't know.
        if self.display != Display::Unsupported {
            self.display = Display::ask(&mut runtime.environment());
        }

        let viewport = self.fit_viewport();
        let geometry = viewport.geometry();
        if let Some(av_info) = &mut self.av_info
            && av_info.geometry != geometry
        {
            av_info.geometry = geometry;
            if !runtime.set_geometry(geometry) {
                warn!("RETRO_ENVIRONMENT_SET_GEOMETRY failed");
            }
        }

        if viewport != self.viewport {
            self.viewport = viewport;
            player.set_viewport_dimensions(ViewportDimensions {
                width: viewport.pixels.width,
                height: viewport.pixels.height,
                scale_factor: viewport.scale(),
            });
            info!("Drawing at {:?} (display: {:?})", viewport.pixels, self.display);
        }
    }

    fn handle_input(&mut self, player: &mut Player, runtime: &Runtime<'_>) {
        #[cfg(feature = "profiler")]
        profiling::scope!("Ruffle::handle_input");

        let new_mouse_state = self.mouse_state.next_state(self.viewport.points, runtime);

        // A frontend may report keys as late as the first input query after a poll.
        // The player gets them in this frame, before what the mouse did.
        runtime.dispatch_keyboard_events(self);

        ui_backend(player).handle_mouse(&self.mouse_state, &new_mouse_state);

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

        self.mouse_state = new_mouse_state;

        while let Some(event) = self.queued_events.pop_front() {
            self.handle_event(player, event);
        }
    }

    /// Gives an event to the movie, or to the context menu if there's one open.
    fn handle_event(&self, player: &mut Player, event: PlayerEvent) {
        if let Some(menu) = ui_backend(player).menu() {
            match event {
                // The movie may have seen the key go down before the menu opened.
                PlayerEvent::KeyUp { .. } => {}
                PlayerEvent::KeyDown { key } if key.logical_key == LogicalKey::Named(NamedKey::Escape) => {
                    self.close_menu(player);
                    return;
                }
                // Moves the menu here, or gives the movie a click that it does handle.
                PlayerEvent::MouseDown {
                    x,
                    y,
                    button: MouseButton::Right,
                    ..
                } if !menu.contains(x, y) => self.close_menu(player),
                PlayerEvent::MouseUp {
                    button: MouseButton::Right,
                    ..
                } => {
                    menu.release.get_or_insert(event);
                    return;
                }
                // egui hears of the mouse's other events by itself.
                _ => return,
            }
        }

        let opens_menu = self.config.context_menu
            && matches!(
                event,
                PlayerEvent::MouseDown {
                    button: MouseButton::Right,
                    ..
                }
            );
        let handled = self.send_event(player, event);

        if opens_menu && !handled {
            let items = player.prepare_context_menu();
            ui_backend(player).open_menu(items, self.mouse_state.position);
        }
    }

    /// Closes the context menu, and tells the movie what it missed of the mouse.
    fn close_menu(&self, player: &mut Player) {
        let Some(menu) = ui_backend(player).close_menu() else {
            return;
        };

        if let Some(release) = menu.release {
            self.send_event(player, release);
        }
        self.send_event(
            player,
            PlayerEvent::MouseMove {
                x: self.mouse_state.position.x as f64,
                y: self.mouse_state.position.y as f64,
            },
        );
    }

    /// Gives an event to the movie, which has the mouse in pixels instead of points.
    fn send_event(&self, player: &mut Player, mut event: PlayerEvent) -> bool {
        if let PlayerEvent::MouseMove { x, y }
        | PlayerEvent::MouseDown { x, y, .. }
        | PlayerEvent::MouseUp { x, y, .. } = &mut event
        {
            *x *= self.viewport.scale();
            *y *= self.viewport.scale();
        }
        player.handle_event(event)
    }

    /// If the user closed the context menu in this frame, does what they picked from it.
    fn finish_menu(&self, player: &mut Player, env: &mut Environment<'_>) {
        let Some(closed) = ui_backend(player).menu().and_then(|menu| menu.closed) else {
            return;
        };
        self.close_menu(player);

        let Closed::Picked(index) = closed else {
            return;
        };
        let old_quality = player.quality();
        player.run_context_menu_callback(index);

        // The only one of the menu's settings that's also a core option.
        let quality = player.quality();
        if quality != old_quality && !env.set_variable("ruffle_quality", Some(&quality.to_string())) {
            warn!("RETRO_ENVIRONMENT_SET_VARIABLE failed");
        }
    }

    fn render_graphics(&self, player: &mut Player, frame_time: Duration, runtime: &Runtime<'_>) {
        let ui = ui_backend(player).run(frame_time, self.viewport.points, self.viewport.scale() as f32);
        (player.renderer_mut() as &mut dyn Any)
            .downcast_mut::<RetroRenderBackend>()
            .expect("Unexpected RenderBackend implementation")
            .begin_frame(ui, runtime);

        #[cfg(feature = "profiler")]
        profiling::scope!("Player::render");
        player.render(); // Even if no movie frame ran, as the cursor may have moved.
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
}

/// Shows an error that ends the game.
fn notify_error(env: &mut Environment<'_>, text: &str) {
    let message_sent = env.set_message_ext(
        ExtendedMessage::new(text)
            .with_duration_millis(ERROR_DURATION)
            .with_priority(ERROR_PRIORITY)
            .with_level(LogLevel::Error)
            .with_target(MessageTarget::All),
    );

    if !message_sent {
        error!("{text}");
        error!("Additionally, RETRO_ENVIRONMENT_SET_MESSAGE_EXT failed");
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
