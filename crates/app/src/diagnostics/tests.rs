use super::{CAPACITY, Diagnostic, LogEntry, Recorder, Severity, Subsystem, WARNINGS};
use log::{Level, Record};

mod console;

fn submit(trace: &Recorder, line: u32, level: Level) {
    trace.log(
        &Record::builder()
            .args(format_args!(
                "ssid=private-net account=Alice IP=10.1.2.3 PGN=e4"
            ))
            .target("femtochess_wifi::private-net")
            .line(Some(line))
            .level(level)
            .build(),
    );
}

#[test]
fn the_latest_events_survive_overflow_and_the_page_cursor_is_stable() {
    let trace = Recorder::new();
    for line in 1..=CAPACITY as u32 + 17 {
        submit(&trace, line, Level::Info);
    }
    let newest = trace.page(None).expect("a single reader");
    assert_eq!(newest.dropped, 17);
    submit(&trace, 100_000, Level::Warn);
    let mut before = newest.before;
    let mut pages = vec![newest.entries];
    while before.is_some() {
        let page = trace.page(before).expect("a single reader");
        before = page.before;
        pages.push(page.entries);
    }
    let lines: Vec<u32> = pages
        .into_iter()
        .rev()
        .flatten()
        .map(|entry| match entry.event {
            Diagnostic::Site { line, .. } => line,
            Diagnostic::Memory { .. } => panic!("a source location"),
        })
        .collect();
    assert_eq!(lines, (19..=CAPACITY as u32 + 17).collect::<Vec<_>>());
    assert!(
        trace
            .page(Some(0))
            .expect("a single reader")
            .entries
            .is_empty()
    );
}

#[test]
fn neither_console_arguments_nor_target_names_enter_the_download_or_warning_file() {
    let trace = Recorder::new();
    for line in 0..=WARNINGS as u32 {
        submit(&trace, line, Level::Error);
    }
    submit(&trace, 10_000, Level::Info);
    let log = trace.page(None).expect("a single reader");
    assert_eq!(log.warnings.len(), WARNINGS);
    assert!(matches!(
        log.warnings.first(),
        Some(LogEntry {
            event: Diagnostic::Site {
                subsystem: Subsystem::Network,
                severity: Severity::Error,
                line: 1
            },
            ..
        })
    ));
    let report = serde_json::to_string(&log).expect("JSON log");
    let archive = serde_json::to_string(&log.warnings).expect("JSON warnings");
    for private in ["private-net", "Alice", "10.1.2.3", "PGN="] {
        assert!(!report.contains(private) && !archive.contains(private));
    }
    assert_eq!(
        serde_json::from_str::<Vec<LogEntry>>(&archive).expect("warning history"),
        log.warnings
    );
}
