//! Console logger implementation with ANSI color prefixes and severity filtering.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/logging/src/console_logger.ts`.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use super::logger::{LogLevel, Logger};

const RESET: &str = "\x1b[0m";
const RED: &str = "\x1b[31m";
const YELLOW: &str = "\x1b[33m";
const BLUE: &str = "\x1b[36m";

/// ANSI-colored `Debug:` prefix matching Angular's `DEBUG`.
pub const DEBUG: &str = "\x1b[36mDebug:\x1b[0m";
/// ANSI-colored `Warning:` prefix matching Angular's `WARN`.
pub const WARN: &str = "\x1b[33mWarning:\x1b[0m";
/// ANSI-colored `Error:` prefix matching Angular's `ERROR`.
pub const ERROR: &str = "\x1b[31mError:\x1b[0m";

const _: () = {
    let _ = (RESET, RED, YELLOW, BLUE);
};

/// Output sink used by [`ConsoleLogger`] (defaults to standard `stdout`/`stderr`, customizable in tests).
pub trait ConsoleSink: Send + Sync {
    fn write_debug(&self, line: &str);
    fn write_info(&self, line: &str);
    fn write_warn(&self, line: &str);
    fn write_error(&self, line: &str);

    fn debug_args(&self, args: &[&str]) {
        self.write_debug(&args.join(" "));
    }

    fn info_args(&self, args: &[&str]) {
        self.write_info(&args.join(" "));
    }

    fn warn_args(&self, args: &[&str]) {
        self.write_warn(&args.join(" "));
    }

    fn error_args(&self, args: &[&str]) {
        self.write_error(&args.join(" "));
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct StdioSink;

impl ConsoleSink for StdioSink {
    fn write_debug(&self, line: &str) {
        println!("{line}");
    }

    fn write_info(&self, line: &str) {
        println!("{line}");
    }

    fn write_warn(&self, line: &str) {
        eprintln!("{line}");
    }

    fn write_error(&self, line: &str) {
        eprintln!("{line}");
    }
}

/// Logger writing directly to the console, filtering messages below `level`.
///
/// Mirrors Angular's `ConsoleLogger`.
pub struct ConsoleLogger {
    level: AtomicU8,
    sink: Arc<dyn ConsoleSink>,
}

impl ConsoleLogger {
    pub fn new(level: LogLevel) -> Self {
        Self {
            level: AtomicU8::new(level as u8),
            sink: Arc::new(StdioSink),
        }
    }

    pub fn with_sink(level: LogLevel, sink: Arc<dyn ConsoleSink>) -> Self {
        Self {
            level: AtomicU8::new(level as u8),
            sink,
        }
    }
}

fn prepend_prefix<'a>(prefix: &'a str, args: &[&'a str]) -> Vec<&'a str> {
    let mut out = Vec::with_capacity(1 + args.len());
    out.push(prefix);
    out.extend_from_slice(args);
    out
}

impl Logger for ConsoleLogger {
    fn level(&self) -> LogLevel {
        LogLevel::from_u8(self.level.load(Ordering::Relaxed))
    }

    fn set_level(&self, level: LogLevel) {
        self.level.store(level as u8, Ordering::Relaxed);
    }

    fn debug(&self, args: &[&str]) {
        if self.level() <= LogLevel::Debug {
            let full = prepend_prefix(DEBUG, args);
            self.sink.debug_args(&full);
        }
    }

    fn info(&self, args: &[&str]) {
        if self.level() <= LogLevel::Info {
            self.sink.info_args(args);
        }
    }

    fn warn(&self, args: &[&str]) {
        if self.level() <= LogLevel::Warn {
            let full = prepend_prefix(WARN, args);
            self.sink.warn_args(&full);
        }
    }

    fn error(&self, args: &[&str]) {
        if self.level() <= LogLevel::Error {
            let full = prepend_prefix(ERROR, args);
            self.sink.error_args(&full);
        }
    }
}
