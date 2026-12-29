//! Base Dual 16340. Read the shunt directly so the INA226 calibration register
//! and the power controller's charging configuration can both stay untouched.

use femtochess_platform::battery::{Battery, Level, Reading, Supply};
use std::time::Duration;

pub const ADDRESS: u8 = 0x45;

pub fn is_ina226(manufacturer: u16, die: u16) -> bool {
    manufacturer == 0x5449 && die >> 4 == 0x226
}

/// M5PM1 register 0x04 reports simultaneous voltage detections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sources(u8);

impl Sources {
    pub fn new(bits: u8) -> Self {
        Self(bits & 7)
    }

    pub fn external(self) -> bool {
        self.0 & 3 != 0
    }

    pub fn battery(self) -> bool {
        self.0 & 4 != 0
    }
}

impl std::fmt::Display for Sources {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "5VIN={}, 5VINOUT={}, BAT={}",
            self.0 & 1 != 0,
            self.0 & 2 != 0,
            self.battery()
        )
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Sample {
    pub sources: Sources,
    pub bus: u16,
    pub shunt: i16,
    pub charger_active: bool,
}

#[derive(Debug, Default)]
pub enum Monitor {
    #[default]
    Idle,
    Charging {
        since: Duration,
    },
    Terminating {
        since: Duration,
    },
    Discharging {
        level: Level,
        low_since: Option<Duration>,
    },
}

impl Monitor {
    pub fn observe(&mut self, sample: Sample, now: Duration) -> Battery {
        // 1.25 mV per count. Reject out-of-range values before narrowing.
        let mv = u32::from(sample.bus) * 5 / 4;
        if !sample.sources.battery() || !(2500..=4400).contains(&mv) {
            *self = Self::default();
            return if sample.sources.external() && mv < 1000 {
                Battery::Disconnected
            } else {
                Battery::Unavailable
            };
        }
        // 2.5 µV per count across 20 mΩ. SEN_P faces the cells.
        let ma = sample.shunt / 8;
        let supply = if sample.sources.external() {
            self.external(mv, ma, sample.charger_active, now)
        } else {
            if ma <= 0 {
                *self = Self::default();
                return Battery::Unavailable;
            }
            Supply::Battery(self.level(mv, now))
        };
        Battery::Connected(Reading {
            millivolts: mv as u16,
            milliamps: ma,
            supply,
        })
    }

    fn external(&mut self, mv: u32, ma: i16, active: bool, now: Duration) -> Supply {
        if active && ma < -3 {
            let since = match *self {
                Self::Charging { since } => since,
                _ => now,
            };
            *self = Self::Charging { since };
            return if now.saturating_sub(since) >= Duration::from_secs(2) {
                Supply::Charging
            } else {
                Supply::External
            };
        }
        // An open switch can leave the charger output at 4.2 V. Require
        // a real charge cycle before interpreting termination as full.
        if !active && mv >= 4100 && ma.abs() <= 3 {
            let since = match *self {
                Self::Charging { since }
                    if now.saturating_sub(since) >= Duration::from_secs(10) =>
                {
                    now
                }
                Self::Terminating { since } => since,
                _ => {
                    *self = Self::Idle;
                    return Supply::External;
                }
            };
            *self = Self::Terminating { since };
            if now.saturating_sub(since) >= Duration::from_secs(10) {
                return Supply::Full;
            }
        } else {
            *self = Self::Idle;
        }
        Supply::External
    }

    fn level(&mut self, mv: u32, now: Duration) -> Level {
        // Loaded voltage bands, not percentages. A short search or speaker
        // transient must not start a shutdown countdown.
        let (previous, since) = match *self {
            Self::Discharging { level, low_since } => (Some(level), low_since),
            _ => (None, None),
        };
        let low_since = (mv <= 3250).then_some(since.unwrap_or(now));
        // Pausing the engine reduces load and can raise the voltage.
        let critical = (previous == Some(Level::Critical) && mv < 3450)
            || low_since.is_some_and(|t| now.saturating_sub(t) >= Duration::from_secs(10));
        let level = if critical {
            Level::Critical
        } else if mv <= 3500
            || (mv < 3600 && matches!(previous, Some(Level::Low | Level::Critical)))
        {
            Level::Low
        } else if mv < 3800 || (mv < 3850 && previous == Some(Level::Medium)) {
            Level::Medium
        } else {
            Level::Good
        };
        *self = Self::Discharging { level, low_since };
        level
    }
}
