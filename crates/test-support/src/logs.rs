use std::cell::RefCell;
use std::sync::Once;

use log::{Level, LevelFilter, Log, Metadata, Record};

thread_local! {
    /// What this thread logs, while [`warnings`] listens.
    static HEARD: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
}

struct Listener;

impl Log for Listener {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() <= Level::Warn
    }

    fn log(&self, record: &Record<'_>) {
        if self.enabled(record.metadata()) {
            HEARD.with_borrow_mut(|heard| {
                if let Some(heard) = heard {
                    heard.push(record.args().to_string());
                }
            });
        }
    }

    fn flush(&self) {}
}

/// What `run` returns, and the warnings and the errors that it logs on this thread.
///
/// # Panics
///
/// When the process has another logger.
pub fn warnings<T>(run: impl FnOnce() -> T) -> (T, Vec<String>) {
    static SET: Once = Once::new();
    SET.call_once(|| {
        log::set_logger(&Listener).expect("the process should have no other logger");
        log::set_max_level(LevelFilter::Warn);
    });
    HEARD.set(Some(Vec::new()));
    let result = run();
    (result, HEARD.take().unwrap_or_default())
}
