//! Against the mos6502 crate, instruction by instruction.

use super::*;

// ---- Against the mos6502 crate ----

/// The `mos6502` crate's bus: the same memory, every access logged, the lines it polls.
#[derive(Clone, Default)]
struct TheirBus {
    mem: Vec<u8>,
    log: Vec<Access>,
    irq: bool,
    nmi: bool,
}

impl mos6502::memory::Bus for TheirBus {
    fn get_byte(&mut self, address: u16) -> u8 {
        self.log.push(Access::Read(address));
        self.mem[usize::from(address)]
    }

    fn set_byte(&mut self, address: u16, value: u8) {
        self.log.push(Access::Write(address, value));
        self.mem[usize::from(address)] = value;
    }

    fn irq_pending(&mut self) -> bool {
        self.irq
    }

    fn nmi_pending(&mut self) -> bool {
        self.nmi
    }
}

/// How a step of the two cores differed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Difference {
    /// One took an interrupt after the instruction, the other did not.
    Interrupt,
    /// The registers after the step (the flags among them).
    Registers,
    /// Only the flags.
    Flags,
    /// The same accesses in another order.
    Order,
    /// Other accesses.
    Accesses,
    /// Other cycles.
    Cycles,
}

/// The key of a difference that comes from an interrupt's entry, not from an opcode.
const ENTRY: u16 = 0x100;

const CMOS: &[&str] = &["g65sc02", "r65c02", "w65c02s"];
const ALL: &[&str] = &["m6502", "g65sc02", "r65c02", "w65c02s"];

/// A difference between `mos6502` 0.10.1 and this core, checked against MAME's source (which
/// this core follows).
struct Known {
    /// The models (MAME's names) it shows on.
    models: &'static [&'static str],
    /// The opcodes ([`ENTRY`] for an interrupt's entry).
    ops: &'static [u16],
    /// Only in decimal mode.
    decimal: bool,
    kinds: &'static [Difference],
    /// MAME's behaviour, then `mos6502`'s.
    why: &'static str,
}

