//! `MockLogger` capturing log calls for unit tests.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/logging/testing/src/mock_logger.ts`.

use std::sync::RwLock;
use std::sync::atomic::{AtomicU8, Ordering};

use super::logger::{LogLevel, Logger};

/// Captured log entries grouped by severity level.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MockLogs {
    pub debug: Vec<Vec<String>>,
    pub info: Vec<Vec<String>>,
    pub warn: Vec<Vec<String>>,
    pub error: Vec<Vec<String>>,
}

/// In-memory [`Logger`] recording every `debug`, `info`, `warn`, and `error` invocation.
///
/// Mirrors Angular's `MockLogger`.
pub struct MockLogger {
    level: AtomicU8,
    logs: RwLock<MockLogs>,
}

impl MockLogger {
    pub fn new() -> Self {
        Self::with_level(LogLevel::Info)
    }

    pub fn with_level(level: LogLevel) -> Self {
        Self {
            level: AtomicU8::new(level as u8),
            logs: RwLock::new(MockLogs::default()),
        }
    }

    /// Returns a cloned snapshot of all recorded log messages.
    pub fn logs(&self) -> MockLogs {
        self.logs
            .read()
            .expect("MockLogger logs lock poisoned")
            .clone()
    }

    /// Clears all recorded log messages.
    pub fn clear(&self) {
        *self.logs.write().expect("MockLogger logs lock poisoned") = MockLogs::default();
    }
}

impl Default for MockLogger {
    fn default() -> Self {
        Self::new()
    }
}

fn to_owned_args(args: &[&str]) -> Vec<String> {
    args.iter().map(|&s| s.to_string()).collect()
}

impl Logger for MockLogger {
    fn level(&self) -> LogLevel {
        LogLevel::from_u8(self.level.load(Ordering::Relaxed))
    }

    fn set_level(&self, level: LogLevel) {
        self.level.store(level as u8, Ordering::Relaxed);
    }

    fn debug(&self, args: &[&str]) {
        self.logs
            .write()
            .expect("MockLogger logs lock poisoned")
            .debug
            .push(to_owned_args(args));
    }

    fn info(&self, args: &[&str]) {
        self.logs
            .write()
            .expect("MockLogger logs lock poisoned")
            .info
            .push(to_owned_args(args));
    }

    fn warn(&self, args: &[&str]) {
        self.logs
            .write()
            .expect("MockLogger logs lock poisoned")
            .warn
            .push(to_owned_args(args));
    }

    fn error(&self, args: &[&str]) {
        self.logs
            .write()
            .expect("MockLogger logs lock poisoned")
            .error
            .push(to_owned_args(args));
    }
}
