//! Saitek Open Systems Architecture parallel expansion bus. Pin levels and
//! module maps follow MAME devices/bus/saitek_osa (BSD-3-Clause, Dirk Best, hap).
//! The host and the module each run their own ROM. Both CPUs, the game
//! state and the wire states belong to the same takeback snapshot.
use crate::{
    cpu::{h8, m65, sparclite},
    follow::Halt,
    hd44780::Hd44780,
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Module {
    MaestroA,
    Maestro,
    Analyst,
    BruteForce,
    Sparc,
}
impl Module {
    /// Select hardware by machine ID, including modules that share an archive.
    pub fn of_set(set: &str) -> Option<Self> {
        Some(match set {
            "osa_maestroa" | "osa_maestroa2" => Self::MaestroA,
            "osa_maestro" | "osa_maestrob1" | "osa_maestrob2" | "osa_maestrob3"
            | "osa_maestroc1" | "osa_maestroc2" | "osa_maestroc3" | "osa_maestrod2"
            | "osa_maestrodp" | "osa_maestrodpp" => Self::Maestro,
            "osa_analystb" | "osa_analystc1" | "osa_analystc2" | "osa_analystc3"
            | "osa_analystd1" | "osa_analyst" | "osa_analystdp" | "osa_analystdpp" => Self::Analyst,
            "osa_bforce" => Self::BruteForce,
            "osa_sparc" | "osa_sparc512a" => Self::Sparc,
            _ => return None,
        })
    }
    fn rom_len(self) -> usize {
        match self {
            Self::MaestroA | Self::BruteForce => 0x8000,
            Self::Sparc => 0x40000,
            _ => 0x10000,
        }
    }
    // Clock units of 500 kHz. The H8/325 divides its 20 MHz crystal by two.
    fn rate(self) -> u32 {
        match self {
            Self::MaestroA => 12,
            Self::BruteForce => 20,
            Self::Sparc => 40,
            _ => 16,
        }
    }
}

#[derive(Clone, Default, Debug, PartialEq, Eq)]
struct Lines {
    host_data: u8,
    module_data: u8,
    ack_pin: bool,
    rts: bool,
    ack: bool,
    strobe: bool,
    gate: bool,
    falling: bool,
    power: bool,
    requests: u64,
}

impl Lines {
    // The host ACK output and module RTS feed an SR latch. Equal
    // input levels preserve the last output.
    fn handshake(&mut self) {
        if self.ack_pin != self.rts {
            self.ack = !self.ack_pin;
        }
    }
    fn rts(&mut self, high: bool) {
        if !high && self.rts {
            self.requests += 1;
        }
        self.rts = high;
        self.handshake();
    }
    fn is3(&self) -> bool {
        !(self.gate && self.strobe)
    }
    fn drive_strobe(&mut self, strobe: bool, gate: bool) {
        let prev = self.is3();
        self.strobe = strobe;
        self.gate = gate;
        self.falling |= prev && !self.is3();
    }
    fn host_control(&mut self, p5: u8) {
        self.power = p5 & 1 != 0;
        self.drive_strobe(self.strobe, p5 & 8 != 0);
        self.ack_pin = p5 & 32 != 0;
        self.handshake();
    }
}

#[derive(Clone)]
struct Maestro {
    extension: Option<Arc<[u8]>>,
    lines: Lines,
    rom: Arc<[u8; 65536]>,
    ram: Box<[u8; 0x2000]>,
    banks: Option<Box<[u8; 0x2000]>>,
    lcd: Option<Box<Hd44780>>,
    latch: u8,
    control: u8,
    // XOR A15 with this mask to select the lower or upper 32 KiB.
    rom_bank: u16,
}

impl Maestro {
    fn new(model: Module, rom: &[u8]) -> Self {
        let mut lines = Lines {
            module_data: 0xff,
            ..Default::default()
        };
        lines.rts(true);
        Self {
            lines,
            extension: None,
            rom: crate::r65c02::image(&[(0, rom)]),
            ram: Box::new([0; 0x2000]),
            banks: (model != Module::MaestroA).then(|| Box::new([0; 0x2000])),
            lcd: (model == Module::Analyst).then(Box::default),
            latch: 255,
            control: 0,
            rom_bank: 0x8000,
        }
    }
    fn bank(&self, addr: usize) -> usize {
        (addr - 0x2800) + ((usize::from(self.control) & 2) << 11)
    }
    fn drive(&mut self) {
        self.lines.module_data = if self.control & 8 != 0 {
            self.latch
        } else {
            255
        };
    }
}

impl m65::Bus for Maestro {
    #[inline(always)]
    fn fetch(&mut self, addr: u16) -> u8 {
        if addr >= 0x8000 {
            self.rom[usize::from(addr ^ self.rom_bank)]
        } else {
            self.fetch_slow(addr)
        }
    }
    #[inline(always)]
    fn fetch_arg(&mut self, addr: u16) -> u8 {
        self.fetch(addr)
    }
    #[inline(always)]
    fn fetch_pair(&mut self, addr: u16, next: u16) -> u16 {
        if addr >= 0x8000 && next != 0 {
            u16::from_le_bytes([
                self.rom[usize::from(addr ^ self.rom_bank)],
                self.rom[usize::from(next ^ self.rom_bank)],
            ])
        } else {
            u16::from_le_bytes([self.fetch_slow(addr), self.fetch_slow(next)])
        }
    }
    #[inline(always)]
    fn read(&mut self, addr: u16) -> u8 {
        if addr < 0x2000 {
            self.ram[usize::from(addr)]
        } else if addr >= 0x8000 {
            self.rom[usize::from(addr ^ self.rom_bank)]
        } else {
            self.read_io(addr)
        }
    }
    #[inline(always)]
    fn write(&mut self, addr: u16, data: u8) {
        if addr < 0x2000 {
            self.ram[usize::from(addr)] = data;
        } else {
            self.write_io(addr, data);
        }
    }
}

impl Maestro {
    // RAM execution and wraparound are rare. Share the fallback across
    // opcodes to keep the common ROM path small.
    #[inline(never)]
    fn fetch_slow(&mut self, addr: u16) -> u8 {
        m65::Bus::read(self, addr)
    }

    #[inline(never)]
    fn read_io(&mut self, address: u16) -> u8 {
        let a = usize::from(address);
        match a {
            0x2200..=0x23ff => {
                self.lines.rts(false);
                self.lines.rts(true);
                0xff
            }
            0x2400..=0x25ff => self.lines.host_data,
            0x2600..=0x27ff => u8::from(!self.lines.ack) << 7,
            0x2800..=0x37ff => self.banks.as_ref().map_or(255, |ram| ram[self.bank(a)]),
            // Maestro A has an 8 KiB KSO socket. On Maestro B and later
            // and the Analyst, control bit 1 selects an EGR half alongside RAM.
            0x4000..=0x7fff => {
                let bank = usize::from(self.control & 2) << 13;
                self.extension
                    .as_ref()
                    .and_then(|rom| rom.get(bank | (a & 0x3fff)))
                    .copied()
                    .unwrap_or(0xff)
            }
            0x3800..=0x3fff => self.lcd.as_mut().map_or(255, |lcd| lcd.read(a & 1 != 0)),
            _ => 255,
        }
    }
    #[inline(never)]
    fn write_io(&mut self, address: u16, data: u8) {
        let a = usize::from(address);
        match a {
            0x2400..=0x25ff => {
                self.latch = data;
                self.drive();
            }
            0x2600..=0x27ff => {
                self.control = if self.banks.is_none() {
                    data & 12
                } else {
                    data
                };
                self.drive();
                self.rom_bank = u16::from(self.control & 1 ^ 1) << 15;
                self.lines.drive_strobe(data & 4 != 0, self.lines.gate);
            }
            0x2800..=0x37ff => {
                let at = self.bank(a);
                if let Some(ram) = &mut self.banks {
                    ram[at] = data;
                }
            }
            0x3800..=0x3fff => {
                if let Some(lcd) = &mut self.lcd {
                    lcd.write(a & 1 != 0, data);
                }
            }
            _ => (),
        }
    }
}

#[derive(Clone)]
struct BruteForce {
    lines: Lines,
    bank: usize,
    ram: Box<[u8]>,
}
impl h8::Board for BruteForce {
    #[cfg(feature = "h8-jit")]
    fn mapped_ram(&mut self) -> Option<&mut [u8]> {
        // P6 changes the bank. Every port write returns to the interpreter
        // before any further use of this borrow.
        Some(&mut self.ram[self.bank..self.bank + 0x4000])
    }
    #[cfg(feature = "h8-jit")]
    fn input_pins(&self) -> Option<[u8; 3]> {
        Some([self.lines.host_data >> 4, 255, u8::from(self.lines.ack)])
    }
    fn read_port(&mut self, _: u64, port: u8) -> u8 {
        match port {
            4 => self.lines.host_data & 15,
            5 => self.lines.host_data >> 4,
            7 => u8::from(self.lines.ack),
            _ => 255,
        }
    }
    fn write_port(&mut self, _: u64, port: u8, value: u8, _: u8) {
        match port {
            4 => self.lines.module_data = (self.lines.module_data & 0xf0) | (value & 15),
            5 => {
                self.lines.module_data = (self.lines.module_data & 15) | (value << 4);
                self.lines.rts(value & 16 != 0);
                self.lines.drive_strobe(value & 32 != 0, self.lines.gate);
            }
            6 => self.bank = usize::from(value & 15) << 14,
            _ => (),
        }
    }
    fn read(&mut self, _: u64, addr: u16) -> u8 {
        if (0x8000..0xc000).contains(&addr) {
            self.ram[self.bank | usize::from(addr & 0x3fff)]
        } else {
            255
        }
    }
    fn write(&mut self, _: u64, addr: u16, value: u8) {
        if (0x8000..0xc000).contains(&addr) {
            self.ram[self.bank | usize::from(addr & 0x3fff)] = value;
        }
    }
}

impl sparclite::Port for Lines {
    #[cfg(feature = "sparc-jit")]
    fn pins(&self) -> (u32, u32) {
        (
            u32::from(self.strobe) << 8 | u32::from(self.rts) << 9,
            u32::from(self.ack_pin) << 8,
        )
    }
    #[cfg(feature = "sparc-jit")]
    fn finish(&mut self, output: u32, input: u32, events: u32) {
        self.module_data = if output & 1024 == 0 {
            output as u8
        } else {
            255
        };
        self.strobe = output & 256 != 0;
        self.rts = output & 512 != 0;
        self.falling |= self.gate && events & 1 != 0;
        self.requests += u64::from(events >> 1);
        self.ack = input & 256 != 0;
    }
    fn input(&self) -> u32 {
        u32::from(self.host_data) | (u32::from(self.ack) << 8)
    }
    fn output(&mut self, data: u32) {
        self.module_data = if data & 1024 == 0 { data as u8 } else { 255 };
        self.drive_strobe(data & 256 != 0, self.gate);
        self.rts(data & 512 != 0);
    }
}

#[derive(Clone)]
enum Processor {
    Rockwell(m65::Cpu<m65::R65c02>, Maestro),
    Fujitsu(Box<sparclite::Core<Lines>>),
    Hitachi(Box<h8::Core<BruteForce>>),
}

#[derive(Clone)]
pub(crate) struct Slot {
    pub(crate) model: Module,
    processor: Processor,
    host_rate: u32,
    last: u64,
    phase: u32,
    target: u64,
    failed: bool,
    tight_until: u64,
    delivered: bool,
}

impl Slot {
    pub(crate) fn insert(&mut self, data: &[u8]) {
        if let Processor::Rockwell(_, board) = &mut self.processor {
            board.extension = Some(Arc::from(data));
        }
    }

    pub(crate) fn new(model: Module, rom: &[u8], host_hz: u64) -> Option<Self> {
        if rom.len() != model.rom_len() {
            return None;
        }
        let processor = if model == Module::Sparc {
            Processor::Fujitsu(Box::new(sparclite::Core::new(rom, Lines::default())))
        } else if model == Module::BruteForce {
            let board = BruteForce {
                lines: Lines::default(),
                bank: 0,
                ram: vec![0; 0x40000].into_boxed_slice(),
            };
            Processor::Hitachi(Box::new(h8::Core::new(
                h8::Part::H8325,
                rom,
                10_000_000,
                board,
            )))
        } else {
            let mut board = Maestro::new(model, rom);
            let mut cpu = m65::Cpu::new();
            cpu.reset(&mut board);
            Processor::Rockwell(cpu, board)
        };
        Some(Self {
            model,
            processor,
            host_rate: (host_hz / 500_000) as u32,
            last: 0,
            phase: 0,
            target: 0,
            failed: false,
            tight_until: 0,
            delivered: true,
        })
    }

    pub(crate) fn compact(&mut self) {
        if let Processor::Fujitsu(core) = &mut self.processor {
            core.compact();
        }
    }
    fn lines(&mut self) -> &mut Lines {
        match &mut self.processor {
            Processor::Rockwell(_, m) => &mut m.lines,
            Processor::Hitachi(c) => &mut c.board.lines,
            Processor::Fujitsu(c) => &mut c.port,
        }
    }
    pub(crate) fn is3(&self) -> bool {
        self.delivered
    }

    pub(crate) fn requests(&self) -> u64 {
        match &self.processor {
            Processor::Rockwell(_, m) => m.lines.requests,
            Processor::Hitachi(c) => c.board.lines.requests,
            Processor::Fujitsu(c) => c.port.requests,
        }
    }

    // Run up to each host access before changing any pins. Carry the
    // fractional cycle and instruction overshoot across host slices.
    fn sync(&mut self, now: u64) {
        if self.last == now || self.failed {
            return;
        }
        let clocks = (now - self.last) as u32 * self.model.rate() + self.phase;
        self.last = now;
        self.target += u64::from(clocks / self.host_rate);
        self.phase = clocks % self.host_rate;
        match &mut self.processor {
            Processor::Rockwell(cpu, bus) => {
                let budget = self.target.saturating_sub(cpu.cycles()) as u32;
                let mut local = cpu.clone();
                let mut elapsed = 0;
                while elapsed < budget {
                    elapsed += local.step_uncounted(bus);
                }
                local.idle(u64::from(elapsed));
                *cpu = local;
            }
            Processor::Fujitsu(core) => self.failed = core.run_until(self.target).is_err(),
            Processor::Hitachi(core) => self.failed = core.run_until(self.target).is_err(),
        }
    }
    pub(crate) fn control(&mut self, now: u64, p5: u8, renaissance: bool) {
        self.sync(now);
        let ack = self.lines().ack;
        self.lines().host_control(p5);
        if self.lines().ack != ack {
            self.tight_until = now + u64::from(self.host_rate) * 50;
        }
        // NMI-P moved from P52 to P51. Only Maestro A routes it to NMI.
        let pin = if renaissance { 2 } else { 4 };
        let active = p5 & pin == 0;
        match &mut self.processor {
            Processor::Rockwell(cpu, _) if self.model == Module::MaestroA => cpu.set_nmi(active),
            Processor::Rockwell(cpu, _) => cpu.set_irq(active),
            Processor::Hitachi(c) => c.set_irq(0, active),
            Processor::Fujitsu(c) => c.irq = active,
        }
    }
    pub(crate) fn read(&mut self, now: u64) -> u8 {
        self.sync(now);
        self.lines().module_data
    }
    pub(crate) fn write(&mut self, now: u64, data: u8) {
        self.sync(now);
        self.lines().host_data = data;
    }
    // Keep clocks close for 100 microseconds around the handshake.
    // The host still synchronizes every data and control access while idle.
    pub(crate) fn slice(&self) -> u64 {
        if self.last < self.tight_until { 4 } else { 192 }
    }
    // A module may return STB-P to idle before the host's next poll.
    // Deliver the falling IS edge as well as the final level.
    pub(crate) fn poll(&mut self, now: u64) -> Result<Option<(bool, bool)>, Halt> {
        self.sync(now);
        if self.failed {
            return Err(Halt::Crashed);
        }
        let lines = self.lines();
        let edge = std::mem::take(&mut lines.falling);
        let high = lines.is3();
        if edge {
            self.tight_until = now + u64::from(self.host_rate) * 50;
        }
        let changed = edge || high != self.delivered;
        self.delivered = high;
        Ok(changed.then_some((edge, high)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu::{h8::Board, m65::Bus};

    #[test]
    fn opening_and_endgame_sockets_follow_the_control_lines() {
        let mut a = Maestro::new(Module::MaestroA, &[]);
        a.extension = Some(vec![0x31; 0x2000].into());
        a.write(0x2600, 2);
        assert_eq!(a.read(0x4000), 0x31);
        assert_eq!(a.read(0x6000), 0xff);
        for module in [Module::Maestro, Module::Analyst] {
            let mut board = Maestro::new(module, &[]);
            assert_eq!(board.read(0x4000), 0xff);
            let mut data = vec![0x42; 0x8000];
            data[0x4000..].fill(0x7a);
            board.extension = Some(data.into());
            assert_eq!(board.read(0x7fff), 0x42);
            board.write(0x2600, 2);
            assert_eq!(board.read(0x4000), 0x7a);
        }
    }

    #[test]
    fn maestro_revisions_select_the_correct_hardware() {
        for set in ["osa_maestroa", "osa_maestroa2"] {
            let model = Module::of_set(set).expect("A module");
            assert_eq!(model, Module::MaestroA);
            assert_eq!((model.rate(), model.rom_len()), (12, 0x8000));
        }
        for set in [
            "osa_maestrob1",
            "osa_maestrob2",
            "osa_maestrob3",
            "osa_maestroc1",
            "osa_maestroc2",
            "osa_maestroc3",
            "osa_maestro",
            "osa_maestrod2",
            "osa_maestrodp",
            "osa_maestrodpp",
        ] {
            let model = Module::of_set(set).expect("B, C or D module");
            assert_eq!(model, Module::Maestro);
            assert_eq!((model.rate(), model.rom_len()), (16, 0x10000));
        }
        assert_eq!(Module::of_set("osa_maestrox"), None);
    }

    #[test]
    fn analyst_revisions_keep_the_lcd_even_when_sharing_maestro_roms() {
        let chips = vec![0; 0x10000];
        for (set, archive) in [
            ("osa_analystb", "osa_analystb"),
            ("osa_analystc1", "osa_maestroc1"),
            ("osa_analystc2", "osa_maestroc2"),
            ("osa_analystc3", "osa_maestroc3"),
            ("osa_analystd1", "osa_maestro"),
            ("osa_analyst", "osa_analyst"),
            ("osa_analystdp", "osa_maestrodp"),
            ("osa_analystdpp", "osa_maestrodpp"),
        ] {
            assert_eq!(crate::rom::archive_set(set), archive);
            let model = Module::of_set(set).expect(set);
            assert_eq!(model, Module::Analyst);
            assert_eq!((model.rate(), model.rom_len()), (16, 0x10000));
            let mut board = Maestro::new(model, &chips);
            board.write(0x3800, 0x80);
            board.write(0x3801, b'A');
            assert_eq!(board.read(0x3800), 1);
            board.write(0x3800, 0x80);
            assert_eq!(board.read(0x3801), b'A');
        }
        assert_eq!(crate::rom::archive_set("osa_maestrod2"), "osa_analyst");
        let d2 = Module::of_set("osa_maestrod2").expect("D2");
        assert_eq!(Maestro::new(d2, &chips).read(0x3800), 0xff);
        assert_eq!(Module::of_set("osa_analystx"), None);
    }

    #[test]
    fn handshake_holds_on_equal_inputs_and_keeps_short_strobes() {
        let mut lines = Lines::default();
        lines.rts(true);
        lines.host_control(32);
        assert!(lines.ack);
        lines.rts(false);
        assert!(!lines.ack);
        lines.rts(true);
        assert!(!lines.ack);
        lines.host_control(0);
        assert!(lines.ack);
        assert_eq!(lines.requests, 1);

        let mut slot = Slot::new(Module::MaestroA, &vec![0; 0x8000], 3_000_000).expect("A");
        slot.lines().drive_strobe(true, false);
        assert_eq!(slot.poll(0), Ok(None));
        slot.control(0, 8, false);
        slot.lines().drive_strobe(false, true);
        assert_eq!(slot.poll(0), Ok(Some((true, true))));
        assert_eq!(slot.poll(0), Ok(None));
        assert_eq!(slot.slice(), 4);
    }

    #[test]
    fn maestro_mirrors_data_and_switches_rom_and_ram_independently() {
        let mut rom = vec![0x11; 0x10000];
        rom[0x8000] = 0x22;
        let mut m = Maestro::new(Module::Maestro, &rom);
        m.lines.host_data = 0x78;
        m.write(0x25ff, 0xa5);
        assert_eq!(m.lines.module_data, 255);
        m.write(0x2600, 8);
        assert_eq!(m.lines.module_data, 0xa5);
        assert_eq!(m.read(0x2400), 0x78);
        m.write(0x2800, 7);
        m.write(0x1fff, 9);
        assert_eq!(m.fetch(0x8000), 0x11);
        m.write(0x27ff, 1);
        assert_eq!(m.fetch_pair(0x8000, 0x8001), 0x1122);
        m.write(0, 0x67);
        assert_eq!(m.fetch(0), 0x67);
        assert_eq!(m.fetch_pair(0xffff, 0), 0x6711);
        assert_eq!(m.fetch_pair(0x7fff, 0x8000), 0x22ff);
        assert_eq!(m.read(0x2800), 7);
        m.write(0x2600, 2);
        m.write(0x2800, 8);
        assert_eq!(m.read(0x2800), 8);
        assert_eq!(m.read(0x1fff), 9);
        m.write(0x2600, 0);
        assert_eq!(m.read(0x2800), 7);

        let mut a = Maestro::new(Module::MaestroA, &rom[..0x8000]);
        a.write(0x2600, 3);
        assert_eq!(a.fetch(0x8000), 0x11);
        assert_eq!(a.read(0x2800), 255);
        a.read(0x23ff);
        assert_eq!(a.lines.requests, 1);
    }

    #[test]
    fn brute_force_uses_two_nibbles_and_sixteen_ram_banks() {
        let mut b = BruteForce {
            lines: Lines::default(),
            bank: 0,
            ram: vec![0; 0x40000].into_boxed_slice(),
        };
        b.lines.host_data = 0xab;
        assert_eq!(b.read_port(0, 4), 11);
        assert_eq!(b.read_port(0, 5), 10);
        b.write_port(0, 5, 0x35, 255);
        b.write_port(0, 4, 0xf2, 255);
        assert_eq!(b.lines.module_data, 0x52);
        assert!(b.lines.strobe && b.lines.rts);
        assert_eq!(b.read_port(0, 7), 1);
        for bank in 0..16 {
            b.write_port(0, 6, bank, 255);
            b.write(0, 0xbfff, bank);
        }
        for bank in 0..16 {
            b.write_port(0, 6, bank, 255);
            assert_eq!(b.read(0, 0xbfff), bank);
        }
        assert_eq!(b.read(0, 0xc000), 255);
    }

    #[test]
    fn fractional_clocks_survive_slices_and_interrupts_follow_the_host_pin() {
        let mut rom = vec![0xea; 0x10000];
        rom[0x7ffc..0x7ffe].copy_from_slice(&0x8000u16.to_le_bytes());
        let mut a = Slot::new(Module::MaestroA, &rom[..0x8000], 2_500_000).expect("A");
        for now in 1..=1000 {
            a.sync(now);
            assert_eq!(a.target, now * 12 / 5);
        }
        a.control(1000, 0xfb, false);
        let Processor::Rockwell(cpu, _) = &a.processor else {
            panic!("Rockwell")
        };
        assert!(cpu.nmi_pending() && !cpu.irq());
        assert!((2400..=2401).contains(&cpu.cycles()));

        let mut d = Slot::new(Module::Maestro, &rom, 3_000_000).expect("D");
        for (port, irq) in [(0xfb, false), (0xfd, true), (0xff, false)] {
            d.control(0, port, true);
            let Processor::Rockwell(cpu, _) = &d.processor else {
                panic!("Rockwell")
            };
            assert_eq!(cpu.irq(), irq);
            assert!(!cpu.nmi_pending());
        }
    }
}
