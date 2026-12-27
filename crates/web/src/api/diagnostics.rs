//! Public diagnostic records contain no free text, including when read back from a card.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Subsystem {
    Firmware,
    Application,
    Board,
    Audio,
    Engine,
    Vintage,
    Network,
    Storage,
    Update,
    Web,
    Simulator,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

/// A source location identifies the message in the build without storing its arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Diagnostic {
    Site {
        subsystem: Subsystem,
        severity: Severity,
        line: u32,
    },
    Memory {
        internal: u32,
        dma: u32,
        psram: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub seconds: u32,
    pub event: Diagnostic,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LogPage {
    pub entries: Vec<LogEntry>,
    pub warnings: Vec<LogEntry>,
    pub before: Option<u32>,
    pub dropped: u32,
}
