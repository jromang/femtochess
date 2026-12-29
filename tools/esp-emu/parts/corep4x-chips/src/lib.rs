//! The M5Stack CoreP4X's chips on its internal I2C bus (SDA GPIO 11, SCL GPIO 9), but the touch
//! panel (`cst3530`), as one part for Espressif's emulator: what the firmware's drivers read at
//! start-up and later (`boards/corep4x/src/board.rs`, M5Stack's drivers, Espressif's ES8311
//! driver), each chip a register file with what makes it the chip:
//!
//! | Address | Chip | Beyond a register file |
//! |---|---|---|
//! | 0x6F | M5IOE1, the I/O expander | its revision `'A'` (the driver accepts no other at 0x6F); its UID; its inputs read its outputs (an input reads low: the card is in) |
//! | 0x6E | M5PM1, the power management chip | its identity; powered from the 5 V input at 5000 mV; a power-off command remembered |
//! | 0x32 | RX8130CE, the clock | its date and time kept from emulated time, from `EPOCH` (seconds, the board file's) or 2026-12-17 12:00 UTC, set by the firmware's writes |
//! | 0x18 | ES8311, the codec | its chip ID, 0x83 0x11 |
//! | 0x40 | ES7210, the microphones' ADC | none (only scanned) |
//! | 0x6A | LSM6DS3TR-C, the IMU | its `WHO_AM_I` (only scanned) |
//!
//! Registers are 8-bit addressed and auto-incremented, reads and writes (M5Stack's drivers read
//! and write 16-bit values as two bytes, the clock its seven time registers at once). A part on
//! a port makes it the parts' alone: the emulator's own EEPROM at 0x50 no longer answers there,
//! as on the board (the expander's driver tries 0x50 last, and must find nothing there).
//!
//! `part chips state` says what the expander's pins drive (the rails, the resets, the
//! amplifier, the backlight's PWM), the clock's time, and whether the board was switched off.

use esp_part::prelude::*;

const SCL: &str = "SCL";
const SDA: &str = "SDA";
/// The clock's time at the start, in seconds since 1970 (a board file's setting).
const EPOCH: &str = "EPOCH";
/// 2026-12-17 12:00:00 UTC.
const DEFAULT_EPOCH: u64 = 1_797_508_800;

const IOE: u8 = 0x6F;
const PMIC: u8 = 0x6E;
const INA226: u8 = 0x45;
/// Optional part parameter. A fitted base charging over USB-C.
const BASE: &str = "A179";
const RTC: u8 = 0x32;
const CODEC: u8 = 0x18;
const ADC: u8 = 0x40;
const IMU: u8 = 0x6A;
const ADDRESSES: [u8; 6] = [IOE, PMIC, RTC, CODEC, ADC, IMU];

/// The expander's registers (M5Stack's M5IOE1 driver).
mod ioe {
    pub(crate) const UID: u8 = 0x00;
    pub(crate) const REV: u8 = 0x02;
    pub(crate) const MODE: u8 = 0x03;
    pub(crate) const OUT: u8 = 0x05;
    pub(crate) const IN: u8 = 0x07;
    pub(crate) const PWM1: u8 = 0x1B;
    pub(crate) const PWM_FREQ: u8 = 0x25;
    /// Its firmware letter: `'A'` at 0x6F–0x76.
    pub(crate) const REVISION: u8 = b'A';
}

/// The power management chip's registers (M5Stack's M5PM1 driver).
mod pmic {
    pub(crate) const ID: u8 = 0x00;
    pub(crate) const SOURCE: u8 = 0x04;
    pub(crate) const WAKE: u8 = 0x05;
    pub(crate) const VBAT: u8 = 0x22;
    pub(crate) const VIN: u8 = 0x24;
    pub(crate) const V5OUT: u8 = 0x26;
    pub(crate) const COMMAND: u8 = 0x0C;
    /// `sysCmd`'s power off.
    pub(crate) const OFF: u8 = 0xA1;
}

/// The clock's registers (Epson's RX8130CE manual): seconds to years, BCD.
mod rtc {
    pub(crate) const TIME: u8 = 0x10;
    pub(crate) const TIME_LEN: u8 = 7;
}

