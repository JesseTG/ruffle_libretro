use crate::core::Ruffle;

mod backend;
mod util;
mod core;
mod options;

pub mod built_info {
    // The file has been placed there by the build script.
    include!(concat!(env!("OUT_DIR"), "/built.rs"));
}

libretro::export_core!(Ruffle::new());

