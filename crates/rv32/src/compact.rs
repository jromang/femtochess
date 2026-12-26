//! The compressed instructions (RV32C): finished code, with each instruction that has a half-size
//! form written in it. Where the table's entries are changes with the size of what is before them;
//! the distances of branches and jumps can only shrink.

use crate::code::position;
use crate::inst::{Alu, AluImm, Inst, Load, Shift, Store, Test, Word};
use crate::{Error, Reg};

/// A register of the eight that a compressed instruction numbers with three bits.
fn compact(reg: Reg) -> u32 {
    reg.number() & 7
}

/// The bits of a signed constant.
fn bits(value: i32) -> u32 {
    value.cast_unsigned()
}

fn is_small(value: i32) -> bool {
    (-32..32).contains(&value)
}

/// The form of most instructions of the second quadrant: a register and six bits.
fn with_six(op: u32, rd: Reg, six: u32) -> u32 {
    op | rd.number() << 7 | (six & 31) << 2 | (six & 32) << 7
}

fn with_word_offset(op: u32, reg: Reg, base: Reg, offset: u32) -> u32 {
    op | (offset & 56) << 7
        | compact(base) << 7
        | (offset & 4) << 4
        | (offset & 64) >> 1
        | compact(reg) << 2
}

/// The offsets of words that the compressed loads and stores reach: `limit` bytes, upwards.
fn word_offset(offset: i32, limit: u32) -> Option<u32> {
    let offset = bits(offset);
    (offset < limit && offset & 3 == 0).then_some(offset)
}

/// The compressed form of an instruction that does not depend on its place.
fn short(word: Word) -> Option<u32> {
    let half = match word.inst() {
        Inst::Lui { rd, value } if rd != Reg::ZERO && rd != Reg::SP => {
            let upper = value.value().cast_signed() >> 12;
            if upper == 0 || !is_small(upper) {
                return None;
            }
            with_six(0x6001, rd, bits(upper)) // c.lui
        }
        Inst::Jalr { rd, base, offset }
            if offset.value() == 0 && base != Reg::ZERO && (rd == Reg::ZERO || rd == Reg::RA) =>
        {
            0x8002 | rd.number() << 12 | base.number() << 7 // c.jr, c.jalr
        }
        Inst::Load {
            op: Load::Lw,
            rd,
            base,
            offset,
        } => {
            if base.is_compact() && rd.is_compact() {
                with_word_offset(0x4000, rd, base, word_offset(offset.value(), 128)?) // c.lw
            } else if base == Reg::SP && rd != Reg::ZERO {
                let n = word_offset(offset.value(), 256)?; // c.lwsp
                0x4002 | rd.number() << 7 | (n & 32) << 7 | (n & 28) << 2 | (n & 192) >> 4
            } else {
                return None;
            }
        }
        Inst::Store {
            op: Store::Sw,
            value,
            base,
            offset,
        } => {
            if base.is_compact() && value.is_compact() {
                with_word_offset(0xc000, value, base, word_offset(offset.value(), 128)?) // c.sw
            } else if base == Reg::SP {
                let n = word_offset(offset.value(), 256)?; // c.swsp
                0xc002 | value.number() << 2 | (n & 60) << 7 | (n & 192) << 1
            } else {
                return None;
            }
        }
        Inst::AluImm {
            op: AluImm::Addi,
            rd,
            rs1,
            value,
        } if rd != Reg::ZERO => short_addi(rd, rs1, value.value())?,
        Inst::AluImm {
            op: AluImm::Andi,
            rd,
            rs1,
            value,
        } if rd == rs1 && rd.is_compact() && is_small(value.value()) => {
            let six = bits(value.value());
            0x8801 | compact(rd) << 7 | (six & 31) << 2 | (six & 32) << 7 // c.andi
        }
        Inst::Shift {
            op,
            rd,
            rs1,
            amount,
        } if rd == rs1 && amount.value() != 0 => match op {
            Shift::Slli if rd != Reg::ZERO => with_six(0x0002, rd, amount.value()), // c.slli
            Shift::Srli if rd.is_compact() => 0x8001 | compact(rd) << 7 | amount.value() << 2,
            Shift::Srai if rd.is_compact() => 0x8401 | compact(rd) << 7 | amount.value() << 2,
            _ => return None,
        },
        Inst::Alu {
            op: Alu::Add,
            rd,
            rs1,
            rs2,
        } if rd != Reg::ZERO && rs1 != Reg::ZERO && rs2 != Reg::ZERO => {
            let other = if rd == rs1 {
                rs2
            } else if rd == rs2 {
                rs1
            } else {
                return None;
            };
            0x9002 | rd.number() << 7 | other.number() << 2 // c.add
        }
        Inst::Alu { op, rd, rs1, rs2 } if rd == rs1 && rd.is_compact() && rs2.is_compact() => {
            let function = match op {
                Alu::Sub => 0,
                Alu::Xor => 1,
                Alu::Or => 2,
                Alu::And => 3,
                _ => return None,
            };
            0x8c01 | compact(rd) << 7 | function << 5 | compact(rs2) << 2
        }
        _ => return None,
    };
    Some(half)
}

