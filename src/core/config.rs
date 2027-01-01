use crate::options::{AspectRatio, FileAccessPolicy, Resolution, WebBrowserAccess};
use ruffle_core::config::Letterbox;
use ruffle_core::{LoadBehavior, PlayerRuntime, StageAlign, StageScaleMode};
use ruffle_render::quality::StageQuality;
use std::time::Duration;

pub struct Config {
    pub(crate) resolution: Resolution,
    pub(crate) aspect_ratio: AspectRatio,
    /// `None` leaves it to the movie.
    pub(crate) scale_mode: Option<StageScaleMode>,
    /// `None` leaves it to the movie.
    pub(crate) align: Option<StageAlign>,
    pub(crate) letterbox: Letterbox,
    pub(crate) max_execution_duration: Duration,
    pub(crate) load_behavior: LoadBehavior,
    pub(crate) file_access_policy: FileAccessPolicy,
    pub(crate) web_browser_access: WebBrowserAccess,
    pub(crate) spoofed_url: Option<String>,
    pub(crate) sample_rate: u32,
    pub(crate) quality: StageQuality,
    pub(crate) context_menu: bool,
    pub(crate) player_version: u8,
    pub(crate) player_runtime: PlayerRuntime,
}

impl Config {
    pub fn new() -> Self {
        Self {
            resolution: defaults::RESOLUTION,
            aspect_ratio: defaults::ASPECT_RATIO,
            scale_mode: None,
            align: None,
            letterbox: defaults::LETTERBOX,
            max_execution_duration: defaults::MAX_EXECUTION_DURATION,
            load_behavior: defaults::LOAD_BEHAVIOR,
            file_access_policy: defaults::FILE_ACCESS_POLICY,
            web_browser_access: defaults::WEB_BROWSER_ACCESS,
            spoofed_url: None,
            sample_rate: defaults::SAMPLE_RATE,
            quality: defaults::QUALITY,
            context_menu: defaults::CONTEXT_MENU,
            player_version: defaults::PLAYER_VERSION,
            player_runtime: defaults::PLAYER_RUNTIME,
        }
    }
}

pub mod defaults {
    use crate::options::{AspectRatio, FileAccessPolicy, Renderer, Resolution, WebBrowserAccess};
    use ruffle_core::config::Letterbox;
    use ruffle_core::{LoadBehavior, PlayerRuntime};
    use ruffle_render::quality::StageQuality;
    use std::time::Duration;

    pub const RESOLUTION: Resolution = Resolution::Display;
    pub const ASPECT_RATIO: AspectRatio = AspectRatio::Movie;
    pub const LETTERBOX: Letterbox = Letterbox::Fullscreen;
    pub const MAX_EXECUTION_DURATION: Duration = Duration::from_secs(15);
    pub const QUALITY: StageQuality = StageQuality::High;
    pub const RENDERER: Renderer = Renderer::Auto;
    pub const CONTEXT_MENU: bool = true;
    pub const PLAYER_VERSION: u8 = 32;
    pub const PLAYER_RUNTIME: PlayerRuntime = PlayerRuntime::FlashPlayer;
    pub const LOAD_BEHAVIOR: LoadBehavior = LoadBehavior::Streaming;
    pub const FILE_ACCESS_POLICY: FileAccessPolicy = FileAccessPolicy::Never;
    pub const WEB_BROWSER_ACCESS: WebBrowserAccess = WebBrowserAccess::Ignore;
    pub const SAMPLE_RATE: u32 = 44100;
}
