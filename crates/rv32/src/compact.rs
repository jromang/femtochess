//! The compressed instructions (RV32C): finished code, with each instruction that has a half-size
//! form written in it. Where the table's entries are changes with the size of what is before them;
//! the distances of branches and jumps can only shrink.

use crate::code::position;
use crate::inst::{Alu, AluImm, Load, Part, Shift, Size, Store, Test, Word};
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

const JALR: u32 = Word::RETURN.bits() & 0x707f;
const LW: u32 = Load::Lw.encode();
const SW: u32 = Store::Sw.encode();
const ADDI: u32 = AluImm::Addi.encode();
const ANDI: u32 = AluImm::Andi.encode();
const SLLI: u32 = Shift::Slli.encode();
const SRLI: u32 = Shift::Srli.encode();
const SRAI: u32 = Shift::Srai.encode();
const ADD: u32 = Alu::Add.encode();
const SUB: u32 = Alu::Sub.encode();
const XOR: u32 = Alu::Xor.encode();
const OR: u32 = Alu::Or.encode();
const AND: u32 = Alu::And.encode();
const BEQ: u32 = Test::Eq.encode();
const BNE: u32 = Test::Ne.encode();

/// The compressed form of an instruction that does not depend on its place. It is asked of every
/// instruction, most of which have none: the bits are looked at as they are.
fn short(word: Word) -> Option<u32> {
    let w = word.bits();
    let (rd, rs1, rs2) = (word.rd(), word.rs1(), word.rs2());
    // The immediate of most forms, and the register's number in it.
    let (value, amount) = (w.cast_signed() >> 20, rs2.number());
    let is_same = rd == rs1;
    let half = match w & 0x707f {
        ADDI if rd != Reg::ZERO => return short_addi(rd, rs1, value),
        LW => {
            if rs1.is_compact() && rd.is_compact() {
                with_word_offset(0x4000, rd, rs1, word_offset(value, 128)?) // c.lw
            } else if rs1 == Reg::SP && rd != Reg::ZERO {
                let n = word_offset(value, 256)?; // c.lwsp
                0x4002 | rd.number() << 7 | (n & 32) << 7 | (n & 28) << 2 | (n & 192) >> 4
            } else {
                return None;
            }
        }
        SW => {
            let offset = (w.cast_signed() >> 25) << 5 | rd.number().cast_signed();
            if rs1.is_compact() && rs2.is_compact() {
                with_word_offset(0xc000, rs2, rs1, word_offset(offset, 128)?) // c.sw
            } else if rs1 == Reg::SP {
                let n = word_offset(offset, 256)?; // c.swsp
                0xc002 | rs2.number() << 2 | (n & 60) << 7 | (n & 192) << 1
            } else {
                return None;
            }
        }
        ADD if rs1 != Reg::ZERO && rs2 != Reg::ZERO && rd != Reg::ZERO && w >> 25 == 0 => {
            let other = if is_same {
                rs2
            } else if rd == rs2 {
                rs1
            } else {
                return None;
            };
            0x9002 | rd.number() << 7 | other.number() << 2 // c.add
        }
        SLLI if is_same && rd != Reg::ZERO && w >> 25 == 0 && amount != 0 => {
            with_six(0x0002, rd, amount) // c.slli
        }
        _ if !is_same || !rd.is_compact() => return short_upper(word),
        ANDI if is_small(value) => {
            let six = bits(value);
            0x8801 | compact(rd) << 7 | (six & 31) << 2 | (six & 32) << 7 // c.andi
        }
        SRLI if amount != 0 => match w & 0xfe00_707f {
            SRLI => 0x8001 | compact(rd) << 7 | amount << 2,
            SRAI => 0x8401 | compact(rd) << 7 | amount << 2,
            _ => return None,
        },
        ADD | XOR | OR | AND if rs2.is_compact() => {
            let function = match w & 0xfe00_707f {
                SUB => 0,
                XOR => 1,
                OR => 2,
                AND => 3,
                _ => return None,
            };
            0x8c01 | compact(rd) << 7 | function << 5 | compact(rs2) << 2
        }
        _ => return short_upper(word),
    };
    Some(half)
}