/// Whether an instruction that does not depend on its place has a compressed form.
pub(crate) fn is_short(word: Word) -> bool {
    short(word).is_some()
}

fn short_addi(rd: Reg, rs1: Reg, value: i32) -> Option<u32> {
    if rs1 != Reg::ZERO && value == 0 {
        Some(0x8002 | rd.number() << 7 | rs1.number() << 2) // c.mv
    } else if !is_small(value) {
        None
    } else if rs1 == Reg::ZERO {
        Some(with_six(0x4001, rd, bits(value))) // c.li
    } else if rd == rs1 {
        Some(with_six(0x0001, rd, bits(value))) // c.addi
    } else {
        None
    }
}

/// The compressed form of a branch or a jump over the distance that it has.
fn short_transfer(word: Word) -> Option<u32> {
    match word.inst() {
        Inst::Jal { rd, offset } if rd == Reg::ZERO || rd == Reg::RA => {
            if !(-2048..2048).contains(&offset.bytes()) {
                return None;
            }
            let d = bits(offset.bytes());
            let op = if rd == Reg::ZERO { 0xa001 } else { 0x2001 }; // c.j, c.jal
            Some(
                op | (d & 0x800) << 1
                    | (d & 16) << 7
                    | (d & 0x300) << 1
                    | (d & 0x400) >> 2
                    | (d & 64) << 1
                    | (d & 128) >> 1
                    | (d & 14) << 2
                    | (d & 32) >> 3,
            )
        }
        Inst::Branch {
            test,
            rs1,
            rs2: Reg::ZERO,
            offset,
        } if rs1.is_compact() && (-256..256).contains(&offset.bytes()) => {
            let op = match test {
                Test::Eq => 0xc001, // c.beqz
                Test::Ne => 0xe001, // c.bnez
                _ => return None,
            };
            let d = bits(offset.bytes());
            Some(
                op | (d & 256) << 4
                    | (d & 24) << 7
                    | compact(rs1) << 7
                    | (d & 192) >> 1
                    | (d & 6) << 2
                    | (d & 32) >> 3,
            )
        }
        _ => None,
    }
}

/// The compressed form of an instruction where it is.
fn half(word: Word) -> Option<u32> {
    if word.offset().is_some() {
        short_transfer(word)
    } else {
        short(word)
    }
}

/// `word`, which was at instruction `at`, over its distance once each instruction is at `offsets`.
fn relocated(word: Word, at: usize, offsets: &[u32]) -> Result<Word, Error> {
    let Some(bytes) = word.offset() else {
        return Ok(word);
    };
    let target = position(at, bytes).and_then(|target| offsets.get(target));
    let target = target.ok_or(Error::Destination(at))?;
    word.with_offset(target.wrapping_sub(offsets[at]).cast_signed())
}

/// Where each instruction of some code goes when it is compressed.
pub(crate) struct Packed {
    /// In bytes from the first one, and the end of the last.
    offsets: Vec<u32>,
}

impl Packed {
    /// Optimizes `body`, which is entered at `entries`, gives it to `reorder`, and chooses the size
    /// of each instruction.
    ///
    /// The sizes follow from the distances before compression: no transfer is shortened for what
    /// the others gain.
    pub(crate) fn plan(
        body: &mut [Word],
        entries: impl Iterator<Item = usize>,
        reorder: impl FnOnce(&mut [Word], &[u32]),
    ) -> Result<Self, Error> {
        let mut offsets = Vec::new();
        offsets.try_reserve_exact(body.len() + 1)?;
        offsets.resize(body.len() + 1, 0);
        crate::optimize::linked(body, entries, &mut offsets)?;
        reorder(body, &offsets[..body.len()]);
        offsets.clear();
        let mut bytes = 0;
        for &word in &*body {
            offsets.push(bytes);
            bytes += if word == Word::NOP {
                0
            } else if half(word).is_some() {
                2
            } else {
                4
            };
        }
        offsets.push(bytes);
        Ok(Self { offsets })
    }

