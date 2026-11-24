//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/logging/test/console_logger_spec.ts`.

use std::sync::{Arc, Mutex};

use ngrs_ngtsc::logging::{ConsoleLogger, ConsoleSink, DEBUG, ERROR, LogLevel, Logger, WARN};
use pretty_assertions::assert_eq;

#[derive(Default)]
struct SpyConsoleSink {
    debug: Mutex<Vec<Vec<String>>>,
    info: Mutex<Vec<Vec<String>>>,
    warn: Mutex<Vec<Vec<String>>>,
    error: Mutex<Vec<Vec<String>>>,
}

impl ConsoleSink for SpyConsoleSink {
    fn write_debug(&self, line: &str) {
        self.debug.lock().unwrap().push(vec![line.to_owned()]);
    }

    fn write_info(&self, line: &str) {
        self.info.lock().unwrap().push(vec![line.to_owned()]);
    }

    fn write_warn(&self, line: &str) {
        self.warn.lock().unwrap().push(vec![line.to_owned()]);
    }

    fn write_error(&self, line: &str) {
        self.error.lock().unwrap().push(vec![line.to_owned()]);
    }

    fn debug_args(&self, args: &[&str]) {
        self.debug
            .lock()
            .unwrap()
            .push(args.iter().map(|&s| s.to_owned()).collect());
    }

    fn info_args(&self, args: &[&str]) {
        self.info
            .lock()
            .unwrap()
            .push(args.iter().map(|&s| s.to_owned()).collect());
    }

    fn warn_args(&self, args: &[&str]) {
        self.warn
            .lock()
            .unwrap()
            .push(args.iter().map(|&s| s.to_owned()).collect());
    }

    fn error_args(&self, args: &[&str]) {
        self.error
            .lock()
            .unwrap()
            .push(args.iter().map(|&s| s.to_owned()).collect());
    }
}

#[test]
fn should_pass_through_calls_to_console() {
    let sink = Arc::new(SpyConsoleSink::default());
    let logger = ConsoleLogger::with_sink(LogLevel::Debug, Arc::clone(&sink) as Arc<dyn ConsoleSink>);

    logger.debug(&["debug", "test"]);
    assert_eq!(
        *sink.debug.lock().unwrap(),
        vec![vec![DEBUG.to_owned(), "debug".to_owned(), "test".to_owned()]]
    );

    logger.info(&["info", "test"]);
    assert_eq!(
        *sink.info.lock().unwrap(),
        vec![vec!["info".to_owned(), "test".to_owned()]]
    );

    logger.warn(&["warn", "test"]);
    assert_eq!(
        *sink.warn.lock().unwrap(),
        vec![vec![WARN.to_owned(), "warn".to_owned(), "test".to_owned()]]
    );

    logger.error(&["error", "test"]);
    assert_eq!(
        *sink.error.lock().unwrap(),
        vec![vec![ERROR.to_owned(), "error".to_owned(), "test".to_owned()]]
    );
}

#[test]
fn should_filter_out_calls_below_the_given_log_level() {
    let sink = Arc::new(SpyConsoleSink::default());
    let logger = ConsoleLogger::with_sink(LogLevel::Warn, Arc::clone(&sink) as Arc<dyn ConsoleSink>);

    logger.debug(&["debug", "test"]);
    assert!(sink.debug.lock().unwrap().is_empty());

    logger.info(&["info", "test"]);
    assert!(sink.info.lock().unwrap().is_empty());

    logger.warn(&["warn", "test"]);
    assert_eq!(
        *sink.warn.lock().unwrap(),
        vec![vec![WARN.to_owned(), "warn".to_owned(), "test".to_owned()]]
    );

    logger.error(&["error", "test"]);
    assert_eq!(
        *sink.error.lock().unwrap(),
        vec![vec![ERROR.to_owned(), "error".to_owned(), "test".to_owned()]]
    );
}

#[test]
fn should_expose_the_logging_level() {
    assert_eq!(ConsoleLogger::new(LogLevel::Debug).level(), LogLevel::Debug);
    assert_eq!(ConsoleLogger::new(LogLevel::Info).level(), LogLevel::Info);
    assert_eq!(ConsoleLogger::new(LogLevel::Warn).level(), LogLevel::Warn);
    assert_eq!(ConsoleLogger::new(LogLevel::Error).level(), LogLevel::Error);
}
