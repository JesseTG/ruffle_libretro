//! Sends the `log` crate's records to the frontend.

use std::sync::{Once, PoisonError, RwLock};

use env_logger::filter::{Builder as FilterBuilder, Filter};
use libretro::Logger;
use log::{Level, LevelFilter, Log, Metadata, Record};

/// Where the records go. A `Logger` without a frontend writes to stderr.
static FRONTEND: RwLock<Option<Logger>> = RwLock::new(None);

struct RetroLogger {
    filter: Filter,
}

impl RetroLogger {
    /// Keeps the records that the `RUST_LOG` environment variable asks for, in `env_logger`'s syntax.
    /// If unset, keeps all internal Debug (or higher) logs and all third-party Info (or higher) logs
    fn new() -> Self {
        let mut builder = FilterBuilder::new();

        match std::env::var("RUST_LOG") {
            Ok(directives) if !directives.trim().is_empty() => builder.parse(&directives),
            _ => builder
                .filter(None, LevelFilter::Info)
                .filter(Some("ruffle_libretro"), LevelFilter::Debug),
        };

        Self {
            filter: builder.build(),
        }
    }
}

impl Log for RetroLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        self.filter.enabled(metadata)
    }

    fn log(&self, record: &Record) {
        if !self.filter.matches(record) {
            return;
        }

        let target = if !record.target().is_empty() {
            record.target()
        } else {
            record.module_path().unwrap_or_default()
        };

        let message = format!("[{target}] {}", record.args());
        let logger = FRONTEND
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .unwrap_or_default();

        match record.level() {
            Level::Error => logger.error(message),
            Level::Warn => logger.warn(message),
            Level::Info => logger.info(message),
            Level::Debug | Level::Trace => logger.debug(message),
        }
    }

    fn flush(&self) {
        // Do nothing
    }
}

/// Sends the `log` crate's records to `logger` from now on.
pub fn install(logger: Logger) {
    *FRONTEND.write().unwrap_or_else(PoisonError::into_inner) = Some(logger);

    static REGISTERED: Once = Once::new();
    REGISTERED.call_once(|| {
        let logger = RetroLogger::new();
        log::set_max_level(logger.filter.filter());

        // Fails if the process has a logger already, which then keeps the records.
        let _ = log::set_boxed_logger(Box::new(logger));
    });
}