/// One chip: its 256 registers and its register pointer.
struct Chip {
    addr: u8,
    regs: [u8; 256],
    ptr: u8,
}

impl Chip {
    fn new(addr: u8) -> Chip {
        let mut regs = [0u8; 256];
        match addr {
            IOE => {
                regs[ioe::UID as usize] = 0x45;
                regs[ioe::UID as usize + 1] = 0x31;
                regs[ioe::REV as usize] = ioe::REVISION;
            }
            PMIC => {
                // Its id, model, hardware and firmware ("typically 0x6E", M5PM1.h).
                regs[pmic::ID as usize..pmic::ID as usize + 4]
                    .copy_from_slice(&[0x6E, 0x01, 0x01, b'A']);
                // Powered from the 5 V input; woken by it being plugged in.
                regs[pmic::SOURCE as usize] = 1;
                regs[pmic::WAKE as usize] = 0x02;
                for (reg, mv) in [(pmic::VBAT, 0u16), (pmic::VIN, 5000), (pmic::V5OUT, 5000)] {
                    regs[reg as usize..reg as usize + 2].copy_from_slice(&mv.to_le_bytes());
                }
            }
            CODEC => regs[0xFD..=0xFF].copy_from_slice(&[0x83, 0x11, 0x00]),
            // WHO_AM_I of the LSM6DS3TR-C.
            IMU => regs[0x0F] = 0x6A,
            _ => {}
        }
        Chip { addr, regs, ptr: 0 }
    }

    /// Registers the firmware cannot write.
    fn read_only(&self, reg: u8) -> bool {
        match self.addr {
            IOE => matches!(reg, 0x00..=0x02 | 0x07 | 0x08),
            CODEC => reg >= 0xFD,
            _ => false,
        }
    }

    fn u16_at(&self, reg: u8) -> u16 {
        u16::from_le_bytes([
            self.regs[reg as usize],
            self.regs[reg.wrapping_add(1) as usize],
        ])
    }
}

#[derive(Default)]
struct Chips {
    scl: Option<u32>,
    sda: Option<u32>,
    #[expect(clippy::struct_field_names, reason = "the chips of the chips' part")]
    chips: Vec<Chip>,
    /// The clock: its time in seconds at `clock_ns` of emulated time.
    epoch: u64,
    clock_ns: u64,
    /// The latest emulated time a poll was told.
    now_ns: u64,
    /// The power management chip was told to switch the board off.
    off: bool,
}

impl Device for Chips {
    const NAME: &'static str = "corep4x-chips";
    const ON_BUS: bool = true;

    fn configure(&mut self, config: &PartConfig) {
        self.scl = config.pins.get(SCL).copied();
        self.sda = config.pins.get(SDA).copied();
        self.epoch = config
            .pins
            .get(EPOCH)
            .map_or(DEFAULT_EPOCH, |&s| u64::from(s));
        self.chips = ADDRESSES.iter().map(|&addr| Chip::new(addr)).collect();
        if config.pins.get(BASE) == Some(&1) {
            self.chips.push(Chip::new(INA226));
            if let Some(pmic) = self.chips.iter_mut().find(|c| c.addr == PMIC) {
                pmic.regs[pmic::SOURCE as usize] |= 4;
                let at = usize::from(pmic::VBAT);
                pmic.regs[at..at + 2].copy_from_slice(&3900u16.to_le_bytes());
            }
        }
    }

    fn claims(&self) -> Vec<Claim> {
        self.chips
            .iter()
            .map(|chip| Claim {
                what: Some(claim::What::I2c(I2cClaim {
                    addr: u32::from(chip.addr),
                    scl_pin: self.scl,
                    sda_pin: self.sda,
                })),
            })
            .collect()
    }