/// Everything `mos6502` does otherwise, as the differential test finds it. Not seen there:
/// MAME's R65C02 has WAI and STP, `mos6502`'s runs the NMOS's SBX and DCP at `$CB` and
/// `$DB` (the test stops at WAI and STP).
const KNOWN: &[Known] = &[
    Known {
        models: ALL,
        ops: &[0x20],
        decimal: false,
        kinds: &[Difference::Order],
        why: "JSR: MAME (`jsr_adr`) reads the low byte, the stack, pushes, then reads the high \
              byte; mos6502 reads both bytes first",
    },
    Known {
        models: ALL,
        ops: &[0x00, 0x40],
        decimal: false,
        kinds: &[Difference::Interrupt],
        why: "BRK, RTI: MAME looks at an IRQ with the I flag they leave (only CLI, SEI and \
              PLP change it after the prefetch); mos6502 with the I flag from before them",
    },
    Known {
        models: &["m6502"],
        ops: &[
            0x13, 0x1b, 0x1e, 0x1f, 0x33, 0x3b, 0x3e, 0x3f, 0x53, 0x5b, 0x5e, 0x5f, 0x73, 0x7b,
            0x7e, 0x7f, 0xd3, 0xdb, 0xde, 0xdf, 0xf3, 0xfb, 0xfe, 0xff,
        ],
        decimal: false,
        kinds: &[Difference::Cycles],
        why: "read-modify-write abs,X, abs,Y, (zp),Y: MAME's extra cycle is always there (7 \
              and 8 cycles); mos6502 adds one more across a page",
    },
    Known {
        models: CMOS,
        ops: &[0x1e, 0x3e, 0x5e, 0x7e, 0xde, 0xfe],
        decimal: false,
        kinds: &[Difference::Cycles],
        why: "read-modify-write abs,X: MAME's 65C02s take 7 cycles (`asl_c_abx`), its \
              W65C02S 6, 7 across a page (`asl_s_abx`); mos6502 7, 8 across a page",
    },
    Known {
        models: &["m6502"],
        ops: &[
            0x02, 0x12, 0x22, 0x32, 0x42, 0x52, 0x62, 0x72, 0x92, 0xb2, 0xd2, 0xf2,
        ],
        decimal: false,
        kinds: &[
            Difference::Registers,
            Difference::Interrupt,
            Difference::Accesses,
            Difference::Cycles,
        ],
        why: "KIL: MAME (`kil_non`) locks up after 5 cycles, its program counter 2 bytes on, \
              until a reset; mos6502 after 2, 1 byte on, and still takes interrupts",
    },
    Known {
        models: &["m6502"],
        ops: &[0x8b, 0x93, 0x9b, 0x9c, 0x9e, 0x9f, 0xab, 0xbb],
        decimal: false,
        kinds: &[
            Difference::Registers,
            Difference::Flags,
            Difference::Accesses,
        ],
        why: "the unstable undocumented ANE, SHA, SHS, SHY, SHX, LXA, LAS: MAME's \
              (visual6502's) ANE is A AND X AND #, LXA A = X = #, LAS A = value OR $51 and \
              X = $FF; mos6502 has other versions",
    },
    Known {
        models: &["m6502"],
        ops: &[0x6b],
        decimal: true,
        kinds: &[Difference::Registers, Difference::Flags],
        why: "ARR in decimal mode: MAME (`do_arr_d`) adjusts the digits; mos6502 does not",
    },
    Known {
        models: &["m6502"],
        ops: &[
            0x61, 0x63, 0x65, 0x67, 0x69, 0x6d, 0x6f, 0x71, 0x73, 0x75, 0x77, 0x79, 0x7b, 0x7d,
            0x7f, 0xe1, 0xe3, 0xe5, 0xe7, 0xe9, 0xeb, 0xed, 0xef, 0xf1, 0xf3, 0xf5, 0xf7, 0xf9,
            0xfb, 0xfd, 0xff,
        ],
        decimal: true,
        kinds: &[Difference::Flags],
        why: "the NMOS's decimal ADC and SBC (RRA, ISB): MAME (`do_adc_d`, `do_sbc_d`) sets \
              ADC's N and V from the sum before the high digit's adjustment and SBC's flags \
              from the binary difference; mos6502 otherwise, valid BCD operands too",
    },
    Known {
        models: CMOS,
        ops: &[0x61, 0x65, 0x69, 0x6d, 0x71, 0x72, 0x75, 0x79, 0x7d],
        decimal: true,
        kinds: &[Difference::Flags],
        why: "the 65C02's decimal ADC: MAME sets V as the NMOS does (`do_adc_d`); mos6502 \
              from the binary sum",
    },
    Known {
        models: CMOS,
        ops: &[0xe1, 0xe5, 0xe9, 0xed, 0xf1, 0xf2, 0xf5, 0xf9, 0xfd],
        decimal: true,
        kinds: &[Difference::Registers],
        why: "the 65C02's decimal SBC on digits beyond 9: MAME (`do_sbc_cd`) carries the low \
              digit's adjustment into the high one; mos6502 does not (the same on valid BCD)",
    },
    Known {
        models: CMOS,
        ops: &[ENTRY],
        decimal: false,
        kinds: &[Difference::Flags],
        why: "an interrupt's entry on the 65C02: MAME (`brk_c_imp`) clears D; mos6502 does \
              not",
    },
    Known {
        models: CMOS,
        ops: &[0x80],
        decimal: false,
        kinds: &[Difference::Cycles],
        why: "BRA: MAME (`bra_rel`) 3 cycles, 4 across a page; mos6502 one more",
    },
    Known {
        models: CMOS,
        ops: &[0x5c],
        decimal: false,
        kinds: &[Difference::Cycles],
        why: "$5C: MAME's NOP of 8 cycles (`nop_c_aba`); mos6502 9",
    },
    Known {
        models: CMOS,
        ops: &[0xdc, 0xfc],
        decimal: false,
        kinds: &[Difference::Cycles],
        why: "$DC, $FC: MAME's NOPs of 4 cycles (`nop_c_abx`, `nop_s_abx`); mos6502 adds one \
              across a page",
    },
    Known {
        models: &["g65sc02"],
        ops: &[
            0x07, 0x0f, 0x17, 0x1f, 0x27, 0x2f, 0x37, 0x3f, 0x47, 0x4f, 0x57, 0x5f, 0x67, 0x6f,
            0x77, 0x7f, 0x87, 0x8f, 0x97, 0x9f, 0xa7, 0xaf, 0xb7, 0xbf, 0xc7, 0xcb, 0xcf, 0xd7,
            0xdb, 0xdf, 0xe7, 0xef, 0xf7, 0xff,
        ],
        decimal: false,
        kinds: &[
            Difference::Registers,
            Difference::Flags,
            Difference::Accesses,
            Difference::Cycles,
        ],
        why: "the G65SC02 (and W65C02) without the bit instructions: MAME runs these as NOPs \
              of 1 cycle (`nop_c_imp`); mos6502 runs the NMOS's undocumented instructions",
    },
    Known {
        models: &["r65c02", "w65c02s"],
        ops: &[
            0x0f, 0x1f, 0x2f, 0x3f, 0x4f, 0x5f, 0x6f, 0x7f, 0x8f, 0x9f, 0xaf, 0xbf, 0xcf, 0xdf,
            0xef, 0xff,
        ],
        decimal: false,
        kinds: &[Difference::Order, Difference::Cycles],
        why: "BBR, BBS: MAME (`bbr_zpb`) reads the zero page byte (twice) before the offset, \
              and takes 5 cycles, 6 if it branches, 7 across a page; mos6502 reads the offset \
              first and takes 5",
    },
];

