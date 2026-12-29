use femtochess_board_logic::battery::{Monitor, Sample, Sources, is_ina226};
use femtochess_platform::battery::{Battery, Level, Reading, Supply};
use std::time::Duration;

#[test]
fn the_controller_reports_simultaneous_sources() {
    let distinct = (0..8)
        .map(|bits| Sources::new(bits).to_string())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(distinct.len(), 8);
    for bits in 0..8 {
        let sources = Sources::new(bits);
        assert_eq!(sources.external(), matches!(bits, 1..=3 | 5..=7));
        assert_eq!(sources.battery(), bits >= 4);
        assert_eq!(sources, Sources::new(bits | 0xf8));
    }
    assert!(is_ina226(0x5449, 0x2260));
    assert!(is_ina226(0x5449, 0x2261));
    assert!(!is_ina226(0x5449, 0x2190));
    assert!(!is_ina226(0, 0x2260));
}

fn sample() -> Sample {
    Sample {
        sources: Sources::new(5),
        bus: 3360,
        shunt: -1440,
        charger_active: true,
    }
}

#[test]
fn the_voltage_must_recover_past_each_band_before_the_indicator_rises() {
    let mut monitor = Monitor::default();
    for (bus, level) in [
        (3200, Level::Good),
        (3000, Level::Medium),
        (3050, Level::Medium),
        (2800, Level::Low),
        (2850, Level::Low),
        (2880, Level::Medium),
        (3080, Level::Good),
    ] {
        let input = Sample {
            bus,
            sources: Sources::new(4),
            shunt: 800,
            charger_active: false,
        };
        assert_eq!(
            monitor.observe(input, Duration::ZERO).discharge(),
            Some(level)
        );
    }
}

#[test]
fn a_voltage_alone_cannot_confirm_charge_or_termination() {
    let mut monitor = Monitor::default();
    let idle = Sample {
        shunt: 0,
        charger_active: false,
        ..sample()
    };
    let at = Duration::from_secs;
    let reading = |supply, milliamps| {
        Battery::Connected(Reading {
            supply,
            millivolts: 4200,
            milliamps,
        })
    };
    assert_eq!(monitor.observe(idle, at(0)), reading(Supply::External, 0));
    assert_eq!(
        monitor.observe(sample(), at(1)),
        reading(Supply::External, -180)
    );
    assert_eq!(
        monitor.observe(sample(), at(3)),
        reading(Supply::Charging, -180)
    );
    assert_eq!(
        monitor.observe(sample(), at(11)),
        reading(Supply::Charging, -180)
    );
    assert_eq!(monitor.observe(idle, at(12)), reading(Supply::External, 0));
    assert_eq!(monitor.observe(idle, at(22)), reading(Supply::Full, 0));
    assert_eq!(
        monitor.observe(Sample { bus: 0, ..idle }, at(23)),
        Battery::Disconnected
    );
    assert_eq!(
        monitor.observe(
            Sample {
                bus: u16::MAX,
                ..idle
            },
            at(24)
        ),
        Battery::Unavailable
    );
}

#[test]
fn a_transient_drop_or_invalid_reading_cannot_cause_shutdown() {
    let mut monitor = Monitor::default();
    let low = Sample {
        sources: Sources::new(4),
        bus: 2560,
        shunt: 2400,
        charger_active: false,
    };
    let at = Duration::from_secs;
    assert_eq!(monitor.observe(low, at(0)).discharge(), Some(Level::Low));
    assert_eq!(
        monitor.observe(Sample { shunt: -1, ..low }, at(8)),
        Battery::Unavailable
    );
    assert_eq!(monitor.observe(low, at(11)).discharge(), Some(Level::Low));
    assert_eq!(
        monitor.observe(low, at(21)),
        Battery::Connected(Reading {
            supply: Supply::Battery(Level::Critical),
            millivolts: 3200,
            milliamps: 300,
        })
    );
    let rebound = Sample { bus: 2700, ..low };
    assert_eq!(
        monitor.observe(rebound, at(22)).discharge(),
        Some(Level::Critical)
    );
    assert_eq!(monitor.observe(sample(), at(23)).discharge(), None);
}
