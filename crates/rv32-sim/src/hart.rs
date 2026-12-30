//! One hart, and the C calling convention around it.

use crate::decode::{Alu, Compare, Inst, Unary, Width, decode, expand};
use crate::memory::{Backing, Fault, Memory, Segment};
use std::sync::Arc;
use std::sync::atomic::{Ordering, fence};

/// Machine code at a fixed address.
#[derive(Debug)]
pub struct Section {
    base: u32,
    words: Vec<u32>,
}

impl Section {
    pub fn new(base: u32, words: Vec<u32>) -> Self {
        Self { base, words }
    }

    pub fn base(&self) -> u32 {
        self.base
    }

    pub fn contains(&self, address: u32) -> bool {
        (address.wrapping_sub(self.base) as usize) < self.words.len() * 4
    }

    fn half(&self, address: u32) -> Option<u32> {
        let at = address.wrapping_sub(self.base);
        let word = self.words.get(at as usize / 4)?;
        Some(word >> (at % 4 * 8) & 0xffff)
    }
}

/// A fixed image has one readable jump table. Chained pages each
/// carry their own table and can disappear between calls.
#[derive(Clone, Debug)]
pub struct Code(Layout);

#[derive(Clone, Debug)]
enum Layout {
    Fixed(Vec<Arc<Section>>),
    Paged(Vec<Option<Arc<Section>>>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum MapError {
    #[error("a fixed image cannot acquire a page")]
    Fixed,
    #[error("the section must be nonempty and page-aligned")]
    InvalidSection,
    #[error("a live mapping occupies the destination")]
    Occupied,
}

impl Code {
    pub fn new(sections: Vec<Arc<Section>>) -> Self {
        Self(Layout::Fixed(sections))
    }

    pub const fn paged() -> Self {
        Self(Layout::Paged(Vec::new()))
    }

    pub const ALIGNMENT: u32 = 4096;

    fn slots(section: &Section) -> std::ops::Range<usize> {
        let start = (section.base / Self::ALIGNMENT) as usize;
        start..start + (section.words.len() * 4).div_ceil(Self::ALIGNMENT as usize)
    }

    /// Index by simulated address so every instruction fetch stays constant time.
    pub fn map(&mut self, section: Arc<Section>) -> Result<(), MapError> {
        let Layout::Paged(pages) = &mut self.0 else {
            return Err(MapError::Fixed);
        };
        if !section.base.is_multiple_of(Self::ALIGNMENT) || section.words.is_empty() {
            return Err(MapError::InvalidSection);
        }
        let slots = Self::slots(&section);
        if pages
            .get(slots.start..slots.end.min(pages.len()))
            .is_some_and(|range| range.iter().any(Option::is_some))
        {
            return Err(MapError::Occupied);
        }
        if slots.end > pages.len() {
            pages.resize(slots.end, None);
        }
        pages[slots].fill(Some(section));
        Ok(())
    }

    pub fn unmap(&mut self, base: u32) -> bool {
        let Layout::Paged(pages) = &mut self.0 else {
            return false;
        };
        let Some(Some(page)) = pages.get((base / Self::ALIGNMENT) as usize) else {
            return false;
        };
        if page.base != base {
            return false;
        }
        let slots = Self::slots(page);
        pages[slots].fill(None);
        true
    }

    fn section(&self, address: u32) -> Option<&Section> {
        match &self.0 {
            Layout::Paged(pages) => {
                let page = pages
                    .get((address / Self::ALIGNMENT) as usize)?
                    .as_deref()?;
                page.contains(address).then_some(page)
            }
            Layout::Fixed(sections) => sections
                .iter()
                .map(AsRef::as_ref)
                .find(|section| section.contains(address)),
        }
    }

    /// The place of `pc` in its section, which a listing of the image shows.
    fn offset(&self, pc: u32) -> u32 {
        self.section(pc)
            .map_or(0, |section| pc.wrapping_sub(section.base))
    }

    /// The bits of the instruction at `pc`: its first half alone if it is a compressed one.
    fn fetch(&self, pc: u32) -> Option<u32> {
        let section = self.section(pc)?;
        let low = section.half(pc)?;
        if low & 3 == 3 {
            Some(low | section.half(pc.wrapping_add(2))? << 16)
        } else {
            Some(low)
        }
    }

    fn read(&self, address: u32) -> Option<u32> {
        let table = match &self.0 {
            Layout::Fixed(sections) => sections.first()?.as_ref(),
            Layout::Paged(_) => self.section(address)?,
        };
        let at = address.wrapping_sub(table.base) as usize;
        table.words.get(at / 4).copied()
    }
}

/// What stopped the code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Cause {
    #[error("an instruction that the code is not meant to use")]
    Unknown,
    #[error("a jump to {0:#010x}, outside the code")]
    OutsideCode(u32),
    #[error("{0}")]
    Memory(#[from] Fault),
    #[error("still running after {0} instructions")]
    TooLong(u64),
    #[error("x{register} is {after:#010x} on return and was {before:#010x} at the call")]
    NotRestored {
        register: usize,
        before: u32,
        after: u32,
    },
}

/// Where the code went wrong, and how.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("at {pc:#010x} (+{offset:#x}), {word:08x} {}: {cause}", Shown(*inst))]
pub struct Trap {
    pub pc: u32,
    /// The place of `pc` in its section.
    pub offset: u32,
    /// The bits of the instruction, zero if there is none at `pc`.
    pub word: u32,
    pub inst: Option<Inst>,
    pub cause: Cause,
}

struct Shown(Option<Inst>);

impl std::fmt::Display for Shown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            Some(inst) => write!(f, "{inst:?}"),
            None => f.write_str("(not decoded)"),
        }
    }
}