    fn poll(&mut self, now_ns: u64) -> Option<EmulatorMessage> {
        // A chip reset starts emulated time over: the clock keeps its time.
        if now_ns < self.now_ns {
            self.epoch = self.seconds(self.now_ns);
            self.clock_ns = now_ns;
        }
        self.now_ns = now_ns;
        None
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
        let Ok(addr) = u8::try_from(i2c.addr) else {
            return Some(reply);
        };
        let Some(index) = self.chips.iter().position(|c| c.addr == addr) else {
            return Some(reply);
        };
        reply.ack = true;
        if addr == INA226 {
            // Unlike the byte-addressed chips each address selects a whole
            // big-endian word. 3.9 V on the bus and -180 mA across 20 mΩ.
            let chip = &mut self.chips[index];
            if let Some(reg) = i2c.write.first() {
                chip.ptr = *reg;
            }
            let word: u16 = match chip.ptr {
                1 => 0u16.wrapping_sub(1440),
                2 => 3120,
                0xfe => 0x5449,
                0xff => 0x2260,
                _ => 0,
            };
            reply.data = word
                .to_be_bytes()
                .into_iter()
                .take(i2c.read_len as usize)
                .collect();
            return Some(reply);
        }
        if addr == RTC {
            self.clock_to_registers(index);
        }
        if let [reg, data @ ..] = &i2c.write[..] {
            let chip = &mut self.chips[index];
            chip.ptr = *reg;
            for &byte in data {
                let at = chip.ptr;
                if !chip.read_only(at) {
                    chip.regs[at as usize] = byte;
                }
                chip.ptr = at.wrapping_add(1);
            }
            if addr == IOE {
                Self::expander_inputs(chip);
            }
            if addr == PMIC && *reg == pmic::COMMAND && data.first() == Some(&pmic::OFF) {
                self.off = true;
            }
            if addr == RTC && *reg <= rtc::TIME + rtc::TIME_LEN && !data.is_empty() {
                self.registers_to_clock(index);
            }
        }
        let chip = &mut self.chips[index];
        let mut data = Vec::with_capacity(i2c.read_len as usize);
        for _ in 0..i2c.read_len {
            data.push(chip.regs[chip.ptr as usize]);
            chip.ptr = chip.ptr.wrapping_add(1);
        }
        reply.data = data;
        Some(reply)
    }

    fn state(&self) -> Option<State> {
        let ioe = &self.chips[0];
        let (mode, out) = (ioe.u16_at(ioe::MODE), ioe.u16_at(ioe::OUT));
        // IO pin n (1 to 14) is bit n - 1.
        let pin = |n: u16| {
            let bit = 1 << (n - 1);
            if mode & bit == 0 {
                "in"
            } else if out & bit != 0 {
                "high"
            } else {
                "low"
            }
        };
        let pwm = ioe.u16_at(ioe::PWM1);
        let backlight = if pwm & 0x8000 != 0 {
            (u32::from(pwm & 0x0FFF) * 100 / 0x0FFF).to_string()
        } else {
            "off".into()
        };
        let (y, mo, d, h, mi, s, _) = civil(self.seconds(self.now_ns));
        Some(
            State::new()
                .set("audio_power", pin(1))
                .set("usb_a_5v", pin(2))
                .set("amplifier", pin(3))
                .set("usb_c_5v", pin(4))
                .set("grove", pin(5))
                .set("touch_reset", pin(8))
                .set("lcd_power", pin(10))
                .set("lcd_reset", pin(11))
                .set("l3b", pin(12))
                .set("backlight_percent", backlight)
                .set("pwm_hz", ioe.u16_at(ioe::PWM_FREQ))
                .set(
                    "clock",
                    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z"),
                )
                .set("switched_off", self.off),
        )
    }
}

impl Chips {
    /// The clock's seconds at `now_ns`.
    fn seconds(&self, now_ns: u64) -> u64 {
        self.epoch + now_ns.saturating_sub(self.clock_ns) / 1_000_000_000
    }

    /// The expander's inputs: an output reads its level, an input low (the card detect, IO13:
    /// a card in the slot).
    fn expander_inputs(chip: &mut Chip) {
        let level = chip.u16_at(ioe::OUT) & chip.u16_at(ioe::MODE);
        chip.regs[ioe::IN as usize..ioe::IN as usize + 2].copy_from_slice(&level.to_le_bytes());
    }

