//! Mephisto RISC 1 MB / II. The banked G65SC02 front panel downloads
//! the engine to an ARM2 using the ChessMachine's four-wire interface.
//! Hardware references: MAME hegenerglaser/risc.cpp, machine/chessmachine.cpp
//! (BSD-3-Clause, hap and Sandro Ronco).
use super::{
    Bitboard, Chess, Clocked, Halt, Hands, Io, Io65, Key, Mem, Memory, ModularKey, Move, Position,
    Role, SensorBoard, Shown, Square, move_from_to, sensors, shown_promotion,
};
use crate::{
    bus65,
    cpu::arm,
    cpu::m65::{Cpu, G65sc02},
    opponent::Program,
    rom::VerifiedSet,
};

models! {
    pub(crate) enum Model {
        Risc = "mrisc" | "mrisca" | "mrisc2",
    }
}

#[derive(Clone, Default)]
struct Link {
    input: u8,
    output: u8,
}
impl arm::Port for Link {
    #[cfg(feature = "arm-jit")]
    fn latch(&self) -> u8 {
        self.input | self.output << 1
    }
    #[cfg(feature = "arm-jit")]
    fn set_latch(&mut self, value: u8) {
        self.output = value >> 1 & 1
    }
    fn read(&mut self, a: u32) -> u32 {
        if (0x400000..0x800000).contains(&a) {
            u32::from(self.input)
        } else {
            0
        }
    }
    fn write(&mut self, a: u32, x: u32, mask: u32) {
        if (0x400000..0x800000).contains(&a) && mask & 1 != 0 {
            self.output = x as u8 & 1;
        }
    }
}
#[derive(Clone)]
struct Module {
    panel: Io,
    arm: arm::Core<Link>,
    reset: bool,
    failed: bool,
    until: u64,
}
impl Module {
    // Neither side can observe the other between latch accesses. Advance
    // just before each exchange and carry any instruction overshoot.
    fn sync(&mut self, host: u64) {
        let now = host * 28 / 5;
        if self.reset {
            self.until = now;
        } else if now > self.until {
            match self.arm.run((now - self.until) as u32) {
                Ok(cost) => self.until += u64::from(cost),
                Err(_) => self.failed = true,
            }
        }
    }
}
impl Io65 for Module {
    fn read(&mut self, mem: &mut Mem<'_>, a: u16) -> u8 {
        match a {
            0x3c00 => {
                self.sync(mem.pins.now());
                self.arm.io.output
            }
            0x3400..=0x3407 => 0,
            _ => self.panel.read(mem, a),
        }
    }
    fn write(&mut self, mem: &mut Mem<'_>, a: u16, v: u8) {
        match a {
            0x3800 => {
                self.sync(mem.pins.now());
                if !self.reset && v & 2 != 0 {
                    self.arm.reset();
                }
                self.reset = v & 2 != 0;
                self.arm.io.input = v & 0x81;
                self.arm.fiq = v & 128 != 0;
            }
            0x3406 | 0x3407 => {
                self.panel.set_latch(a, v);
                mem.map.upper_rom((self.panel.latch >> 6) ^ 1);
            }
            _ => self.panel.write(mem, a, v),
        }
    }
}
#[derive(Clone)]
pub(crate) struct Machine {
    host: Cpu<G65sc02>,
    mem: Memory,
    module: Module,
    tick: u64,
}
impl Machine {
    pub(crate) fn new(_: Model, set: &VerifiedSet) -> Self {
        let (host, prom) = set.bytes().split_at(0x20000);
        let boot = (0..128).map(|i| prom[(i & 3) * 32 + i / 4]).collect();
        let mut mem = Memory::new(host.into(), 8192);
        mem.map.ram(0, 0x1fff, usize::from);
        mem.map.rom(0x4000, 0xffff, usize::from);
        mem.pins.hold_irq = true;
        let mut module = Module {
            panel: Io::new(super::Model::Polgar),
            arm: arm::Core::new(arm::Board::Module, boot, Link::default()),
            reset: true,
            failed: false,
            until: 0,
        };
        let mut host = Cpu::new();
        host.reset(&mut mem.bus(&mut module));
        Self {
            mem,
            module,
            host,
            tick: 4096,
        }
    }
    fn advance(&mut self, s: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.host.cycles() + (s * 2_500_000.).round() as u64;
        while self.host.cycles() < end {
            if stop() {
                return Err(Halt::Stopped);
            }
            self.mem.pins.deadline = end.min(self.tick);
            if !bus65::run_banked(&mut self.host, &mut self.mem.bus(&mut self.module)) {
                return Err(Halt::Crashed);
            }
            let now = self.host.cycles();
            self.module.sync(now);
            if self.module.failed {
                return Err(Halt::Crashed);
            }
            if now >= self.tick {
                self.mem.pins.set_irq(true);
                self.tick += 4096;
            }
        }
        Ok(())
    }
}
impl Program for Machine {
    type Model = Model;
    type Level = ();

