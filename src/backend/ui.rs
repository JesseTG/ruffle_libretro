use euclid::Point2D;
use ruffle_core::backend::ui::{
    DialogResultFuture, FileFilter, FontDefinition, FullscreenError, LanguageIdentifier, MouseCursor,
    MultiDialogResultFuture, UiBackend,
};
use ruffle_core::font::FontQuery;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use url::Url;

use self::cursor::Cursors;
use crate::util::math::Pixels;

mod cursor;
mod theme;

const DOWNLOAD_FAILED_MESSAGE: &str = "Ruffle failed to open or download this file.";

/// A message for the frontend to show.
#[derive(Clone, Debug)]
pub struct UiMessage {
    pub text: String,
    /// In milliseconds.
    pub duration: u32,
    pub level: log::Level,
}

/// The messages that the core has yet to give the frontend.
///
/// `libretro-core` lends the environment callback to the core, one frontend call at a time,
/// so the player's backend has to leave its messages here.
pub type UiMessageQueue = Arc<Mutex<VecDeque<UiMessage>>>;

/// What the UI looks like in one frame, for a renderer to draw over the movie.
pub struct UiOutput {
    /// The textures that egui made, changed or dropped.
    /// A renderer has to take them all in, even if it draws nothing. Debug builds panic otherwise.
    pub textures: egui::TexturesDelta,
    pub primitives: Vec<egui::ClippedPrimitive>,
    pub pixels_per_point: f32,
}

pub struct RetroUiBackend {
    /// What the movie copied last. It stays in the core.
    // TODO: Use the system's clipboard once libretro has an interface for it.
    clipboard: String,
    cursor_visible: bool,
    cursor: MouseCursor,
    messages: UiMessageQueue,
    /// What the frontend's language was when it loaded or reset the game.
    language: LanguageIdentifier,
    egui: egui::Context,
    /// What egui hears of in its next frame.
    input: egui::RawInput,
    /// How long the UI has run for.
    time: Duration,
    cursors: Cursors,
}

impl RetroUiBackend {
    pub fn new(messages: UiMessageQueue, language: LanguageIdentifier) -> Self {
        let egui = egui::Context::default();
        // TODO: Fall back to the system's fonts, with `egui_system_font_provider` for instance.
        // egui's own have no Arabic, Chinese, Hebrew, Japanese, Korean, or Thai.
        theme::install(&egui);

        let cursors = Cursors::load(&egui);

        Self {
            clipboard: String::new(),
            cursor_visible: true,
            cursor: MouseCursor::Arrow,
            messages,
            language,
            egui,
            input: egui::RawInput::default(),
            time: Duration::ZERO,
            cursors,
        }
    }

    /// Tells the UI where the mouse is, in pixels from the stage's top left corner.
    pub fn move_pointer(&mut self, position: Point2D<i16, Pixels>) {
        let position = egui::Pos2::from(position.to_f32().to_array());
        self.input.events.push(egui::Event::PointerMoved(position));
    }

    /// Runs the UI for a frame that took this long, on a stage of this many pixels.
    pub fn run(&mut self, frame_time: Duration, width: u32, height: u32) -> UiOutput {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroUiBackend::run");

        self.time += frame_time;
        self.input.time = Some(self.time.as_secs_f64());
        self.input.predicted_dt = frame_time.as_secs_f32();

        let size = egui::vec2(width as f32, height as f32);
        self.input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size));

        let Self {
            egui,
            input,
            cursors,
            cursor,
            cursor_visible,
            ..
        } = self;
        let egui::FullOutput {
            textures_delta,
            shapes,
            pixels_per_point,
            ..
        } = egui.run_ui(input.take(), |ui| {
            // The rest of the UI goes here.
            if *cursor_visible {
                cursors.paint(ui.ctx(), *cursor);
            }
        });

        UiOutput {
            textures: textures_delta,
            primitives: egui.tessellate(shapes, pixels_per_point),
            pixels_per_point,
        }
    }

    fn queue_message(&self, text: &str, duration: u32, level: log::Level) {
        let mut messages = self.messages.lock().unwrap_or_else(PoisonError::into_inner);

        messages.push_back(UiMessage {
            text: text.to_string(),
            duration,
            level,
        });
    }
}

impl UiBackend for RetroUiBackend {
    fn mouse_visible(&self) -> bool {
        self.cursor_visible
    }

    fn set_mouse_visible(&mut self, visible: bool) {
        self.cursor_visible = visible;
    }

    fn set_mouse_cursor(&mut self, cursor: MouseCursor) {
        self.cursor = cursor;
    }

    fn clipboard_content(&mut self) -> String {
        self.clipboard.clone()
    }

    fn set_clipboard_content(&mut self, content: String) {
        self.clipboard = content;
    }

    fn set_fullscreen(&mut self, _is_full: bool) -> Result<(), FullscreenError> {
        todo!()
    }

    fn display_root_movie_download_failed_message(&self, _invalid_swf: bool, _fetched_error: String) {
        self.queue_message(DOWNLOAD_FAILED_MESSAGE, 3000, log::Level::Warn);
    }

    fn message(&self, message: &str) {
        self.queue_message(message, 1000, log::Level::Info);
    }

    // libretro doesn't let a core open the frontend's on-screen keyboard.
    fn open_virtual_keyboard(&self) {}

    fn close_virtual_keyboard(&self) {}

    fn language(&self) -> LanguageIdentifier {
        self.language.clone()
    }

    fn display_unsupported_video(&self, url: Url) {
        self.queue_message(&format!("Ruffle can't play this video: {url}"), 3000, log::Level::Warn);
    }

    // The default_font feature's embedded font covers device text.
    fn load_device_font(&self, _query: &FontQuery, _register: &mut dyn FnMut(FontDefinition)) {}

    fn sort_device_fonts(&self, _query: &FontQuery, _register: &mut dyn FnMut(FontDefinition)) -> Vec<FontQuery> {
        Vec::new()
    }

    fn display_file_open_dialog(&mut self, _filters: Vec<FileFilter>) -> Option<DialogResultFuture> {
        todo!("File open dialog")
    }

    fn display_file_open_dialog_multiple(&mut self, _filters: Vec<FileFilter>) -> Option<MultiDialogResultFuture> {
        todo!("Multi-file open dialog")
    }

    fn display_file_save_dialog(&mut self, _file_name: String, _title: String) -> Option<DialogResultFuture> {
        todo!("File save dialog")
    }

    fn close_file_dialog(&mut self) {
        todo!("Close file dialog")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_keeps_what_the_movie_copied() {
        let mut ui = RetroUiBackend::new(UiMessageQueue::default(), LanguageIdentifier::default());
        assert!(!ui.clipboard_available());

        ui.set_clipboard_content("text".to_string());

        assert!(ui.clipboard_available());
        assert_eq!(ui.clipboard_content(), "text");
    }
}
