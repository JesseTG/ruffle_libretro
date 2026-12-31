use crate::options::{FileAccessPolicy, WebBrowserAccess};
use ruffle_core::LoadBehavior;
use ruffle_core::config::Letterbox;
use ruffle_render::quality::StageQuality;
use std::time::Duration;

pub struct Config {
    pub(crate) autoplay: bool,
    pub(crate) letterbox: Letterbox,
    pub(crate) max_execution_duration: Duration,
    pub(crate) load_behavior: LoadBehavior,
    pub(crate) file_access_policy: FileAccessPolicy,
    pub(crate) web_browser_access: WebBrowserAccess,
    pub(crate) spoofed_url: Option<String>,
    pub(crate) sample_rate: u32,
    pub(crate) quality: StageQuality,
    pub(crate) context_menu: bool,
}

impl Config {
    pub fn new() -> Self {
        Self {
            autoplay: defaults::AUTOPLAY,
            letterbox: defaults::LETTERBOX,
            max_execution_duration: defaults::MAX_EXECUTION_DURATION,
            load_behavior: defaults::LOAD_BEHAVIOR,
            file_access_policy: defaults::FILE_ACCESS_POLICY,
            web_browser_access: defaults::WEB_BROWSER_ACCESS,
            spoofed_url: None,
            sample_rate: defaults::SAMPLE_RATE,
            quality: defaults::QUALITY,
            context_menu: defaults::CONTEXT_MENU,
        }
    }
}

pub mod defaults {
    use crate::options::{FileAccessPolicy, WebBrowserAccess};
    use ruffle_core::LoadBehavior;
    use ruffle_core::config::Letterbox;
    use ruffle_render::quality::StageQuality;
    use std::time::Duration;

    pub const AUTOPLAY: bool = true;
    pub const LETTERBOX: Letterbox = Letterbox::Fullscreen;
    pub const MAX_EXECUTION_DURATION: Duration = Duration::from_secs(15);
    pub const QUALITY: StageQuality = StageQuality::High;
    pub const CONTEXT_MENU: bool = true;
    pub const LOAD_BEHAVIOR: LoadBehavior = LoadBehavior::Streaming;
    pub const FILE_ACCESS_POLICY: FileAccessPolicy = FileAccessPolicy::Never;
    pub const WEB_BROWSER_ACCESS: WebBrowserAccess = WebBrowserAccess::Ignore;
    pub const SAMPLE_RATE: u32 = 44100;
}