    /// The time registers from the clock, before a transaction.
    fn clock_to_registers(&mut self, index: usize) {
        let (y, mo, d, h, mi, s, wday) = civil(self.seconds(self.now_ns));
        let regs = &mut self.chips[index].regs;
        let at = rtc::TIME as usize;
        regs[at..at + 7].copy_from_slice(&[
            bcd(s),
            bcd(mi),
            bcd(h),
            1 << wday,
            bcd(d),
            bcd(mo),
            bcd((y % 100) as u8),
        ]);
    }

    /// The clock from the time registers the firmware wrote (a date it cannot hold is ignored).
    fn registers_to_clock(&mut self, index: usize) {
        let regs = &self.chips[index].regs;
        let at = rtc::TIME as usize;
        let (s, mi, h) = (
            from_bcd(regs[at] & 0x7F),
            from_bcd(regs[at + 1] & 0x7F),
            from_bcd(regs[at + 2] & 0x3F),
        );
        let (d, mo, y) = (
            from_bcd(regs[at + 4] & 0x3F),
            from_bcd(regs[at + 5] & 0x1F),
            from_bcd(regs[at + 6]),
        );
        if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 59 {
            return;
        }
        let days = days_from_civil(2000 + i64::from(y), u32::from(mo), u32::from(d));
        let seconds = days * 86_400 + i64::from(h) * 3600 + i64::from(mi) * 60 + i64::from(s);
        if let Ok(seconds) = u64::try_from(seconds) {
            self.epoch = seconds;
            self.clock_ns = self.now_ns;
        }
    }
}

fn bcd(v: u8) -> u8 {
    ((v / 10) << 4) | (v % 10)
}

fn from_bcd(v: u8) -> u8 {
    (v >> 4) * 10 + (v & 0x0F)
}

/// Days since 1970-01-01 of a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = i64::from((m + 9) % 12);
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The civil date and time of `seconds` since 1970: year, month, day, hour, minute, second,
/// weekday (0 Sunday).
fn civil(seconds: u64) -> (u32, u8, u8, u8, u8, u8, u8) {
    let days = (seconds / 86_400) as i64;
    let rest = seconds % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let y = (yoe + era * 400 + i64::from(m <= 2)) as u32;
    // 1970-01-01 was a Thursday.
    let wday = ((days + 4).rem_euclid(7)) as u8;
    (
        y,
        m,
        d,
        (rest / 3600) as u8,
        (rest / 60 % 60) as u8,
        (rest % 60) as u8,
        wday,
    )
}

esp_part::export_part!(Chips, buffer = 512);

#[cfg(test)]
mod tests {
    use super::*;

    fn chips() -> Chips {
        let mut c = Chips::default();
        let pins = [(SCL, 9), (SDA, 11)]
            .iter()
            .map(|(n, p)| (n.to_string(), *p))
            .collect();
        c.configure(&PartConfig {
            pins,
            ..Default::default()
        });
        c
    }

    fn xfer(c: &mut Chips, addr: u8, write: &[u8], read_len: u32) -> Option<Vec<u8>> {
        let i2c = I2cTransaction {
            addr: u32::from(addr),
            write: write.to_vec(),
            read_len,
            ..Default::default()
        };
        let reply = c
            .on_bus(&BusRequest {
                op: Some(bus_request::Op::I2c(i2c)),
                ..Default::default()
            })
            .unwrap();
        reply.ack.then_some(reply.data)
    }

    #[test]
    fn optional_base_reports_a_charge_on_usb() {
        let mut c = chips();
        assert_eq!(xfer(&mut c, INA226, &[], 0), None);
        let mut config = PartConfig::default();
        config.pins.insert(BASE.to_owned(), 1);
        c.configure(&config);
        assert_eq!(xfer(&mut c, PMIC, &[pmic::SOURCE], 1), Some(vec![5]));
        assert_eq!(xfer(&mut c, INA226, &[0xfe], 2), Some(vec![0x54, 0x49]));
        assert_eq!(xfer(&mut c, INA226, &[1], 2), Some(vec![0xfa, 0x60]));
    }

