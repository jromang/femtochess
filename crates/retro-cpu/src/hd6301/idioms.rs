//! Loops of the machines' programs, run whole iterations at a time.

use super::{Bus, Cpu, Run, Z, exec::CYCLES};

impl Cpu {
    /// Execute a read-only stretch of ROM between two observable events.
    /// Only private RAM may supply operands. If a back edge reproduces
    /// the complete register state, whole laps are interchangeable until
    /// the next timer, interrupt or board deadline.
    pub(crate) fn poll_rom<B: Bus>(
        &mut self,
        bus: &mut B,
        (base, rom): (u32, &[u8]),
        budget: u32,
    ) -> u32 {
        if self.pending != 0
            || self.run != Run::Running
            || self.t2cnt_written
            || base < u32::from(self.internal_end)
        {
            return 0;
        }
        let limit = self
            .timer2_due()
            .min(self.next_event.saturating_sub(self.counter))
            .saturating_sub(1)
            .min(u64::from(budget)) as u32;
        let start = (self.pc, self.a, self.cc);
        let mut used = 0;
        while used < limit {
            let at = u32::from(self.pc).wrapping_sub(base) as usize;
            let Some(&[op, arg, addr]) = rom.get(at..).and_then(|b| b.first_chunk::<3>()) else {
                break;
            };
            if self.pc > 0xfffc {
                break;
            }
            let mut next = self.pc + 2;
            let cost = u32::from(CYCLES[usize::from(op)]);
            if cost > limit - used {
                break;
            }
            match op {
                0x09 if [arg, addr] == [0x26, 0xfd] => {
                    // DEX / BNE back. Never fold the last decrement to zero.
                    let period = cost + u32::from(CYCLES[0x26]);
                    let n = ((limit - used) / period).min(u32::from(self.x.wrapping_sub(1)));
                    if n == 0 {
                        break;
                    }
                    self.x = self.x.wrapping_sub(n as u16);
                    self.cc &= !Z;
                    used += n * period;
                    break;
                }
                0x20..=0x2f => {
                    if self.branch_taken(op) {
                        next = next.wrapping_add_signed(i16::from(arg as i8));
                    }
                }
                0x7b | 0x96 | 0x9a => {
                    let a = u16::from(if op == 0x7b { addr } else { arg });
                    if !(self.ram_start..self.internal_end).contains(&a) {
                        break;
                    }
                    let data = self.ram[usize::from(a - self.ram_start)];
                    if op == 0x7b {
                        next += 1;
                        self.logic(data & arg);
                    } else {
                        self.a = self.logic(if op == 0x96 { data } else { data | self.a });
                    }
                }
                0x81 => {
                    self.sub8(self.a, arg, 0);
                }
                0x85 => {
                    self.logic(self.a & arg);
                }
                _ => break,
            }
            self.pc = next;
            used += cost;
            if (self.pc, self.a, self.cc) == start {
                used = limit - limit % used;
                break;
            }
        }
        if used != 0 {
            self.advance(bus, used);
        }
        used
    }
}
