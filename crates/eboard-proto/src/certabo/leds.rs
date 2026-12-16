//! Certabo's lights: one bit per field, or, on boards with RGB lights, a colour for each of the
//! 81 lights at the fields' corners; and the pace the board takes them at.
//!
//! Ported from PicoChess's `eboard/certabo/command.py`, `rgb_led_command_translator.py` and
//! `led_control.py` (GPL-3.0-or-later).

use std::collections::VecDeque;
use std::time::Duration;

use crate::field::Field;

/// A command for the single lights: a byte per rank from the eighth, bit 0 for file a.
pub type LedCommand = [u8; 8];

/// All lights off (`set_leds_off`).
pub const OFF: LedCommand = [0; 8];

/// The calibration's lights: the four ranks of the starting position and the extra queens' d6
/// and d3 (`set_leds_calibrate`).
pub const CALIBRATE: LedCommand = [0xFF, 0xFF, 0x08, 0x00, 0x00, 0x08, 0xFF, 0xFF];

/// The command lighting these fields (`set_leds`, `set_led_squares`).
pub fn command(fields: &[Field]) -> LedCommand {
    let mut leds = OFF;
    for field in fields {
        leds[field.index() / 8] |= 1 << (field.index() % 8);
    }
    leds
}

/// The RGB lights' frame for a command (`RgbLedCommandTranslator.translate`): `FF 55`, the 81
/// lights' red, green and blue, `CR LF`. A field lit lights its four corners blue.
pub fn rgb(command: &LedCommand) -> Vec<u8> {
    const LEDS_PER_ROW: usize = 9;
    const COLORS: usize = 3;
    const BRIGHTNESS: u8 = 0x40;
    let mut values = vec![0u8; LEDS_PER_ROW * LEDS_PER_ROW * COLORS];
    for (byte_index, byte) in command.iter().enumerate() {
        for bit in 0..8 {
            if byte & (1 << bit) == 0 {
                continue;
            }
            let square = byte_index * 8 + bit;
            let row = 7 - square / 8;
            let col = 7 - square % 8;
            let base = (row * LEDS_PER_ROW + col) * COLORS;
            for corner in [
                base,
                base + COLORS,
                base + LEDS_PER_ROW * COLORS,
                base + LEDS_PER_ROW * COLORS + COLORS,
            ] {
                values[corner..corner + COLORS].copy_from_slice(&[0, 0, BRIGHTNESS]);
            }
        }
    }
    let mut frame = Vec::with_capacity(values.len() + 4);
    frame.extend_from_slice(&[0xFF, 0x55]);
    frame.extend_from_slice(&values);
    frame.extend_from_slice(b"\r\n");
    frame
}

/// The pace of the lights (`CertaboLedControl`): a command at most every 0.6 s, the same one
/// not twice in a row, at most two waiting (the older dropped unless the newer is all off).
/// Until the board has said which lights it has, a command goes out both ways, the RGB frame
/// 0.4 s after the single lights' (unless the board answered meanwhile that it has single ones).
#[derive(Clone, Debug, Default)]
pub struct LedControl {
    pending: VecDeque<LedCommand>,
    last_time: Duration,
    last: Option<LedCommand>,
    /// Which lights the board has: RGB ones (`true`), single ones, or not said yet.
    rgb: Option<bool>,
    /// The RGB frame due after a command sent both ways.
    follow_up: Option<(Duration, LedCommand)>,
}

impl LedControl {
    /// Between two commands, at least.
    pub const INTERVAL: Duration = Duration::from_millis(600);
    /// Between a command's two ways, when the board has not said which lights it has.
    pub const FOLLOW_UP: Duration = Duration::from_millis(400);

    /// A link opened at `now`: nothing is known to be lit on it.
    pub fn restart(&mut self, now: Duration) {
        self.pending.clear();
        self.last = None;
        self.last_time = now;
        self.follow_up = None;
    }

    /// The board acknowledged a command: it has RGB lights (`D`) or single ones (`L`).
    pub fn detected(&mut self, rgb: bool) {
        self.rgb = Some(rgb);
    }

    /// Queues a command (`write_led_command`).
    pub fn push(&mut self, command: LedCommand) {
        self.pending.push_back(command);
    }

    /// What to write now (`_process_commands`).
    pub fn due(&mut self, now: Duration) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        if let Some((at, command)) = self.follow_up
            && now >= at
        {
            self.follow_up = None;
            if self.rgb != Some(false) {
                out.push(rgb(&command));
            }
        }
        while self.pending.len() > 2 {
            self.pending.pop_front();
        }
        if self.pending.len() == 2 && self.pending.back() != Some(&OFF) {
            self.pending.pop_front();
        }
        if now >= self.last_time + Self::INTERVAL
            && self.follow_up.is_none()
            && let Some(command) = self.pending.pop_front()
            && self.last != Some(command)
        {
            match self.rgb {
                Some(true) => out.push(rgb(&command)),
                Some(false) => out.push(command.to_vec()),
                None => {
                    out.push(command.to_vec());
                    self.follow_up = Some((now + Self::FOLLOW_UP, command));
                }
            }
            self.last = Some(command);
            self.last_time = now;
        }
        out
    }
}
