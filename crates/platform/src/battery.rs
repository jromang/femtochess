//! Measurements delivered by the host. A missing reading must never trigger shutdown.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Battery {
    #[default]
    Absent,
    Unavailable,
    Disconnected,
    Connected(Reading),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub supply: Supply,
    pub millivolts: u16,
    /// Positive when supplying the load, negative when charging.
    pub milliamps: i16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Supply {
    Battery(Level),
    External,
    Charging,
    Full,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Good,
    Medium,
    Low,
    Critical,
}

impl Battery {
    pub fn discharge(self) -> Option<Level> {
        match self {
            Self::Connected(Reading {
                supply: Supply::Battery(level),
                ..
            }) => Some(level),
            _ => None,
        }
    }

    pub fn charging(self) -> bool {
        matches!(
            self,
            Self::Connected(Reading {
                supply: Supply::Charging,
                ..
            })
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChargeLight {
    Steady,
    Pulse,
}

/// A host's supply monitor. The interface only polls the latest sample.
pub trait BatteryMonitor {
    fn latest(&mut self, light: ChargeLight) -> Battery;
}
