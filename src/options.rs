use libretro::{CoreOptionCategory, CoreOptionDefinition, CoreOptionValue, CoreOptions};
use ruffle_core::NEWEST_PLAYER_VERSION;

/// The graphics API that the core asks the frontend for first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Renderer {
    /// Whichever the frontend prefers.
    Auto,
    Vulkan,
    /// Or OpenGL ES, on a frontend that has that instead.
    OpenGl,
}

pub enum FileAccessPolicy {
    Never,
    Notify,
    Always,
}

pub enum WebBrowserAccess {
    Ignore,
    Notify,
    OpenInBrowser,
}

fn labeled(value: &str, label: &str) -> CoreOptionValue {
    CoreOptionValue::new(value).with_label(label)
}

/// The core options the frontend shows.
///
/// The third argument of `CoreOptionDefinition::new` is the default value.
pub fn core_options() -> CoreOptions {
    CoreOptions::new([
        CoreOptionDefinition::new("ruffle_letterbox", "Video > Letterbox", "fullscreen")
            .with_categorized_description("Letterbox")
            .with_info(
                "Controls whether the content is letterboxed or pillarboxed when the player's aspect ratio does not match the movie's aspect ratio.\n\
                 When letterboxed, black bars will be rendered around the exterior margins of the content.",
            )
            .with_category("video_settings")
            .with_values([
                labeled("off", "Off"),
                labeled("fullscreen", "Fullscreen Only"),
                labeled("on", "Always"),
            ]),
        CoreOptionDefinition::new("ruffle_max_execution_duration", "Content > Max Execution Duration", "15")
            .with_categorized_description("Max Execution Duration")
            .with_info("Sets the maximum execution time of ActionScript code, in seconds.")
            .with_category("content_settings")
            .with_values([
                labeled("10", "10 seconds"),
                labeled("15", "15 seconds"),
                labeled("30", "30 seconds"),
                labeled("45", "45 seconds"),
                labeled("60", "60 seconds"),
                labeled("120", "120 seconds"),
                labeled("18446744073709551616", "No Limit"),
            ]),
        // The values are the names that `StageQuality` parses and prints.
        CoreOptionDefinition::new("ruffle_quality", "Video > Quality", "high")
            .with_categorized_description("Quality")
            .with_info("Sets how smooth edges and scaled bitmaps look. Higher values need a faster GPU. The movie and its context menu can change this.")
            .with_category("video_settings")
            .with_values([
                labeled("low", "Low"),
                labeled("medium", "Medium"),
                labeled("high", "High"),
                labeled("best", "Best"),
                labeled("8x8", "8x8"),
                labeled("8x8linear", "8x8 Linear"),
                labeled("16x16", "16x16"),
                labeled("16x16linear", "16x16 Linear"),
            ]),
        CoreOptionDefinition::new("ruffle_renderer", "Video > Renderer", "auto")
            .with_categorized_description("Renderer")
            .with_info(
                "The graphics API that Ruffle renders with. Auto uses the frontend's own if it can, then Vulkan, then OpenGL. If the one you pick isn't available, Ruffle uses the other. Takes effect the next time the game is loaded.",
            )
            .with_category("video_settings")
            .with_values([
                labeled("auto", "Auto"),
                labeled("vulkan", "Vulkan"),
                labeled("opengl", "OpenGL"),
            ]),
        CoreOptionDefinition::new("ruffle_context_menu", "Content > Context Menu", "enabled")
            .with_categorized_description("Context Menu")
            .with_info("A right click opens a menu, unless the movie handles the click itself.")
            .with_category("content_settings")
            .with_values([CoreOptionValue::new("enabled"), CoreOptionValue::new("disabled")]),
        CoreOptionDefinition::new("ruffle_file_access_policy", "Content > file:// Protocol Policy", "never")
            .with_categorized_description("file:// Protocol Policy")
            .with_info(
                "Decide what to do if the movie requests a file on the local file system with file:// URLs. Make sure you trust this movie!",
            )
            .with_category("content_settings")
            .with_values([
                labeled("never", "Never"),
                labeled("notify", "Notify of Access"),
                labeled("always", "Always"),
            ]),
        CoreOptionDefinition::new("ruffle_web_browser_access", "Content > Web Browser Access", "off")
            .with_categorized_description("Web Browser Access")
            .with_info("Decide what to do if the movie navigates the browser to a URL.")
            .with_category("content_settings")
            .with_values([
                labeled("off", "Off"),
                labeled("off-notify", "Off (but Notify)"),
                labeled("external", "External Window"),
            ]),
        CoreOptionDefinition::new("ruffle_spoofed_url", "Content > Spoofed URL", "none")
            .with_categorized_description("Spoofed URL")
            .with_info("TODO")
            .with_category("content_settings")
            .with_values([
                CoreOptionValue::new("none"),
                labeled("http_localhost", "http://localhost"),
                labeled("https_localhost", "https://localhost"),
                labeled("https_localhost", "https://localhost"),
                labeled("file_path", "Movie path (via file://)"),
            ]),
        CoreOptionDefinition::new("ruffle_load_behavior", "Content > Load Behavior", "streaming")
            .with_categorized_description("Load Behavior")
            .with_info("Configures how the root movie should be loaded.")
            .with_categorized_info("Configures how the root movie should be loaded.")
            .with_category("content_settings")
            .with_values([
                CoreOptionValue::new("streaming"),
                CoreOptionValue::new("blocking"),
                CoreOptionValue::new("delayed"),
            ]),
        CoreOptionDefinition::new("ruffle_player_version", "Content > Player Version", "32")
            .with_categorized_description("Player Version")
            .with_info(
                "The Flash Player version the movie thinks it runs on. Some movies demand a certain one. If unsure, leave at 32. Takes effect on restart.",
            )
            .with_category("content_settings")
            .with_values((1..=NEWEST_PLAYER_VERSION).map(|version| CoreOptionValue::new(version.to_string()))),
        // The values are the names that `PlayerRuntime` parses and prints.
        CoreOptionDefinition::new("ruffle_player_runtime", "Content > Player Runtime", "flash_player")
            .with_categorized_description("Player Runtime")
            .with_info(
                "Adobe AIR is for movies packaged as desktop or mobile apps. If unsure, leave on Flash Player. Takes effect on restart.",
            )
            .with_category("content_settings")
            .with_values([labeled("flash_player", "Flash Player"), labeled("air", "Adobe AIR")]),
        CoreOptionDefinition::new("ruffle_audio_sample_rate", "Audio > Sample Rate", "44100")
            .with_categorized_description("Sample Rate")
            .with_info("Configures how the root movie should be loaded.")
            .with_categorized_info("Configures how the root movie should be loaded.")
            .with_category("audio_settings")
            .with_values([CoreOptionValue::new("44100"), CoreOptionValue::new("48000")]),
    ])
    .with_categories([
        CoreOptionCategory::new("video_settings", "Video").with_info("Options related to video output."),
        CoreOptionCategory::new("audio_settings", "Audio").with_info("Options related to audio output."),
        CoreOptionCategory::new("content_settings", "Content").with_info("Options related to content."),
    ])
}
