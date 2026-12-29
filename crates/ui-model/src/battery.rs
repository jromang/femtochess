//! Device and web views share the same supply state and units.

use crate::{Command, Language, RowKind, SettingsRow, SettingsView, Ui};
use femtochess_i18n::message;
use femtochess_platform::battery::{Battery, Level, Supply};

impl Ui {
    pub fn battery(&self) -> Battery {
        self.battery
    }

    pub fn battery_warning(&self, seconds: Option<u32>, online: bool) -> String {
        let lang = self.language();
        match seconds {
            Some(seconds) => {
                let mut warning = message!(lang, "battery-critical", seconds = seconds);
                if online {
                    warning.push('\n');
                    warning.push_str(&message!(lang, "battery-online"));
                }
                warning
            }
            None => message!(lang, "battery-low"),
        }
    }

    fn battery_status(&self, lang: Language) -> String {
        match self.battery {
            Battery::Absent | Battery::Disconnected => message!(lang, "battery-off"),
            Battery::Unavailable => message!(lang, "battery-unknown"),
            Battery::Connected(reading) => match reading.supply {
                Supply::External => message!(lang, "battery-external"),
                Supply::Charging => message!(lang, "battery-charging"),
                Supply::Full => message!(lang, "battery-full"),
                Supply::Battery(Level::Good) => message!(lang, "battery-good"),
                Supply::Battery(Level::Medium) => message!(lang, "battery-medium"),
                Supply::Battery(Level::Low | Level::Critical) => message!(lang, "battery-low"),
            },
        }
    }

    pub fn battery_summary(&self, lang: Language) -> Option<String> {
        if self.battery == Battery::Absent {
            return None;
        }
        let name = message!(lang, "battery");
        let state = self.battery_status(lang);
        Some(if let Battery::Connected(r) = self.battery {
            let voltage = message!(lang, "battery-mv", value = r.millivolts);
            let current = message!(lang, "battery-ma", value = r.milliamps);
            message!(
                lang,
                "battery-summary",
                name = &name,
                state = &state,
                voltage = &voltage,
                current = &current
            )
        } else {
            format!("{name} · {state}")
        })
    }

    pub(crate) fn battery_row(&self) -> Option<SettingsRow> {
        let lang = self.language();
        (self.battery != Battery::Absent).then(|| {
            SettingsRow::new(
                message!(lang, "battery"),
                self.battery_status(lang),
                Command::OpenBattery,
            )
        })
    }

    pub(crate) fn battery_page(&self) -> SettingsView {
        let lang = self.language();
        let reading = |label: String, value: String| SettingsRow {
            enabled: false,
            kind: RowKind::Reading,
            ..SettingsRow::new(label, value, Command::CloseSettings)
        };
        let mut rows = vec![reading(
            message!(lang, "battery-status"),
            self.battery_status(lang),
        )];
        if let Battery::Connected(r) = self.battery {
            let power = i32::from(r.millivolts) * i32::from(r.milliamps) / 1000;
            rows.extend([
                reading(
                    message!(lang, "battery-voltage"),
                    message!(lang, "battery-mv", value = r.millivolts),
                ),
                reading(
                    message!(lang, "battery-current"),
                    message!(lang, "battery-ma", value = r.milliamps),
                ),
                reading(
                    message!(lang, "battery-power"),
                    message!(lang, "battery-mw", value = power),
                ),
            ]);
        }
        rows.push(SettingsRow::new(
            message!(lang, "battery-auto-off"),
            crate::text::clock_at_rest_after(lang, self.prefs.battery_idle),
            Command::NextBatteryIdle,
        ));
        rows.push(SettingsRow::new(
            message!(lang, "battery-game-light"),
            if self.prefs.steady_led_in_game {
                message!(lang, "battery-steady")
            } else {
                message!(lang, "battery-pulse")
            },
            Command::ToggleGameLight,
        ));
        SettingsView {
            title: message!(lang, "battery"),
            rows,
        }
    }
}