    /// Where instruction `at` goes.
    pub(crate) fn offset(&self, at: usize) -> u32 {
        self.offsets[at]
    }

    /// The size of the whole.
    pub(crate) fn words(&self) -> usize {
        self.offsets
            .last()
            .map_or(0, |bytes| bytes.div_ceil(4) as usize)
    }

    /// Writes `body` as planned.
    pub(crate) fn write(&self, body: &[Word], words: &mut Vec<u32>) -> Result<(), Error> {
        // The first half of a word, which the next instruction completes.
        let mut pending = None;
        let mut push = |half: u32| match pending.take() {
            None => pending = Some(half),
            Some(low) => words.push(low | half << 16),
        };
        for (at, &word) in body.iter().enumerate() {
            match self.offsets[at + 1] - self.offsets[at] {
                0 => {}
                2 => {
                    let half = half(relocated(word, at, &self.offsets)?);
                    push(half.ok_or(Error::Destination(at))?);
                }
                _ => {
                    let bits = relocated(word, at, &self.offsets)?.bits();
                    push(bits & 0xffff);
                    push(bits >> 16);
                }
            }
        }
        words.extend(pending);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Code, Emitter, Header};
    use femtochess_rv32_sim as sim;

    const T0: Reg = Reg::new(5);
    const A0: Reg = Reg::new(10);
    const A1: Reg = Reg::new(11);
    const A2: Reg = Reg::new(12);
    const A3: Reg = Reg::new(13);

    fn code(write: impl FnOnce(&mut Code)) -> Code {
        let mut code = Code::default();
        write(&mut code);
        code
    }

    fn halves(write: impl FnOnce(&mut Code)) -> Vec<Option<u32>> {
        code(write).iter().map(|&word| short(word)).collect()
    }

    fn compacted(code: Code) -> Vec<u32> {
        let binary = code.finish_compact(Header::Jump, |_, _| {});
        binary.expect("linked code").words()[1..].to_vec()
    }

    #[test]
    fn a_scaled_index_is_as_two_other_assemblers_write_it() {
        // The probes in tools/vintage/rv32 gave these same eight bytes.
        let code = code(|code| {
            code.sh2add(A0, A1, A0);
            code.xor(A0, A0, A2);
            code.ret();
        });
        assert_eq!(compacted(code), [0x20a5_c533, 0x8082_8d31]);
    }

    #[test]
    fn offsets_and_registers_out_of_the_short_forms_keep_the_long_ones() {
        let found = halves(|code| {
            code.lw(A3, A0, 124);
            code.sw(A3, A0, 124);
            code.lw(A3, A0, 128);
            code.sw(A3, A0, -4);
            code.lw(Reg::new(16), A0, 0);
            code.ret();
            code.jalr(Reg::RA, T0, 0);
            code.jalr(Reg::RA, T0, 4);
            code.li(Reg::new(6), 0xffff_f000u32);
            code.li(Reg::SP, 0xffff_f000u32);
        });
        let expected = [
            Some(0x5d74),
            Some(0xdd74),
            None,
            None,
            None,
            Some(0x8082),
            Some(0x9282),
            None,
            Some(0x737d),
            None, // the stack pointer's is another instruction
        ];
        assert_eq!(found, expected);
        let link = |rd| crate::code::jump(rd, 2).expect("in reach").encode();
        assert_eq!(short_transfer(link(Reg::RA)), Some(0x2009));
        assert_eq!(short_transfer(link(T0)), None);
    }

