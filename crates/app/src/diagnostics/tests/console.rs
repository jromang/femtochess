use crate::diagnostics::*;

struct Sink;

impl Log for Sink {
    fn enabled(&self, _: &Metadata<'_>) -> bool {
        true
    }
    fn log(&self, _: &Record<'_>) {}
    fn flush(&self) {}
}

#[test]
fn a_browser_can_page_through_sites_without_receiving_log_arguments() {
    start();
    let console = Console(Sink);
    let emit = |target, level, line| {
        console.log(
            &Record::builder()
                .target(target)
                .level(level)
                .line(Some(line))
                .args(format_args!("private argument"))
                .build(),
        );
    };
    emit("external", Level::Error, 1);
    emit("femtochess_app", Level::Debug, 2);
    emit("femtochess_wifi::link", Level::Warn, 3);
    for line in 0..64 {
        emit("femtochess_audio", Level::Info, line);
    }
    console.flush();
    let recent = page(None).expect("a single reader");
    assert_eq!(recent.entries.len(), 64);
    assert!(matches!(
        recent.warnings.as_slice(),
        [LogEntry {
            event: Diagnostic::Site {
                subsystem: Subsystem::Network,
                severity: Severity::Warning,
                line: 3
            },
            ..
        }]
    ));
    let older = page(recent.before).expect("a single reader");
    assert_eq!(older.entries, recent.warnings);
    assert!(older.warnings.is_empty());
    assert_eq!(older.before, None);
}
