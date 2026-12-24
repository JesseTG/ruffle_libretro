use std::cell::Cell;
use std::sync::{Arc, Mutex};

use ruffle_core::{Player, PlayerBuilder};

#[expect(clippy::large_enum_variant, reason = "there's only one, so boxing saves nothing")]
pub enum PlayerState {
    Uninitialized,
    Pending(Cell<PlayerBuilder>),
    Active(Arc<Mutex<Player>>),
    Exiting,
}
