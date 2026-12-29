//! Poll the base independently of screen refresh, using the devices registered during bring-up.

use super::{Board, Bus, ChipError, Expander, Pmic, pin, pm1};
use crate::tasks::AppThreads;
use esp_idf_svc::sys::EspError;
use femtochess_board_logic::battery::{ADDRESS, Monitor, Sample, is_ina226};
use femtochess_platform::{
    ThreadClass, Threads,
    battery::{Battery, BatteryMonitor, ChargeLight},
};
use log::{info, warn};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

const PERIOD: Duration = Duration::from_secs(1);

#[derive(Debug, thiserror::Error)]
enum Error {
    #[error("INA226: {0}")]
    Bus(#[from] EspError),
    #[error(transparent)]
    Chip(#[from] ChipError),
}

struct Base {
    bus: &'static Bus,
    pmic: Pmic,
    expander: Expander,
    pulse: Arc<AtomicBool>,
}

impl Base {
    fn sample(&self) -> Result<Sample, Error> {
        Ok(Sample {
            sources: self.pmic.power_source()?,
            charger_active: !self.expander.read(pin::CHARGE_STATUS)?,
            bus: self.bus.read_word(ADDRESS, 2)?,
            shunt: self.bus.read_word(ADDRESS, 1)? as i16,
        })
    }

    fn identify(&self) -> Result<bool, Error> {
        let manufacturer = self.bus.read_word(ADDRESS, 0xfe)?;
        let die = self.bus.read_word(ADDRESS, 0xff)?;
        info!("battery: manufacturer {manufacturer:#06x}, die {die:#06x}");
        if !is_ina226(manufacturer, die) {
            return Ok(false);
        }
        // A failed hardware check must not disable the software warnings.
        match self.pmic.ensure_battery_cutoff() {
            Ok(level) => info!("battery: M5PM1 BATT_LVP read back {level:#04x}"),
            Err(error) => warn!("battery: cannot verify low-voltage protection: {error}"),
        }
        Ok(true)
    }

    fn run(self, tx: mpsc::SyncSender<Measurement>) {
        let start = Instant::now();
        let mut monitor = Monitor::default();
        let mut identified = false;
        let mut next_dip = start;
        let mut report = start;
        let mut restore = false;
        loop {
            let at = Instant::now();
            let result = if identified {
                Ok(true)
            } else {
                self.identify()
            };
            let battery = match result.and_then(|matches| {
                identified = matches;
                if matches {
                    self.sample().map(Some)
                } else {
                    Ok(None)
                }
            }) {
                Ok(Some(sample)) => {
                    let reading = monitor.observe(sample, at.duration_since(start));
                    if at >= report {
                        info!("battery: {sample:?} -> {reading:?}");
                        report = at + Duration::from_secs(30);
                    }
                    reading
                }
                Ok(None) => Battery::Absent,
                Err(error) => {
                    warn!("battery: {error}");
                    monitor = Monitor::default();
                    Battery::Unavailable
                }
            };
            if tx.send(Measurement { at, battery }).is_err() || battery == Battery::Absent {
                break;
            }
            if battery.charging() && at >= next_dip && self.pulse.load(Ordering::Relaxed) {
                next_dip = at + Duration::from_secs(5);
                if let Err(e) = self.pmic.set_power_config(pm1::LED_CTRL, 0) {
                    warn!("battery LED: {e}");
                }
                restore = true;
                std::thread::sleep(Duration::from_millis(150));
            }
            if restore {
                match self.pmic.set_power_config(pm1::LED_CTRL, pm1::LED_CTRL) {
                    Ok(()) => restore = false,
                    Err(e) => warn!("battery LED: {e}"),
                }
            }
            std::thread::sleep(PERIOD.saturating_sub(at.elapsed()));
        }
    }
}

struct Measurement {
    at: Instant,
    battery: Battery,
}

pub(crate) struct PowerMonitor {
    pulse: Arc<AtomicBool>,
    rx: Receiver<Measurement>,
    last: Option<Measurement>,
}

impl BatteryMonitor for PowerMonitor {
    fn latest(&mut self, light: ChargeLight) -> Battery {
        self.pulse
            .store(light == ChargeLight::Pulse, Ordering::Relaxed);
        loop {
            match self.rx.try_recv() {
                Ok(sample) => self.last = Some(sample),
                Err(TryRecvError::Disconnected)
                    if self
                        .last
                        .as_ref()
                        .is_some_and(|s| s.battery == Battery::Absent) =>
                {
                    return Battery::Absent;
                }
                Err(TryRecvError::Disconnected) => return Battery::Unavailable,
                Err(TryRecvError::Empty) => break,
            }
        }
        self.last
            .as_ref()
            .filter(|s| s.at.elapsed() < PERIOD * 4)
            .map_or(Battery::Unavailable, |s| s.battery)
    }
}

impl Board {
    pub(crate) fn battery(&self) -> Option<PowerMonitor> {
        if self.answered(ADDRESS) != Some(true) {
            return None;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        let monitor = PowerMonitor {
            rx,
            last: None,
            pulse: Arc::new(AtomicBool::new(false)),
        };
        if let (Some(bus), Some(pmic), Some(expander)) =
            (self.i2c(), self.pmic.clone(), self.expander.clone())
        {
            let base = Base {
                bus,
                pmic,
                expander,
                pulse: Arc::clone(&monitor.pulse),
            };
            if let Err(e) = AppThreads.spawn(ThreadClass::Battery, Box::new(move || base.run(tx))) {
                warn!("battery thread: {e}");
            }
        }
        Some(monitor)
    }
}