    /// Each short form stands for the instruction that it was made from.
    #[test]
    fn a_short_form_means_the_same() {
        let registers = [0, 1, 2, 5, 8, 11, 15, 16, 31].map(Reg::new);
        let constants = [
            -512, -33, -32, -1, 0, 1, 4, 16, 31, 32, 64, 124, 128, 252, 256,
        ];
        let code = code(|code| {
            for rd in registers {
                for rs1 in registers {
                    for rs2 in registers {
                        for op in [Alu::Add, Alu::Sub, Alu::Xor, Alu::Or, Alu::And, Alu::Mul] {
                            code.op(op, rd, rs1, rs2);
                        }
                    }
                    for value in constants {
                        code.addi(rd, rs1, value);
                        code.andi(rd, rs1, value);
                        code.ori(rd, rs1, value);
                        code.lw(rd, rs1, value);
                        code.sw(rd, rs1, value);
                        code.lhu(rd, rs1, value);
                        code.jalr(rd, rs1, value);
                    }
                    for amount in [0, 1, 16, 31] {
                        code.slli(rd, rs1, amount);
                        code.srli(rd, rs1, amount);
                        code.srai(rd, rs1, amount);
                        code.rori(rd, rs1, amount);
                    }
                }
                for value in [0x1000, 0x1f000, 0x20000, 0xfffe_0000, 0xffff_f000u32] {
                    code.li(rd, value);
                }
            }
        });
        let mut count = 0;
        for &word in code.iter().filter(|&&word| word != Word::NOP) {
            let Some(half) = short(word) else { continue };
            let half = u16::try_from(half).expect("sixteen bits");
            let long = sim::expand(half).and_then(sim::decode);
            let mut meant = sim::decode(word.bits());
            // `c.mv` and `c.add` are additions of registers, the first of them with x0.
            if let Inst::AluImm { rd, rs1, value, .. } = word.inst()
                && rs1 != Reg::ZERO
                && value.value() == 0
                && half & 3 == 2
            {
                let copy = Inst::Alu {
                    op: Alu::Add,
                    rd,
                    rs1: Reg::ZERO,
                    rs2: rs1,
                };
                meant = sim::decode(copy.encode().bits());
            }
            if let Inst::Alu {
                op: Alu::Add,
                rd,
                rs1,
                rs2,
            } = word.inst()
                && rd == rs2
            {
                let swapped = Inst::Alu {
                    op: Alu::Add,
                    rd,
                    rs1: rs2,
                    rs2: rs1,
                };
                meant = sim::decode(swapped.encode().bits());
            }
            assert_eq!(long, meant, "{word:?}");
            count += 1;
        }
        assert!(count > 500, "{count}");
    }

    #[test]
    fn a_table_and_jumps_both_ways_follow_the_new_sizes() {
        // The branch jumps over a NOP to the jump back. It goes there directly, to the li two
        // bytes before it. The jump, which has an entry of its own, still goes back six bytes.
        let mut code = Code::with_capacity(2, 8).expect("room");
        code.push(Inst::Auipc {
            rd: Reg::new(6),
            value: crate::Upper::ZERO,
        });
        code.li(A0, -1);
        code.push(crate::code::open_branch(Test::Eq, Reg::ZERO, Reg::ZERO));
        code.push(Word::NOP);
        code.jump_to(1);
        code.set_destination(2, 4);
        code.set_entry(0, Some(0));
        code.set_entry(1, Some(4));
        let words = code
            .finish_compact(Header::Jump, |_, _| {})
            .expect("linked code");
        let words = words.words();
        assert_eq!(words[1..3], [8, 18]);
        let half = |at: usize| words[3 + at / 2] >> (at % 2 * 16) & 0xffff;
        assert_eq!(half(2), 0x557d);
        let branch = sim::decode(half(3) | half(4) << 16);
        assert!(matches!(branch, Some(sim::Inst::Branch { offset: -2, .. })));
        let jump = sim::expand(u16::try_from(half(5)).expect("a half")).and_then(sim::decode);
        assert_eq!(jump, Some(sim::Inst::Jump { rd: 0, offset: -6 }));
    }

    #[test]
    fn a_jump_to_nowhere_is_an_error() {
        let offsets: Vec<u32> = (0..=2048).map(|at| 2 * at).collect();
        let jump = |bytes| {
            crate::code::jump(Reg::ZERO, bytes)
                .expect("in reach")
                .encode()
        };
        for bytes in [-4096, -2052, -4, 4, 2048, 4092] {
            let moved = relocated(jump(bytes), 1024, &offsets).expect("somewhere");
            assert_eq!(moved, jump(bytes / 2));
        }
        for bytes in [-4, 2] {
            let moved = relocated(jump(bytes), 0, &offsets);
            assert_eq!(moved, Err(Error::Destination(0)));
        }
    }
}