/// The known difference that explains `difference` at `op`, if any.
fn known(model: &str, op: u16, decimal: bool, difference: Difference) -> Option<usize> {
    KNOWN.iter().position(|k| {
        k.models.contains(&model)
            && k.ops.contains(&op)
            && (decimal || !k.decimal)
            && k.kinds.contains(&difference)
    })
}

/// The accesses that reach the bus as reads and writes (not the dummy ones).
fn real(log: &[Access]) -> Vec<Access> {
    log.iter()
        .filter_map(|a| match *a {
            Access::Fetch(x) | Access::Arg(x) | Access::Read(x) => Some(Access::Read(x)),
            Access::Write(x, v) => Some(Access::Write(x, v)),
            _ => None,
        })
        .collect()
}

/// Whether `short` is in `long` in order (`long` may have more), the dummy accesses of
/// `long` taken as reads and writes.
fn subsequence(short: &[Access], long: &[Access]) -> bool {
    let mut rest = long.iter().map(|a| match *a {
        Access::Fetch(x) | Access::Arg(x) | Access::Read(x) | Access::DummyRead(x) => {
            Access::Read(x)
        }
        Access::Write(x, v) | Access::DummyWrite(x, v) => Access::Write(x, v),
    });
    short.iter().all(|s| rest.any(|l| l == *s))
}

/// Whether the log ends with an interrupt entry's pushes and vector reads.
fn ends_with_entry(log: &[Access]) -> bool {
    let n = log.len();
    n >= 5
        && matches!(log[n - 5..], [Access::Write(..), Access::Write(..), Access::Write(..), Access::Read(a), Access::Read(b)]
            if (a == VECTOR_IRQ || a == VECTOR_NMI) && b == a + 1)
}

/// What the differential test found: the differences by (opcode or [`ENTRY`], decimal mode,
/// kind), and the steps compared.
type Found = (
    std::collections::BTreeMap<(u16, bool, Difference), u64>,
    u64,
);