/// The two whose bits of an operation are something else.
fn short_upper(word: Word) -> Option<u32> {
    let (w, rd, rs1) = (word.bits(), word.rd(), word.rs1());
    if word.is_upper() && rd != Reg::ZERO && rd != Reg::SP {
        let upper = w.cast_signed() >> 12;
        (upper != 0 && is_small(upper)).then(|| with_six(0x6001, rd, bits(upper))) // c.lui
    } else if w & 0xfff0_707f == JALR && rs1 != Reg::ZERO && (rd == Reg::ZERO || rd == Reg::RA) {
        Some(0x8002 | rd.number() << 12 | rs1.number() << 7) // c.jr, c.jalr
    } else {
        None
    }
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
fn short_transfer(word: Word, bytes: i32) -> Option<u32> {
    let d = bits(bytes);
    if !word.is_branch() {
        let op = match word.rd() {
            Reg::ZERO => 0xa001, // c.j
            Reg::RA => 0x2001,   // c.jal
            _ => return None,
        };
        let is_near = (-2048..2048).contains(&bytes);
        return is_near.then_some(
            op | (d & 0x800) << 1
                | (d & 16) << 7
                | (d & 0x300) << 1
                | (d & 0x400) >> 2
                | (d & 64) << 1
                | (d & 128) >> 1
                | (d & 14) << 2
                | (d & 32) >> 3,
        );
    }
    let op = match word.bits() & 0x707f {
        BEQ => 0xc001, // c.beqz
        BNE => 0xe001, // c.bnez
        _ => return None,
    };
    let is_near = (-256..256).contains(&bytes);
    (is_near && word.rs2() == Reg::ZERO && word.rs1().is_compact()).then_some(
        op | (d & 256) << 4
            | (d & 24) << 7
            | compact(word.rs1()) << 7
            | (d & 192) >> 1
            | (d & 6) << 2
            | (d & 32) >> 3,
    )
}

/// `word`, which was at instruction `at`, over its distance once each instruction is at `offsets`.
#[inline]
fn relocated(word: Word, at: usize, offsets: &[u32]) -> Result<Word, Error> {
    let Some(bytes) = word.offset() else {
        return Ok(word);
    };
    let target = position(at, bytes).and_then(|target| offsets.get(target));
    let target = target.ok_or(Error::Destination(at))?;
    word.with_offset(target.wrapping_sub(offsets[at]).cast_signed())
}

/// Finished code whose instructions have the size and the place that they will have when it is
/// written.
pub(crate) struct Packed {
    /// Those that do not depend on their place are as they will be written.
    parts: Vec<Part>,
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
        mut body: Vec<Word>,
        entries: impl Iterator<Item = usize>,
        reorder: impl FnOnce(&mut [Word], &[u32]),
    ) -> Result<Self, Error> {
        let mut offsets = Vec::new();
        offsets.try_reserve_exact(body.len() + 1)?;
        offsets.resize(body.len() + 1, 0);
        crate::optimize::linked(&mut body, entries, &mut offsets)?;
        let (_, entered) = offsets.split_last().ok_or(Error::Destination(0))?;
        reorder(&mut body, entered);
        let mut bytes = 0;
        let mut places = offsets.iter_mut();
        let place = |word| {
            if let Some(offset) = places.next() {
                *offset = bytes;
            }
            if word == Word::NOP {
                return Part::whole(word);
            }
            let (part, is_half) = if let Some(distance) = word.offset() {
                let half = short_transfer(word, distance);
                (Part::whole(word), half.is_some())
            } else if let Some(half) = short(word) {
                (Part::half(half), true)
            } else {
                (Part::whole(word), false)
            };
            bytes += if is_half { 2 } else { 4 };
            part
        };
        // This is collected in the memory of the body: a translation can take megabytes.
        let parts = body.into_iter().map(place).collect();
        if let Some(end) = offsets.last_mut() {
            *end = bytes;
        }
        Ok(Self { parts, offsets })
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

    /// Adds the code to `words`.
    pub(crate) fn write(&self, words: &mut Vec<u32>) -> Result<(), Error> {
        // The first half of a word, which the next instruction completes.
        let mut pending = None;
        for (at, part) in self.parts.iter().enumerate() {
            let half = match part.size() {
                Size::Half(half) => half,
                Size::Whole(word) => {
                    let size = self.offsets[at + 1] - self.offsets[at];
                    if size == 0 {
                        continue;
                    }
                    let word = relocated(word, at, &self.offsets)?;
                    if size == 4 {
                        let bits = word.bits();
                        if let Some(low) = pending {
                            words.push(low | bits << 16);
                            pending = Some(bits >> 16);
                        } else {
                            words.push(bits);
                        }
                        continue;
                    }
                    let half = word.offset().and_then(|bytes| short_transfer(word, bytes));
                    half.ok_or(Error::Destination(at))?
                }
            };
            pending = match pending {
                None => Some(half),
                Some(low) => {
                    words.push(low | half << 16);
                    None
                }
            };
        }
        words.extend(pending);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Code, Emitter, Header, Inst};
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
        let link = |rd| crate::code::jump(rd, 2).expect("in reach");
        assert_eq!(short_transfer(link(Reg::RA), 2), Some(0x2009));
        assert_eq!(short_transfer(link(T0), 2), None);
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
            let half = u16::try_from(half).expect("a short form should have sixteen bits");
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
    fn the_parts_take_the_place_of_the_body() {
        let body = vec![Word::RETURN; 1000];
        let place = body.as_ptr().addr();
        let packed = Packed::plan(body, std::iter::empty(), |_, _| {}).expect("a plan");
        assert_eq!(packed.parts.as_ptr().addr(), place);
    }

    #[test]
    fn a_jump_to_nowhere_is_an_error() {
        let offsets: Vec<u32> = (0..=2048).map(|at| 2 * at).collect();
        let jump = |bytes| crate::code::jump(Reg::ZERO, bytes).expect("in reach");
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
