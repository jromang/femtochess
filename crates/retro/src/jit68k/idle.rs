//! Some programs poll by yielding between tasks with TRAP and RTE.
//! Observe one period in private memory. A complete CPU and RAM fixed
//! point can be repeated until the next event without simulating it again.
use super::{Bus68k, Cpu};
use crate::bus68k::{Io68k, Pins};
use m68k::{IackResponse, Size};

#[derive(Default)]
struct Outside(bool);
impl Io68k for Outside {
    fn read(&mut self, _: &mut Pins, _: u32, _: Size) -> u32 {
        self.0 = true;
        0
    }
    fn write(&mut self, _: &mut Pins, _: u32, _: Size, _: u32) {
        self.0 = true;
    }
    fn iack(&mut self, _: &mut Pins, _: u8) -> IackResponse {
        self.0 = true;
        IackResponse::Autovector
    }
}

pub(super) fn fold(cpu: &Cpu, bus: &Bus68k<'_>, left: u32) -> Option<(u32, u32)> {
    if left < 4096 || bus.pins.ipl != 0 || !super::eligible(cpu, bus) {
        return None;
    }
    let mut ram = Vec::new();
    ram.try_reserve_exact(bus.ram.len()).ok()?;
    ram.extend_from_slice(bus.ram);
    let mut probe = cpu.clone();
    let mut outside = Outside::default();
    let mut pins = Pins::default();
    let mut copy = Bus68k::new(bus.mask, &mut pins, &mut outside)
        .rom(0, bus.rom, bus.rom_wait)
        .ram(bus.ram_base, &mut ram, bus.ram_wait);
    let mut elapsed = 0;
    for steps in 1..=96 {
        elapsed += probe.step(&mut copy) + std::mem::take(&mut copy.pins.waits);
        if elapsed >= left || probe.halted || probe.stopped {
            break;
        }
        if probe.pc == cpu.pc {
            if probe != *cpu
                || outside.0
                || elapsed == 0
                || !super::region::unchanged(bus.ram, &ram)
            {
                return None;
            }
            let n = left / elapsed;
            return Some((n * elapsed, n * steps));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use m68k::Model;

    #[test]
    fn only_a_closed_period_can_be_skipped() {
        let mut cpu = Cpu::new(Model::M68020);
        let mut pins = Pins::default();
        let mut outside = Outside::default();
        let mut ram = vec![0; 0x8000];
        let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut outside)
            .rom(0, &[0x60, 0xfe], 0) // BRA.S to itself
            .ram(0x400000, &mut ram, 0);
        cpu.pc = 0;
        let period = cpu.step(&mut bus);
        let start = cpu.clone();
        let n = 8193 / period;
        assert_eq!(fold(&cpu, &bus, 8193), Some((n * period, n)));
        assert_eq!(cpu, start);
        bus.pins.ipl = 2;
        assert_eq!(fold(&cpu, &bus, 8193), None);
        bus.pins.ipl = 0;
        // MOVE.B D0,(A0) / BRA.S back. Neither the trial store nor an
        // access outside primary memory can reach the real device.
        let bus = Bus68k::new(u32::MAX, &mut pins, &mut outside)
            .rom(0, &[0x10, 0x80, 0x60, 0xfc], 0)
            .ram(0x400000, &mut ram, 0);
        cpu.d[0] = 1;
        cpu.a[0] = 0x400000;
        assert_eq!(fold(&cpu, &bus, 8193), None);
        assert_eq!(bus.ram[0], 0);
        cpu.a[0] = 0x800000;
        assert_eq!(fold(&cpu, &bus, 8193), None);
        assert!(!outside.0);
    }
}