/// The registers. `x[0]` stays zero.
#[derive(Clone, Debug)]
pub struct Hart {
    pub x: [u32; 32],
    pub pc: u32,
    vector: [[u8; 16]; 4],
}

impl Hart {
    pub fn new(pc: u32) -> Self {
        Self {
            x: [0; 32],
            pc,
            vector: [[0; 16]; 4],
        }
    }

    /// Runs one instruction.
    #[inline]
    pub fn step(&mut self, code: &Code, memory: &mut Memory<'_>) -> Result<(), Trap> {
        let pc = self.pc;
        let trap = |word, inst, cause| Trap {
            pc,
            offset: code.offset(pc),
            word,
            inst,
            cause,
        };
        let Some(word) = code.fetch(pc) else {
            return Err(trap(0, None, Cause::OutsideCode(pc)));
        };
        let Some(inst) = instruction(word) else {
            return Err(trap(word, None, Cause::Unknown));
        };
        let size = if word & 3 == 3 { 4 } else { 2 };
        self.execute(inst, size, code, memory)
            .and_then(|()| {
                // Told here, where the jump is, rather than at the place where there is no code.
                if self.pc == pc.wrapping_add(size)
                    || self.pc == CALLER
                    || code.section(self.pc).is_some()
                {
                    Ok(())
                } else {
                    Err(Cause::OutsideCode(self.pc))
                }
            })
            .map_err(|cause| trap(word, Some(inst), cause))
    }

    fn set(&mut self, rd: u8, value: u32) {
        if rd != 0 {
            self.x[usize::from(rd)] = value;
        }
    }