    #[test]
    fn the_expander_is_found_at_0x6f_only() {
        let mut c = chips();
        assert_eq!(xfer(&mut c, IOE, &[ioe::REV], 1), Some(vec![b'A']));
        assert_eq!(xfer(&mut c, 0x4F, &[ioe::REV], 1), None);
        assert_eq!(xfer(&mut c, 0x50, &[], 0), None);
    }

    #[test]
    fn the_expanders_settings_read_back_and_its_card_detect_reads_low() {
        let mut c = chips();
        // IO13 (bit 12) an input with its pull-up, IO12 (bit 11) an output, high.
        xfer(&mut c, IOE, &[ioe::MODE, 0x00, 0x08], 0);
        xfer(&mut c, IOE, &[ioe::OUT, 0x00, 0x08], 0);
        assert_eq!(xfer(&mut c, IOE, &[ioe::MODE], 2), Some(vec![0x00, 0x08]));
        assert_eq!(xfer(&mut c, IOE, &[ioe::IN], 2), Some(vec![0x00, 0x08]));
        // The backlight: 50 kHz, duty 4095, enabled.
        xfer(&mut c, IOE, &[ioe::PWM_FREQ, 0x50, 0xC3], 0);
        xfer(&mut c, IOE, &[ioe::PWM1, 0xFF, 0x8F], 0);
        let state = c.state().unwrap();
        assert_eq!(state.get("backlight_percent"), Some("100"));
        assert_eq!(state.get("pwm_hz"), Some("50000"));
        assert_eq!(state.get("l3b"), Some("high"));
    }

    #[test]
    fn the_pmic_reads_5_volts_and_remembers_a_power_off() {
        let mut c = chips();
        assert_eq!(xfer(&mut c, PMIC, &[pmic::VIN], 2), Some(vec![0x88, 0x13]));
        xfer(&mut c, PMIC, &[pmic::COMMAND, pmic::OFF], 0);
        assert_eq!(c.state().unwrap().get("switched_off"), Some("true"));
    }

    #[test]
    fn the_clock_keeps_its_time_and_takes_a_new_one() {
        let mut c = chips();
        c.poll(0);
        assert_eq!(
            xfer(&mut c, RTC, &[rtc::TIME], 7),
            Some(vec![0x00, 0x00, 0x12, 1 << 4, 0x17, 0x12, 0x26]),
            "2026-12-17 12:00:00, a Thursday"
        );
        c.poll(61_000_000_000);
        assert_eq!(xfer(&mut c, RTC, &[rtc::TIME], 2), Some(vec![0x01, 0x01]));
        // Set to 2027-01-01 00:00:00 (a Friday).
        xfer(
            &mut c,
            RTC,
            &[rtc::TIME, 0x00, 0x00, 0x00, 1 << 5, 0x01, 0x01, 0x27],
            0,
        );
        assert_eq!(
            c.state().unwrap().get("clock"),
            Some("2027-01-01T00:00:00Z")
        );
    }

    #[test]
    fn the_codec_and_the_imu_say_who_they_are() {
        let mut c = chips();
        assert_eq!(xfer(&mut c, CODEC, &[0xFD], 2), Some(vec![0x83, 0x11]));
        xfer(&mut c, CODEC, &[0xFD, 0x00], 0);
        assert_eq!(
            xfer(&mut c, CODEC, &[0xFD], 1),
            Some(vec![0x83]),
            "read-only"
        );
        assert_eq!(xfer(&mut c, IMU, &[0x0F], 1), Some(vec![0x6A]));
        assert_eq!(xfer(&mut c, ADC, &[], 0), Some(vec![]));
    }

    #[test]
    fn civil_dates_round_trip() {
        for seconds in [0, 951_782_400, DEFAULT_EPOCH, 4_102_444_800] {
            let (y, m, d, h, mi, s, _) = civil(seconds);
            let days = days_from_civil(i64::from(y), u32::from(m), u32::from(d));
            assert_eq!(
                days * 86_400 + i64::from(h) * 3600 + i64::from(mi) * 60 + i64::from(s),
                seconds as i64
            );
        }
    }
}
