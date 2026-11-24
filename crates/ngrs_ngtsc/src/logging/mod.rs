//! Port of `@angular/compiler-cli/src/ngtsc/logging/`.
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/logging/`

pub mod console_logger;
pub mod logger;
pub mod testing;

pub use console_logger::{ConsoleLogger, ConsoleSink, DEBUG, ERROR, WARN};
pub use logger::{LogLevel, Logger};
pub use testing::{MockLogger, MockLogs};

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    #[derive(Default)]
    struct CapturingSink {
        debug: Mutex<Vec<String>>,
        info: Mutex<Vec<String>>,
        warn: Mutex<Vec<String>>,
        error: Mutex<Vec<String>>,
    }

    impl ConsoleSink for CapturingSink {
        fn write_debug(&self, line: &str) {
            self.debug.lock().unwrap().push(line.to_string());
        }
        fn write_info(&self, line: &str) {
            self.info.lock().unwrap().push(line.to_string());
        }
        fn write_warn(&self, line: &str) {
            self.warn.lock().unwrap().push(line.to_string());
        }
        fn write_error(&self, line: &str) {
            self.error.lock().unwrap().push(line.to_string());
        }
    }

    #[test]
    fn console_logger_passes_through_calls_with_prefixes() {
        let sink = Arc::new(CapturingSink::default());
        let logger = ConsoleLogger::with_sink(
            LogLevel::Debug,
            Arc::clone(&sink) as Arc<dyn ConsoleSink>,
        );

        logger.debug(&["debug", "test"]);
        assert_eq!(
            *sink.debug.lock().unwrap(),
            vec![format!("{DEBUG} debug test")]
        );

        logger.info(&["info", "test"]);
        assert_eq!(*sink.info.lock().unwrap(), vec!["info test".to_string()]);

        logger.warn(&["warn", "test"]);
        assert_eq!(
            *sink.warn.lock().unwrap(),
            vec![format!("{WARN} warn test")]
        );

        logger.error(&["error", "test"]);
        assert_eq!(
            *sink.error.lock().unwrap(),
            vec![format!("{ERROR} error test")]
        );
    }

    #[test]
    fn console_logger_filters_below_configured_level() {
        let sink = Arc::new(CapturingSink::default());
        let logger = ConsoleLogger::with_sink(
            LogLevel::Warn,
            Arc::clone(&sink) as Arc<dyn ConsoleSink>,
        );

        logger.debug(&["debug", "test"]);
        logger.info(&["info", "test"]);
        logger.warn(&["warn", "test"]);
        logger.error(&["error", "test"]);

        assert!(sink.debug.lock().unwrap().is_empty());
        assert!(sink.info.lock().unwrap().is_empty());
        assert_eq!(
            *sink.warn.lock().unwrap(),
            vec![format!("{WARN} warn test")]
        );
        assert_eq!(
            *sink.error.lock().unwrap(),
            vec![format!("{ERROR} error test")]
        );
    }

    #[test]
    fn console_logger_exposes_and_updates_level() {
        let logger = ConsoleLogger::new(LogLevel::Debug);
        assert_eq!(logger.level(), LogLevel::Debug);
        logger.set_level(LogLevel::Error);
        assert_eq!(logger.level(), LogLevel::Error);
    }

    #[test]
    fn mock_logger_records_all_messages() {
        let mock = MockLogger::new();
        assert_eq!(mock.level(), LogLevel::Info);

        mock.debug(&["d1", "d2"]);
        mock.info_msg("hello");
        mock.warn(&["careful"]);
        mock.error(&["boom"]);

        let logs = mock.logs();
        assert_eq!(logs.debug, vec![vec!["d1".to_string(), "d2".to_string()]]);
        assert_eq!(logs.info, vec![vec!["hello".to_string()]]);
        assert_eq!(logs.warn, vec![vec!["careful".to_string()]]);
        assert_eq!(logs.error, vec![vec!["boom".to_string()]]);

        mock.clear();
        assert_eq!(mock.logs(), MockLogs::default());
    }
}