    #[inline]
    fn execute(
        &mut self,
        inst: Inst,
        size: u32,
        code: &Code,
        memory: &mut Memory<'_>,
    ) -> Result<(), Cause> {
        let x = |register: u8| self.x[usize::from(register)];
        let next = self.pc.wrapping_add(size);
        let mut target = next;
        match inst {
            Inst::Upper { rd, value } => self.set(rd, value),
            Inst::UpperPc { rd, value } => self.set(rd, self.pc.wrapping_add(value)),
            Inst::Jump { rd, offset } => {
                target = self.pc.wrapping_add_signed(offset);
                self.set(rd, next);
            }
            Inst::JumpRegister { rd, rs1, offset } => {
                target = x(rs1).wrapping_add_signed(offset) & !1;
                self.set(rd, next);
            }
            Inst::Branch {
                compare,
                rs1,
                rs2,
                offset,
            } => {
                if holds(compare, x(rs1), x(rs2)) {
                    target = self.pc.wrapping_add_signed(offset);
                }
            }
            Inst::Load {
                width,
                rd,
                rs1,
                offset,
            } => {
                let address = x(rs1).wrapping_add_signed(offset);
                self.set(rd, load(width, address, code, memory)?);
            }
            Inst::Store {
                width,
                rs1,
                rs2,
                offset,
            } => {
                let address = x(rs1).wrapping_add_signed(offset);
                let value = x(rs2);
                match width {
                    Width::Byte | Width::ByteUnsigned => memory.store(address, [value as u8])?,
                    Width::Half | Width::HalfUnsigned => {
                        memory.store(address, (value as u16).to_le_bytes())?;
                    }
                    Width::Word => memory.store(address, value.to_le_bytes())?,
                }
            }
            Inst::Immediate {
                alu,
                rd,
                rs1,
                value,
            } => self.set(rd, calculate(alu, x(rs1), value)),
            Inst::Register { alu, rd, rs1, rs2 } => self.set(rd, calculate(alu, x(rs1), x(rs2))),
            Inst::One { unary, rd, rs1 } => self.set(rd, transform(unary, x(rs1))),
            Inst::Fence => fence(Ordering::SeqCst),
            Inst::VectorLoad { q, rs1 } => {
                let address = x(rs1);
                self.vector[usize::from(q)] = memory.load(address)?;
                self.set(rs1, address.wrapping_add(16));
            }
            Inst::VectorStore { q, rs1 } => {
                let address = x(rs1);
                memory.store(address, self.vector[usize::from(q)])?;
                self.set(rs1, address.wrapping_add(16));
            }
        }
        self.pc = target;
        Ok(())
    }
}

/// The instruction of either size whose bits these are.
#[inline]
fn instruction(word: u32) -> Option<Inst> {
    if word & 3 == 3 {
        decode(word)
    } else {
        expand(word as u16).and_then(decode)
    }
}

#[inline]
fn load(width: Width, address: u32, code: &Code, memory: &mut Memory<'_>) -> Result<u32, Fault> {
    if matches!(width, Width::Word | Width::HalfUnsigned)
        && address.is_multiple_of(width.bytes() as u32)
        && let Some(word) = code.read(address)
    {
        return Ok(if width == Width::HalfUnsigned {
            (word >> ((address & 2) * 8)) & 0xffff
        } else {
            word
        });
    }
    Ok(match width {
        Width::Byte => memory.load::<1>(address)?[0] as i8 as u32,
        Width::ByteUnsigned => u32::from(memory.load::<1>(address)?[0]),
        Width::Half => i16::from_le_bytes(memory.load(address)?) as u32,
        Width::HalfUnsigned => u32::from(u16::from_le_bytes(memory.load(address)?)),
        Width::Word => u32::from_le_bytes(memory.load(address)?),
    })
}

fn holds(compare: Compare, a: u32, b: u32) -> bool {
    match compare {
        Compare::Eq => a == b,
        Compare::Ne => a != b,
        Compare::Lt => (a as i32) < b as i32,
        Compare::Ge => a as i32 >= b as i32,
        Compare::Ltu => a < b,
        Compare::Geu => a >= b,
    }
}

fn calculate(alu: Alu, a: u32, b: u32) -> u32 {
    let (signed_a, signed_b) = (a as i32, b as i32);
    let high = |product: i64| (product >> 32) as u32;
    let bit = 1 << (b & 31);
    match alu {
        Alu::Add => a.wrapping_add(b),
        Alu::Sub => a.wrapping_sub(b),
        Alu::Sll => a << (b & 31),
        Alu::Slt => u32::from(signed_a < signed_b),
        Alu::Sltu => u32::from(a < b),
        Alu::Xor => a ^ b,
        Alu::Srl => a >> (b & 31),
        Alu::Sra => (signed_a >> (b & 31)) as u32,
        Alu::Or => a | b,
        Alu::And => a & b,
        Alu::Mul => a.wrapping_mul(b),
        Alu::Mulh => high(i64::from(signed_a) * i64::from(signed_b)),
        Alu::Mulhsu => high(i64::from(signed_a) * i64::from(b)),
        Alu::Mulhu => ((u64::from(a) * u64::from(b)) >> 32) as u32,
        // Division does not fault: by zero it gives all ones and the dividend as the remainder.
        Alu::Div if b == 0 => u32::MAX,
        Alu::Div => signed_a.wrapping_div(signed_b) as u32,
        Alu::Divu => a.checked_div(b).unwrap_or(u32::MAX),
        Alu::Rem if b == 0 => a,
        Alu::Rem => signed_a.wrapping_rem(signed_b) as u32,
        Alu::Remu => a.checked_rem(b).unwrap_or(a),
        Alu::Sh1add => b.wrapping_add(a << 1),
        Alu::Sh2add => b.wrapping_add(a << 2),
        Alu::Sh3add => b.wrapping_add(a << 3),
        Alu::Andn => a & !b,
        Alu::Orn => a | !b,
        Alu::Xnor => !(a ^ b),
        Alu::Min => signed_a.min(signed_b) as u32,
        Alu::Minu => a.min(b),
        Alu::Max => signed_a.max(signed_b) as u32,
        Alu::Maxu => a.max(b),
        Alu::Rol => a.rotate_left(b & 31),
        Alu::Ror => a.rotate_right(b & 31),
        Alu::Bclr => a & !bit,
        Alu::Bext => a >> (b & 31) & 1,
        Alu::Binv => a ^ bit,
        Alu::Bset => a | bit,
    }
}

