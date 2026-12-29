//! Low power warnings and cancellable shutdown. Only a local game that we
//! suspended ourselves can be resumed when power returns.

use crate::App;
use femtochess_audio::Cue;
use femtochess_platform::battery::{Battery, Level, Supply};
use femtochess_ui::{BatteryIcon, PowerStatus, Screen, slint::ComponentHandle};
use femtochess_ui_model::HostEvent;
use std::time::Duration;

#[derive(Default)]
pub(super) enum Warning {
    #[default]
    None,
    Low {
        until: Duration,
    },
    Critical {
        deadline: Duration,
        paused_game: Option<u64>,
    },
}

impl App {
    pub fn set_battery(&mut self, battery: Battery) {
        if self.ui.battery() == battery {
            return;
        }
        let now = self.now();
        self.tell(HostEvent::Battery(battery));
        let level = battery.discharge();
        if let Warning::Critical { paused_game, .. } = self.warning {
            if level == Some(Level::Critical) {
                return;
            }
            if paused_game == Some(self.session.game_id()) && self.session.suspended() {
                let effects = self.session.resume(now);
                self.run(effects);
            }
            self.warning = Warning::None;
        }
        if !matches!(level, Some(Level::Critical | Level::Low)) {
            self.warning = Warning::None;
            return;
        }
        if matches!(self.warning, Warning::None) {
            self.sound.play(Cue::WrongBoard);
            self.tell(HostEvent::Activity);
            self.warning = Warning::Low {
                until: now + Duration::from_secs(6),
            };
        }
        if level == Some(Level::Critical) {
            self.tell(HostEvent::Activity);
            let paused_game = if !self.session.remote()
                && !self.session.suspended()
                && self.ui.game_in_progress(&self.session)
            {
                let effects = self.session.suspend(now);
                self.run(effects);
                Some(self.session.game_id())
            } else {
                None
            };
            self.close();
            self.warning = Warning::Critical {
                deadline: now + Duration::from_secs(30),
                paused_game,
            };
        }
    }

    pub(super) fn battery_shutdown(&self) -> bool {
        if let Warning::Critical { deadline, .. } = self.warning {
            return self.now() >= deadline;
        }
        self.ui.battery_idle_due(&self.session, self.now())
            && self.panel_view().is_none()
            && self.import_view().is_none()
    }

    pub fn charge_light(&self) -> femtochess_platform::battery::ChargeLight {
        use femtochess_platform::battery::ChargeLight;
        if self.ui.preferences().steady_led_in_game && self.ui.game_in_progress(&self.session) {
            ChargeLight::Steady
        } else {
            ChargeLight::Pulse
        }
    }

    pub fn brightness(&self) -> u8 {
        if self.ui.screen_off() {
            0
        } else if self.ui.dimmed(self.now()) {
            30
        } else {
            100
        }
    }

    pub(super) fn show_battery(&self, screen: &Screen) {
        let status = screen.window().global::<PowerStatus>();
        status.set_icon(icon(self.ui.battery()));
        let now = self.now();
        let warning = match self.warning {
            Warning::Low { until } if now < until => self.ui.battery_warning(None, false),
            Warning::Critical { deadline, .. } => {
                let seconds = deadline.saturating_sub(now).as_millis().div_ceil(1000) as u32;
                self.ui
                    .battery_warning(Some(seconds), self.session.remote())
            }
            _ => String::new(),
        };
        status.set_warning(warning.into());
        // The CoreP4X dims the backlight directly.
        #[cfg(not(target_os = "espidf"))]
        status.set_dim(self.ui.dimmed(now));
    }
}

fn icon(battery: Battery) -> BatteryIcon {
    match battery {
        Battery::Absent => BatteryIcon::Absent,
        Battery::Unavailable => BatteryIcon::Unknown,
        Battery::Disconnected => BatteryIcon::Disconnected,
        Battery::Connected(reading) => match reading.supply {
            Supply::External => BatteryIcon::External,
            Supply::Charging => BatteryIcon::Charging,
            Supply::Full => BatteryIcon::Full,
            Supply::Battery(Level::Good) => BatteryIcon::Good,
            Supply::Battery(Level::Medium) => BatteryIcon::Medium,
            Supply::Battery(Level::Low | Level::Critical) => BatteryIcon::Low,
        },
    }
}
