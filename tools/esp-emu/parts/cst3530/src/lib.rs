//! The CoreP4X's touch panel controller, a CST3530 at 0x58 on the internal I2C bus, as a part for
//! Espressif's emulator that a script touches: as the firmware's driver reads it (M5Stack's
//! `esp_lcd_touch_cst3xx`, `boards/corep4x/components/m5stack_display/`), not the chip's whole
//! behaviour.
//!
//! - **Registers** are 32-bit addresses written big-endian (`D0 07 00 00`), a write of its own; a
//!   read is then a write of the lone byte 0x00 and the bytes read, from where the address points
//!   (`esp_lcd_panel_io_rx_param` with an 8-bit command 0x00), the pointer going on.
//! - **Its information** at `D0 03 00 00`, 50 bytes: the chip's id, 480 × 480, its firmware and
//!   project ids, its channels (the driver only logs them).
//! - **A report** at `D0 07 00 00`: byte 3 the fingers (low nibble), then each finger's 5 bytes:
//!   x and y's low bytes, one unused, their high nibbles (y's high, x's low), its state (high
//!   nibble, non-zero: pressed). The driver ends each read with `D0 00 02 AB`.
//! - **Its interrupt**, INT (GPIO 1 on the CoreP4X), active low: a 2 ms pulse for each new report,
//!   and again every 16 ms while a finger stays down; held high otherwise.
//!
//! Interactions (`part touch input …`), in the chip's coordinates, 0 to 479: `down:X,Y`,
//! `move:X,Y`, `up`, and `tap:X,Y` (down, then up 150 ms of emulated time later). The firmware
//! turns the panel's coordinates for its window (the panel is mounted upside down,
//! `boards/corep4x/src/touch.rs`): its window's pixel is the chip's less one in each direction.

use esp_part::prelude::*;

const SCL: &str = "SCL";
const SDA: &str = "SDA";
const INT: &str = "INT";
const DEFAULT_ADDR: u32 = 0x58;

const WIDTH: u16 = 480;
const HEIGHT: u16 = 480;

/// The registers the driver reads.
const REG_INFO: u32 = 0xD003_0000;
const REG_REPORT: u32 = 0xD007_0000;

/// INT is low this long for a report, and a finger held down is reported again this often.
const INT_LOW_NS: u32 = 2_000_000;
const REPORT_NS: u64 = 16_000_000;
/// How long a `tap` holds the finger down: three of the firmware's ticks (50 ms).
const TAP_NS: u64 = 150_000_000;
/// The shortest press, so that the firmware reads the press before the release.
const MIN_PRESS_NS: u64 = 60_000_000;

#[derive(Default)]
struct Cst3530 {
    scl: Option<u32>,
    sda: Option<u32>,
    int: Option<u32>,
    addr: u32,
    /// The register the last address write named, and where a read goes on from.
    reg: u32,
    offset: usize,
    /// Where the finger is, while one is down.
    point: Option<(u16, u16)>,
    /// A finger was lifted and no report has said so yet.
    released: bool,
    /// A new report: INT owes a pulse.
    notify: bool,
    /// INT driven high at the first poll.
    idle: bool,
    last_int: u64,
    /// When the finger went down (the first poll after it), and how long it stays.
    down_at: Option<u64>,
    hold: Option<u64>,
    /// Touches made, and reports read with a finger in them: for `state`.
    touches: u32,
    reports: u32,
}

impl Device for Cst3530 {
    const NAME: &'static str = "cst3530";
    const ON_BUS: bool = true;

    fn configure(&mut self, config: &PartConfig) {
        self.scl = config.pins.get(SCL).copied();
        self.sda = config.pins.get(SDA).copied();
        self.int = config.pins.get(INT).copied();
        self.addr = if config.addr == 0 {
            DEFAULT_ADDR
        } else {
            config.addr
        };
    }

    fn claims(&self) -> Vec<Claim> {
        let i2c = I2cClaim {
            addr: self.addr,
            scl_pin: self.scl,
            sda_pin: self.sda,
        };
        let mut claims = vec![Claim {
            what: Some(claim::What::I2c(i2c)),
        }];
        claims.extend(self.int.and_then(drives_pin));
        claims
    }

    fn on_bus(&mut self, request: &BusRequest) -> Option<BusReply> {
        let (correlation_id, op) = (request.correlation_id, BusOp::I2c as i32);
        let mut reply = BusReply {
            correlation_id,
            op,
            ..Default::default()
        };
        let Some(bus_request::Op::I2c(i2c)) = &request.op else {
            return Some(reply);
        };
        if i2c.addr != self.addr {
            return Some(reply);
        }
        reply.ack = true;
        if let [a, b, c, d] = i2c.write[..] {
            // A register's address (and, for `D0 00 02 AB`, the report's end).
            self.reg = u32::from_be_bytes([a, b, c, d]);
            self.offset = 0;
        }
        if i2c.read_len > 0 {
            let len = i2c.read_len as usize;
            let all = self.register();
            let mut data: Vec<u8> = all.iter().copied().skip(self.offset).take(len).collect();
            data.resize(len, 0);
            self.offset += len;
            if self.reg == REG_REPORT && self.offset == len {
                if self.point.is_some() {
                    self.reports += 1;
                } else {
                    // The release told: once.
                    self.released = false;
                }
            }
            reply.data = data;
        }
        Some(reply)
    }