    /// `Level`: `default`, the one it is switched on at: no other is set here.
    fn level(&self, text: &str) -> Option<()> {
        (text.trim() == "default").then_some(())
    }
    fn first_level(&self) {}
    fn begin(&mut self, (): (), stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.advance(10., stop)
    }
}
impl Clocked for Machine {
    fn run(&mut self, s: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.advance(s, stop)
    }
    fn seconds(&self) -> f64 {
        self.host.cycles() as f64 / 2_500_000.
    }
}
impl Hands for Machine {
    fn compact(&mut self) {
        self.module.arm.compact();
    }
    fn play(&mut self, p: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        sensors::play(self, p, m, stop)
    }
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(ModularKey::Ent, 1., stop)
    }
    fn answer_within(&mut self, p: &Chess, t: f64, stop: &dyn Fn() -> bool) -> Option<Shown> {
        sensors::answer(self, p, t, stop)
    }
}
impl SensorBoard for Machine {
    fn press(&mut self, key: ModularKey, s: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let k = match key {
            ModularKey::Ent => Key::Ent,
            ModularKey::Cl => Key::Cl,
            ModularKey::E5 => Key::Queen,
            ModularKey::D4 => Key::Rook,
            ModularKey::C3 => Key::Bishop,
            ModularKey::B2 => Key::Knight,
            _ => return Err(Halt::Stopped),
        };
        self.module.panel.keys = k.bit();
        let result = self.advance(s * 2. / 3., stop);
        self.module.panel.keys = 0;
        result?;
        self.advance(s / 3., stop)
    }
    fn set_square(
        &mut self,
        sq: Square,
        put: bool,
        s: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.module.panel.occupied.set(sq, put);
        self.advance(s, stop)
    }
    fn display_text(&self) -> String {
        self.module.panel.lcd.text(0)
    }
    fn display(&self) -> [u8; 4] {
        [0; 4]
    }
    fn promotion_pages(&self) -> Option<(&'static [ModularKey], ModularKey, ModularKey)> {
        None
    }
    fn promotion_key(&self, role: Role) -> ModularKey {
        match role {
            Role::Rook => ModularKey::D4,
            Role::Bishop => ModularKey::C3,
            Role::Knight => ModularKey::B2,
            _ => ModularKey::E5,
        }
    }
    fn promotion_entered(&self) -> bool {
        false
    }
    fn settle(&self) -> f64 {
        1.
    }
    fn shown_move(&mut self, p: &Chess) -> Option<Move> {
        let lit = Bitboard(std::mem::take(&mut self.module.panel.lit));
        let from = (lit & p.us()).single_square()?;
        let to = lit.without(from).single_square()?;
        move_from_to(p, from, to, shown_promotion(&self.module.panel.lcd.line(1)))
    }
}