/// Runs random programs (random memory, registers, interrupt lines) on both cores, step by
/// step, and compares the registers, the accesses that reach the bus (their order too), the
/// cycles, and whether an interrupt is taken; after a difference, `mos6502` starts again
/// from this core's state.
#[expect(clippy::too_many_lines, reason = "one step compared from start to end")]
fn differential<M: Model, V: mos6502::Variant>(
    theirs_new: impl Fn(TheirBus) -> mos6502::cpu::CPU<TheirBus, V>,
    seeds: std::ops::Range<u64>,
    steps: usize,
) -> Found {
    use mos6502::registers::{StackPointer, Status};
    let mut found = std::collections::BTreeMap::new();
    let mut total = 0;
    for seed in seeds {
        let mut rng = Rng(model_seed::<M>(seed));
        let mut mem: Vec<u8> = (0..0x1_0000).map(|_| rng.byte()).collect();
        // Few KILs, WAIs and STPs, which end a run.
        let ends = |b: u8| {
            if M::CMOS {
                M::WAIT_STOP && (b == 0xcb || b == 0xdb)
            } else {
                b & 0x0f == 0x02 && !matches!(b, 0x82 | 0xc2 | 0xe2)
            }
        };
        for byte in &mut mem {
            if ends(*byte) && !rng.next().is_multiple_of(32) {
                *byte = 0xea;
            }
        }
        let mut ours = Cpu::<M>::new();
        ours.pc = (rng.next() as u16) | 0x0400;
        ours.a = rng.byte();
        ours.x = rng.byte();
        ours.y = rng.byte();
        ours.set_p(rng.byte());
        ours.s = rng.byte();
        let mut obus = TestBus {
            mem: mem.clone(),
            log: Vec::new(),
            logging: true,
        };
        let mut theirs = theirs_new(TheirBus {
            mem,
            ..TheirBus::default()
        });
        let sync = |theirs: &mut mos6502::cpu::CPU<TheirBus, V>, ours: &Cpu<M>, mem: &[u8]| {
            let r = &mut theirs.registers;
            r.program_counter = ours.pc;
            r.accumulator = ours.a;
            r.index_x = ours.x;
            r.index_y = ours.y;
            r.status = Status::from_bits_truncate(ours.p());
            r.stack_pointer = StackPointer(ours.s);
            theirs.memory.mem.copy_from_slice(mem);
        };
        sync(&mut theirs, &ours, &obus.mem);
        let irq_every = 1 + rng.next() % 300;
        let nmi_every = 1 + rng.next() % 3000;
        let mut lines = (false, false);
        for _ in 0..steps {
            let op = obus.byte(ours.pc);
            if ours.state() != State::Running || M::WAIT_STOP && (op == 0xcb || op == 0xdb) {
                // KIL; WAI and STP (`mos6502` has neither on its R65C02, and waits otherwise
                // on its W65C02S, looking at the lines after the instruction): the run ends.
                break;
            }
            total += 1;
            let decimal = ours.d;
            // The lines as the look after this instruction sees them.
            let mut next = lines;
            next.0 ^= rng.next().is_multiple_of(irq_every);
            next.1 ^= rng.next().is_multiple_of(nmi_every);
            theirs.memory.irq = next.0;
            theirs.memory.nmi = next.1;
            let their_cycles = theirs.cycles;
            let running = theirs.single_step();
            let their_cycles = (theirs.cycles - their_cycles) as u32;
            let their_log = std::mem::take(&mut theirs.memory.log);
            let their_entry = ends_with_entry(&their_log) && !(op == 0x00 && their_log.len() == 6);
            ours.set_irq(lines.0);
            ours.set_nmi(lines.1);
            let mut our_cycles = ours.step(&mut obus);
            let mut our_log = obus.take_log();
            ours.set_irq(next.0);
            ours.set_nmi(next.1);
            lines = next;
            // An interrupt before the next instruction: ours takes it as a step of its own,
            // theirs at the end of the instruction's (counting no cycles for it).
            let our_entry =
                ours.state() == State::Running && (ours.nmi_pending || (ours.irq && !ours.seen_i));
            if our_entry {
                our_cycles += ours.step(&mut obus);
                let entry = obus.take_log();
                // The opcode fetch the entry drops: not done by `mos6502`.
                our_log.extend_from_slice(&entry[1..]);
            }
            let ours_now = (ours.pc, ours.a, ours.x, ours.y, ours.p(), ours.s);
            let r = &theirs.registers;
            let theirs_now = (
                r.program_counter,
                r.accumulator,
                r.index_x,
                r.index_y,
                r.status.bits() | 0x30,
                r.stack_pointer.0,
            );
            let our_real = real(&our_log);
            let mut at = u16::from(op);
            let difference = if our_entry != their_entry {
                Some(Difference::Interrupt)
            } else if our_entry && M::CMOS && {
                let mut cleared = theirs_now;
                cleared.4 &= !FLAG_D;
                cleared == ours_now && theirs_now != ours_now
            } {
                at = ENTRY;
                Some(Difference::Flags)
            } else if ours_now != theirs_now || !running {
                let (mut a, mut b) = (ours_now, theirs_now);
                a.4 = 0;
                b.4 = 0;
                Some(if a == b && running {
                    Difference::Flags
                } else {
                    Difference::Registers
                })
            } else if our_real != their_log && !subsequence(&their_log, &our_log) {
                // (Their reads of what ours reads as dummy cycles are no difference.)
                let (mut a, mut b) = (our_real.clone(), their_log.clone());
                a.sort();
                b.sort();
                Some(if a == b {
                    Difference::Order
                } else {
                    Difference::Accesses
                })
            } else if our_cycles != their_cycles + 7 * u32::from(our_entry) {
                Some(Difference::Cycles)
            } else {
                None
            };
            if let Some(difference) = difference {
                assert!(
                    known(M::NAME, at, decimal, difference).is_some(),
                    "{} opcode {op:02x}, decimal {decimal}: {difference:?}\n  ours {ours_now:x?}, \
                     {our_cycles} cycles, {our_log:x?}\n  theirs {theirs_now:x?}, {their_cycles} \
                     cycles, {their_log:x?}",
                    M::NAME
                );
                *found.entry((at, decimal, difference)).or_insert(0) += 1;
                sync(&mut theirs, &ours, &obus.mem);
                if theirs.wait_state() != mos6502::cpu::WaitState::Running {
                    break;
                }
            }
        }
    }
    (found, total)
}