    fn poll(&mut self, now_ns: u64) -> Option<EmulatorMessage> {
        let int = self.int?;
        if !self.idle {
            self.idle = true;
            return Some(drive(int, true, now_ns));
        }
        // A chip reset starts emulated time over.
        if self.last_int > now_ns {
            self.last_int = 0;
        }
        if self.point.is_some() {
            let down = self.down_at.filter(|&at| at <= now_ns).unwrap_or(now_ns);
            self.down_at = Some(down);
            if self.hold.is_some_and(|hold| now_ns >= down + hold) {
                self.point = None;
                self.hold = None;
                self.released = true;
                self.notify = true;
            }
        }
        let held = self.point.is_some() && now_ns >= self.last_int + REPORT_NS;
        if !std::mem::take(&mut self.notify) && !held {
            return None;
        }
        self.last_int = now_ns;
        Some(play(int, false, &[INT_LOW_NS], now_ns))
    }

    fn on_input(&mut self, name: &str) {
        let (kind, at) = name.split_once(':').unwrap_or((name, ""));
        let point = at.split_once(',').and_then(|(x, y)| {
            let (x, y) = (x.trim().parse::<u16>().ok()?, y.trim().parse::<u16>().ok()?);
            Some((x.min(WIDTH - 1), y.min(HEIGHT - 1)))
        });
        match (kind, point) {
            ("down" | "tap", Some(p)) => {
                self.point = Some(p);
                self.down_at = None;
                self.hold = (kind == "tap").then_some(TAP_NS);
                self.notify = true;
                self.touches += 1;
            }
            ("move", Some(p)) if self.point.is_some() => {
                self.point = Some(p);
                self.notify = true;
            }
            ("up", _) if self.point.is_some() => self.hold = Some(MIN_PRESS_NS),
            _ => {}
        }
    }

    fn state(&self) -> Option<State> {
        let state = State::new()
            .set("touched", self.point.is_some())
            .set("touches", self.touches)
            .set("reports_read", self.reports);
        Some(match self.point {
            Some((x, y)) => state.set("x", x).set("y", y),
            None => state,
        })
    }
}

impl Cst3530 {
    /// The bytes of the register addressed.
    fn register(&self) -> Vec<u8> {
        match self.reg {
            REG_INFO => {
                let mut info = vec![0u8; 50];
                info[0..4].copy_from_slice(&0x3530_u32.to_le_bytes());
                info[28..30].copy_from_slice(&WIDTH.to_le_bytes());
                info[30..32].copy_from_slice(&HEIGHT.to_le_bytes());
                info[32..36].copy_from_slice(&0x0001_0000_u32.to_le_bytes());
                info[36..40].copy_from_slice(&0x3530_u32.to_le_bytes());
                info[48] = 18;
                info[49] = 18;
                info
            }
            REG_REPORT => match self.point {
                // One finger: byte 3 the count, then its x, y, an unused byte, their high
                // nibbles, its state (pressed).
                Some((x, y)) => {
                    vec![
                        0,
                        0,
                        0,
                        0x01,
                        x as u8,
                        y as u8,
                        0,
                        (((y >> 8) << 4) | (x >> 8)) as u8,
                        0x60,
                    ]
                }
                None => vec![0; 9],
            },
            _ => Vec::new(),
        }
    }
}

esp_part::export_part!(Cst3530, buffer = 512);

#[cfg(test)]
mod tests {
    use super::*;

    fn touch() -> Cst3530 {
        let mut t = Cst3530::default();
        let pins = [(SCL, 9), (SDA, 11), (INT, 1)]
            .iter()
            .map(|(n, p)| (n.to_string(), *p))
            .collect();
        t.configure(&PartConfig {
            pins,
            ..Default::default()
        });
        t
    }

    fn xfer(t: &mut Cst3530, write: &[u8], read_len: u32) -> Vec<u8> {
        let i2c = I2cTransaction {
            addr: DEFAULT_ADDR,
            write: write.to_vec(),
            read_len,
            ..Default::default()
        };
        let reply = t
            .on_bus(&BusRequest {
                op: Some(bus_request::Op::I2c(i2c)),
                ..Default::default()
            })
            .unwrap();
        assert!(reply.ack);
        reply.data
    }

    /// The driver's read of a report: its address, the read, the end of the report.
    fn report(t: &mut Cst3530) -> Vec<u8> {
        xfer(t, &[0xD0, 0x07, 0x00, 0x00], 0);
        let data = xfer(t, &[0x00], 9);
        xfer(t, &[0xD0, 0x00, 0x02, 0xAB], 0);
        data
    }

    #[test]
    fn its_information_says_480_by_480() {
        let mut t = touch();
        xfer(&mut t, &[0xD0, 0x03, 0x00, 0x00], 0);
        let info = xfer(&mut t, &[0x00], 50);
        assert_eq!(&info[28..32], &[0xE0, 0x01, 0xE0, 0x01]);
    }

    #[test]
    fn a_tap_is_reported_with_a_pulse_then_released() {
        let mut t = touch();
        assert_eq!(t.poll(0), Some(drive(1, true, 0)), "INT idle high");
        assert!(t.poll(1_000).is_none());
        assert_eq!(report(&mut t)[3], 0, "no finger");
        t.on_input("tap:300,450");
        assert_eq!(t.poll(2_000), Some(play(1, false, &[INT_LOW_NS], 2_000)));
        let data = report(&mut t);
        assert_eq!(data[3] & 0x0F, 1);
        let x = u16::from(data[4]) | u16::from(data[7] & 0x0F) << 8;
        let y = u16::from(data[5]) | u16::from(data[7] & 0xF0) << 4;
        assert_eq!((x, y), (300, 450));
        assert!(data[8] >> 4 != 0, "pressed");
        assert!(t.poll(2_000 + TAP_NS).is_some(), "lifted, with a pulse");
        assert_eq!(report(&mut t)[3] & 0x0F, 0);
        assert_eq!(t.state().unwrap().get("reports_read"), Some("1"));
    }
}
