use std::iter;
use std::ops::RangeInclusive;
use std::str::FromStr;

use libretro::{CoreOptionCategory, CoreOptionDefinition, CoreOptionValue, CoreOptions};
use ruffle_core::NEWEST_PLAYER_VERSION;

/// The values of [`Resolution::Times`] that the user can pick.
const SCALES: RangeInclusive<u32> = 1..=8;

/// The graphics API that the core asks the frontend for first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Renderer {
    /// Whichever the frontend prefers.
    Auto,
    Vulkan,
    /// Or OpenGL ES, on a frontend that has that instead.
    OpenGl,
}

/// How many pixels the movie is drawn with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolution {
    /// As many as fit on the display.
    Display,
    /// This many times as many as the movie has, both across and down.
    Times(u32),
}

impl FromStr for Resolution {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, ()> {
        match value.parse() {
            Ok(scale) if SCALES.contains(&scale) => Ok(Self::Times(scale)),
            _ if value == "display" => Ok(Self::Display),
            _ => Err(()),
        }
    }
}

/// The shape of the area that the movie plays in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AspectRatio {
    Movie,
    Display,
    /// Width by height.
    Fixed(u32, u32),
}

impl FromStr for AspectRatio {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, ()> {
        match value {
            "movie" => Ok(Self::Movie),
            "display" => Ok(Self::Display),
            "4:3" => Ok(Self::Fixed(4, 3)),
            "16:10" => Ok(Self::Fixed(16, 10)),
            "16:9" => Ok(Self::Fixed(16, 9)),
            "21:9" => Ok(Self::Fixed(21, 9)),
            _ => Err(()),
        }
    }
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
        CoreOptionDefinition::new("ruffle_resolution", "Video > Resolution", "display")
            .with_categorized_description("Resolution")
            .with_info(
                "How many pixels the movie is drawn with. Match Display makes it as sharp as the display allows, if the frontend can tell the display's size. Otherwise it's the same as 1x, the movie's own size. Lower this if the movie runs slowly.",
            )
            .with_category("video_settings")
            .with_values(
                iter::once(labeled("display", "Match Display"))
                    .chain(SCALES.map(|scale| labeled(&scale.to_string(), &format!("{scale}x")))),
            ),
        CoreOptionDefinition::new("ruffle_aspect_ratio", "Video > Aspect Ratio", "movie")
            .with_categorized_description("Aspect Ratio")
            .with_info(
                "The shape of the area that the movie plays in. If it isn't the movie's own, Scale Mode, Alignment, and Letterbox decide how the movie fills it. Display is the same as Movie if the frontend can't tell the display's size.",
            )
            .with_category("video_settings")
            .with_values([
                labeled("movie", "Movie"),
                labeled("display", "Display"),
                CoreOptionValue::new("4:3"),
                CoreOptionValue::new("16:10"),
                CoreOptionValue::new("16:9"),
                CoreOptionValue::new("21:9"),
            ]),
        // The other values are the names that `StageScaleMode` parses.
        CoreOptionDefinition::new("ruffle_scale_mode", "Video > Scale Mode", "movie")
            .with_categorized_description("Scale Mode")
            .with_info(
                "How the movie fills an area that doesn't have its shape. Show All leaves room around it, No Border cuts off what doesn't fit, Exact Fit stretches it, and No Scale keeps its size. Some movies count on their own choice, so leave it to them if unsure.",
            )
            .with_category("video_settings")
            .with_values([
                labeled("movie", "Movie's Choice"),
                labeled("show_all", "Show All"),
                labeled("no_border", "No Border"),
                labeled("exact_fit", "Exact Fit"),
                labeled("no_scale", "No Scale"),
            ]),
        // The other values are the names that `StageAlign` parses.
        CoreOptionDefinition::new("ruffle_align", "Video > Alignment", "movie")
            .with_categorized_description("Alignment")
            .with_info(
                "Where the movie goes in an area that doesn't have its shape. Letterbox only affects centered movies.",
            )
            .with_category("video_settings")
            .with_values([
                labeled("movie", "Movie's Choice"),
                labeled("center", "Center"),
                labeled("top", "Top"),
                labeled("bottom", "Bottom"),
                labeled("left", "Left"),
                labeled("right", "Right"),
                labeled("top_left", "Top Left"),
                labeled("top_right", "Top Right"),
                labeled("bottom_left", "Bottom Left"),
                labeled("bottom_right", "Bottom Right"),
            ]),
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
