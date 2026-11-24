//! Core `Logger` trait and `LogLevel` severity enum.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/logging/src/logger.ts`.

use std::sync::Arc;

/// Severity level for [`Logger`] messages.
///
/// Mirrors Angular's `LogLevel` (`debug = 0`, `info = 1`, `warn = 2`, `error = 3`).
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LogLevel {
    Debug = 0,
    #[default]
    Info = 1,
    Warn = 2,
    Error = 3,
}

impl LogLevel {
    pub const fn from_u8(val: u8) -> Self {
        match val {
            0 => Self::Debug,
            1 => Self::Info,
            2 => Self::Warn,
            _ => Self::Error,
        }
    }
}

/// Logging abstraction for `ngrs_ngtsc`.
///
/// Mirrors Angular's `Logger` interface.
pub trait Logger: Send + Sync {
    fn level(&self) -> LogLevel;
    fn set_level(&self, level: LogLevel);

    fn debug(&self, args: &[&str]);
    fn info(&self, args: &[&str]);
    fn warn(&self, args: &[&str]);
    fn error(&self, args: &[&str]);

    fn debug_msg(&self, message: &str) {
        self.debug(&[message]);
    }

    fn info_msg(&self, message: &str) {
        self.info(&[message]);
    }

    fn warn_msg(&self, message: &str) {
        self.warn(&[message]);
    }

    fn error_msg(&self, message: &str) {
        self.error(&[message]);
    }
}

impl<T: Logger + ?Sized> Logger for &T {
    fn level(&self) -> LogLevel {
        (**self).level()
    }

    fn set_level(&self, level: LogLevel) {
        (**self).set_level(level);
    }

    fn debug(&self, args: &[&str]) {
        (**self).debug(args);
    }

    fn info(&self, args: &[&str]) {
        (**self).info(args);
    }

    fn warn(&self, args: &[&str]) {
        (**self).warn(args);
    }

    fn error(&self, args: &[&str]) {
        (**self).error(args);
    }
}

impl<T: Logger + ?Sized> Logger for Box<T> {
    fn level(&self) -> LogLevel {
        (**self).level()
    }

    fn set_level(&self, level: LogLevel) {
        (**self).set_level(level);
    }

    fn debug(&self, args: &[&str]) {
        (**self).debug(args);
    }

    fn info(&self, args: &[&str]) {
        (**self).info(args);
    }

    fn warn(&self, args: &[&str]) {
        (**self).warn(args);
    }

    fn error(&self, args: &[&str]) {
        (**self).error(args);
    }
}

impl<T: Logger + ?Sized> Logger for Arc<T> {
    fn level(&self) -> LogLevel {
        (**self).level()
    }

    fn set_level(&self, level: LogLevel) {
        (**self).set_level(level);
    }

    fn debug(&self, args: &[&str]) {
        (**self).debug(args);
    }

    fn info(&self, args: &[&str]) {
        (**self).info(args);
    }

    fn warn(&self, args: &[&str]) {
        (**self).warn(args);
    }

    fn error(&self, args: &[&str]) {
        (**self).error(args);
    }
}
