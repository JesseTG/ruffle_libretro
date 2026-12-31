//! What a movie asks of its player with ActionScript's `fscommand`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ruffle_core::external::FsCommandProvider;

pub struct RetroFsCommandProvider {
    /// Set when the movie asks to quit, for `run` to tell the frontend.
    pub quit_requested: Arc<AtomicBool>,
}

impl FsCommandProvider for RetroFsCommandProvider {
    fn on_fs_command(&self, command: &str, _args: &str) -> bool {
        match command {
            "quit" => self.quit_requested.store(true, Ordering::Relaxed),
            _ => return false, // Ruffle logs it.
        }
        true
    }
}