fn transform(unary: Unary, a: u32) -> u32 {
    match unary {
        Unary::Clz => a.leading_zeros(),
        Unary::Ctz => a.trailing_zeros(),
        Unary::Cpop => a.count_ones(),
        Unary::SextB => a as i8 as u32,
        Unary::SextH => a as i16 as u32,
        Unary::ZextH => a & 0xffff,
        Unary::OrcB => u32::from_le_bytes(a.to_le_bytes().map(|b| if b == 0 { 0 } else { 0xff })),
        Unary::Rev8 => a.swap_bytes(),
    }
}

/// The caller's address: a place where there is no code.
const CALLER: u32 = 0xfff0_0000;
const STACK: u32 = 0x1000_0000;
const STACK_BYTES: usize = 1024;
/// What the code finds in the registers it was not given, so that reading one shows.
const LEFTOVER: u32 = 0xa5a5_0000;
/// gp, tp and s0 to s11.
const PRESERVED: [usize; 14] = [3, 4, 8, 9, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27];
/// Polls of a shared word that a call may spend beside its instructions.
const POLLS: u64 = 1 << 32;

/// The most instructions in one round of a loop that polls a shared word.
const ROUND: u64 = 8;

/// Calls the function at `entry` as C code would, with a stack of its own, and returns a0.
///
/// # Errors
///
/// The first thing the code did that it should not have, which includes running more than `limit`
/// instructions. The rounds of a loop that waits for another thread are not counted.
pub fn call(
    code: &Code,
    entry: u32,
    arguments: [u32; 4],
    memory: Memory<'_>,
    limit: u64,
) -> Result<u32, Box<Trap>> {
    let mut stack = [0xa5; STACK_BYTES];
    // From here on, no longer than the stack lives.
    let mut memory: Memory<'_> = memory;
    memory.push(Segment {
        name: "stack",
        base: STACK,
        backing: Backing::Writable(&mut stack),
    });
    let mut hart = Hart::new(entry);
    hart.x = std::array::from_fn(|register| LEFTOVER | register as u32);
    hart.x[0] = 0;
    hart.x[1] = CALLER;
    hart.x[2] = STACK + STACK_BYTES as u32;
    hart.x[10..14].copy_from_slice(&arguments);
    let before = hart.x;
    let stopped = |hart: &Hart, cause| {
        let word = code.fetch(hart.pc);
        Box::new(Trap {
            pc: hart.pc,
            offset: code.offset(hart.pc),
            word: word.unwrap_or(0),
            inst: word.and_then(instruction),
            cause,
        })
    };
    let mut run = 0;
    while hart.pc != CALLER {
        if run >= limit + memory.polls * ROUND || memory.polls > POLLS {
            return Err(stopped(&hart, Cause::TooLong(run)));
        }
        hart.step(code, &mut memory)?;
        run += 1;
    }
    for register in std::iter::once(2).chain(PRESERVED) {
        if hart.x[register] != before[register] {
            let cause = Cause::NotRestored {
                register,
                before: before[register],
                after: hart.x[register],
            };
            return Err(stopped(&hart, cause));
        }
    }
    Ok(hart.x[10])
}
