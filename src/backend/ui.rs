use arboard::Clipboard;
use log::error;
use ruffle_core::backend::ui::{FullscreenError, MouseCursor, UiBackend};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

const UNSUPPORTED_CONTENT_MESSAGE: &str = "\
This content requires ActionScript 3, which Ruffle doesn't support yet.
Interactivity will be missing or limited.";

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

pub struct RetroUiBackend {
    clipboard: Clipboard,
    cursor_visible: bool,
    cursor: MouseCursor,
    messages: UiMessageQueue,
}

impl RetroUiBackend {
    pub fn new(messages: UiMessageQueue) -> Self {
        Self {
            clipboard: Clipboard::new().unwrap(),
            cursor_visible: true,
            cursor: MouseCursor::Arrow,
            messages,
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
        todo!()
    }

    fn set_clipboard_content(&mut self, content: String) {
        if let Err(error) = self.clipboard.set_text(content) {
            error!("[ruffle] Failed to set clipboard content: {error}");
        }
    }

    fn set_fullscreen(&mut self, _is_full: bool) -> Result<(), FullscreenError> {
        todo!()
    }

    fn display_unsupported_message(&self) {
        self.queue_message(UNSUPPORTED_CONTENT_MESSAGE, 3000, log::Level::Warn);
    }

    fn display_root_movie_download_failed_message(&self) {
        self.queue_message(DOWNLOAD_FAILED_MESSAGE, 3000, log::Level::Warn);
    }

    fn message(&self, message: &str) {
        self.queue_message(message, 1000, log::Level::Info);
    }

    fn open_virtual_keyboard(&self) {
        todo!("Open RetroArch's virtual keyboard");
    }

    fn language(&self) -> &ruffle_core::backend::ui::LanguageIdentifier {
        todo!()
    }
}
