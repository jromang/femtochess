use crate::support::{Card, Setup};
use femtochess_platform::battery::{Battery, Level, Reading, Supply};
use femtochess_ui_model::{Command, Power, View};
use std::time::Duration;

fn battery(supply: Supply) -> Battery {
    Battery::Connected(Reading {
        supply,
        millivolts: 3200,
        milliamps: 290,
    })
}

#[test]
fn only_a_fitted_base_has_a_settings_page() {
    let card = Card::new("battery-settings");
    let mut device = Setup::on(&card).start();
    device.command(Command::OpenSettings);
    let View::Settings(list) = device.view() else {
        panic!("settings")
    };
    assert!(!list.rows.iter().any(|r| r.command == Command::OpenBattery));
    device.set_battery(battery(Supply::Battery(Level::Low)));
    let View::Settings(list) = device.view() else {
        panic!("settings")
    };
    assert!(list.rows.iter().any(|r| r.command == Command::OpenBattery));
    device.command(Command::OpenBattery);
    let View::Settings(page) = device.view() else {
        panic!("battery page")
    };
    assert_eq!(page.rows.len(), 4);
    assert!(!device.ui().update_power_available());
    device.set_battery(Battery::Unavailable);
    let View::Settings(page) = device.view() else {
        panic!("battery page")
    };
    assert_eq!(page.rows.len(), 1);
    device.pass(Duration::from_secs(31));
    assert_eq!(device.power_due(), None);
}

#[test]
fn an_open_page_uses_one_sample_for_voltage_current_and_signed_power() {
    let card = Card::new("battery-power");
    let mut device = Setup::on(&card).start();
    device.set_battery(Battery::Unavailable);
    device.command(Command::OpenSettings);
    device.command(Command::OpenBattery);
    let language = device.ui().language();
    let formatted = |id, n: i32| language.format(id, &[("value", n.into())]);
    for (supply, millivolts, milliamps, power) in [
        (Supply::Battery(Level::Medium), 3555, 375, 1333),
        (Supply::Battery(Level::Medium), 3555, 316, 1123),
        (Supply::Charging, 3738, -182, -680),
    ] {
        device.set_battery(Battery::Connected(Reading {
            supply,
            millivolts,
            milliamps,
        }));
        let View::Settings(page) = device.view() else {
            panic!("battery page")
        };
        let [_, voltage, current, watts] = page.rows.as_slice() else {
            panic!("a connected battery should have four rows")
        };
        assert_eq!(voltage.value, formatted("battery-mv", millivolts.into()));
        assert_eq!(current.value, formatted("battery-ma", milliamps.into()));
        assert_eq!(watts.value, formatted("battery-mw", power));
    }
}

#[test]
fn reconnecting_power_resumes_a_local_game_before_the_deadline() {
    let card = Card::new("battery-game");
    let mut device = Setup::on(&card).play();
    device.play("e2e4");
    device.tick();
    assert!(card.games().is_empty());
    device.set_battery(battery(Supply::Battery(Level::Critical)));
    assert!(card.game().contains("e4"));
    assert!(device.session().suspended());
    assert_eq!(device.session().clock().running(), None);
    device.pass(Duration::from_secs(29));
    assert_eq!(device.power_due(), None);
    device.set_battery(battery(Supply::External));
    assert!(!device.session().suspended());
    device.pass(Duration::from_secs(2));
    assert_eq!(device.power_due(), None);
    assert_eq!(device.plies(), 1);
    device.set_battery(battery(Supply::Battery(Level::Critical)));
    device.pass(Duration::from_secs(30));
    assert_eq!(device.power_due(), Some(Power::Off));
    device.close();
    assert_eq!(card.games().len(), 1);
}

#[test]
fn losing_the_sensor_cancels_the_countdown() {
    let card = Card::new("battery-lost");
    let mut device = Setup::on(&card).play();
    device.set_battery(battery(Supply::Battery(Level::Critical)));
    device.pass(Duration::from_secs(29));
    device.set_battery(Battery::Unavailable);
    device.pass(Duration::from_secs(2));
    assert_eq!(device.power_due(), None);
    assert!(!device.session().suspended());
}

#[test]
fn dimming_follows_input_and_external_power() {
    let card = Card::new("battery-backlight");
    let mut device = Setup::on(&card).play();
    device.set_battery(battery(Supply::Battery(Level::Medium)));
    device.pass(Duration::from_secs(60));
    assert_eq!(device.brightness(), 30);
    device.touch_activity();
    assert_eq!(device.brightness(), 100);
    device.pass(Duration::from_secs(60));
    device.set_battery(battery(Supply::External));
    assert_eq!(device.brightness(), 100);
}