#[test]
fn differential_against_the_mos6502_crate() {
    use mos6502::cpu::CPU;
    use mos6502::instruction::{Mos65C02, Nmos6502};
    let runs = [
        (
            "m6502",
            differential::<M6502, _>(|bus| CPU::new(bus, Nmos6502), 0..300, 3000),
        ),
        (
            "g65sc02",
            differential::<G65sc02, _>(|bus| CPU::new(bus, Mos65C02::<false, false>), 0..150, 3000),
        ),
        (
            "r65c02",
            differential::<R65c02, _>(|bus| CPU::new(bus, Mos65C02::<true, false>), 0..150, 3000),
        ),
        (
            "w65c02s",
            differential::<W65c02s, _>(|bus| CPU::new(bus, Mos65C02::<true, true>), 0..150, 3000),
        ),
    ];
    // Every known difference shows, so that the list stays true.
    let mut seen = [false; KNOWN.len()];
    for (model, (found, total)) in &runs {
        let differing: u64 = found.values().sum();
        println!("{model}: {total} steps, {differing} with a known difference");
        assert!(*total > 100_000, "{model}: {total} steps");
        let mut counts = [0u64; KNOWN.len()];
        for (&(op, decimal, difference), count) in found {
            if let Some(k) = known(model, op, decimal, difference) {
                counts[k] += count;
            }
        }
        for (k, count) in counts.iter().enumerate() {
            if *count > 0 {
                seen[k] = true;
                println!("  {count:6} {}", KNOWN[k].why);
            }
        }
    }
    for (k, seen) in seen.iter().enumerate() {
        assert!(seen, "not seen: {}", KNOWN[k].why);
    }
}
