//! Deterministic examples for scripted and interactive runs.

use femtochess_platform::battery::{Battery, Level, Reading, Supply};

#[derive(Clone, Copy, Debug, clap::ValueEnum)]
pub(crate) enum State {
    Off,
    Failed,
    External,
    Charging,
    Full,
    Good,
    Medium,
    Low,
    Critical,
}

impl From<State> for Battery {
    fn from(state: State) -> Self {
        let connected = |supply, millivolts, milliamps| {
            Battery::Connected(Reading {
                supply,
                millivolts,
                milliamps,
            })
        };
        match state {
            State::Off => Battery::Disconnected,
            State::Failed => Battery::Unavailable,
            State::External => connected(Supply::External, 4150, 0),
            State::Charging => connected(Supply::Charging, 3930, -176),
            State::Full => connected(Supply::Full, 4190, 0),
            State::Good => connected(Supply::Battery(Level::Good), 4010, 270),
            State::Medium => connected(Supply::Battery(Level::Medium), 3720, 300),
            State::Low => connected(Supply::Battery(Level::Low), 3480, 320),
            State::Critical => connected(Supply::Battery(Level::Critical), 3200, 330),
        }
    }
}
