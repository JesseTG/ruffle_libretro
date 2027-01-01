use euclid::{Point2D, Size2D, Vector2D};
use ruffle_core::ContextMenuItem;
use ruffle_core::backend::ui::{
    DialogResultFuture, FileFilter, FontDefinition, FullscreenError, LanguageIdentifier, MouseCursor,
    MultiDialogResultFuture, UiBackend,
};
use ruffle_core::events::MouseButton;
use ruffle_core::font::FontQuery;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use url::Url;

pub use self::menu::Closed;

use self::cursor::Cursors;
use self::menu::ContextMenu;
use crate::util::math::Points;
use crate::util::mouse::MouseState;

mod cursor;
mod menu;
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
    menu: Option<ContextMenu>,
}

impl RetroUiBackend {
    pub fn new(messages: UiMessageQueue, language: LanguageIdentifier) -> Self {
        let egui = egui::Context::default();
        // TODO: Fall back to the system's fonts, with `egui_system_font_provider` for instance.
        // egui's own have no Arabic, Chinese, Hebrew, Japanese, Korean, or Thai.
        theme::install(&egui);
        // In a slow movie, a click can take longer than egui allows by default.
        egui.options_mut(|options| options.input_options.max_click_duration = f64::INFINITY);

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
            menu: None,
        }
    }

    /// Tells the UI what the mouse did since the last frame.
    pub fn handle_mouse(&mut self, old: &MouseState, new: &MouseState) {
        let events = &mut self.input.events;
        let position = to_pos2(new.position);

        // The cursor shows up with the mouse's first move or click.
        if new.delta != Vector2D::zero() || new.button != old.button {
            events.push(egui::Event::PointerMoved(position));
        }

        if new.button != old.button {
            for (button, pressed) in [(old.button, false), (new.button, true)] {
                if let Some(button) = button.and_then(to_pointer_button) {
                    events.push(egui::Event::PointerButton {
                        pos: position,
                        button,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
            }
        }

        if let Some(wheel) = new.wheel {
            events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, wheel.lines() as f32),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: egui::Modifiers::NONE,
            });
        }
    }

    /// Opens a context menu at the mouse's `position`, unless `items` is empty.
    pub fn open_menu(&mut self, items: Vec<ContextMenuItem>, position: Point2D<i16, Points>) {
        if !items.is_empty() {
            self.menu = Some(ContextMenu::new(&self.egui, items, to_pos2(position)));
        }
    }

    /// The context menu that's open, if any.
    pub fn menu(&mut self) -> Option<&mut ContextMenu> {
        self.menu.as_mut()
    }

    pub fn close_menu(&mut self) -> Option<ContextMenu> {
        self.menu.take()
    }

    /// Runs the UI for a frame that took this long, over a stage of this size.
    pub fn run(&mut self, frame_time: Duration, stage: Size2D<u32, Points>, pixels_per_point: f32) -> UiOutput {
        #[cfg(feature = "profiler")]
        profiling::scope!("RetroUiBackend::run");

        self.time += frame_time;
        self.input.time = Some(self.time.as_secs_f64());
        self.input.predicted_dt = frame_time.as_secs_f32();

        let size = egui::vec2(stage.width as f32, stage.height as f32);
        self.input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size));
        let viewport = self.input.viewports.entry(self.input.viewport_id).or_default();
        viewport.native_pixels_per_point = Some(pixels_per_point);

        let Self {
            egui,
            input,
            cursors,
            cursor,
            cursor_visible,
            menu,
            ..
        } = self;
        let egui::FullOutput {
            textures_delta,
            shapes,
            pixels_per_point,
            ..
        } = egui.run_ui(input.take(), |ui| {
            // The rest of the UI goes here. egui may run it twice per frame.
            if let Some(menu) = menu.as_mut().filter(|menu| menu.closed.is_none()) {
                menu.show(ui.ctx());
                cursors.paint(ui.ctx(), MouseCursor::Arrow);
            } else if *cursor_visible {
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

fn to_pos2(position: Point2D<i16, Points>) -> egui::Pos2 {
    position.to_f32().to_array().into()
}

fn to_pointer_button(button: MouseButton) -> Option<egui::PointerButton> {
    match button {
        MouseButton::Left => Some(egui::PointerButton::Primary),
        MouseButton::Right => Some(egui::PointerButton::Secondary),
        MouseButton::Middle => Some(egui::PointerButton::Middle),
        MouseButton::Unknown => None,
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
        Ok(())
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
