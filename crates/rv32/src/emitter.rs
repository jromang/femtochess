//! The instructions by their names, for whoever writes code.

use crate::code::{self, Code};
use crate::imm::{Amount, Constant, Imm, Upper};
use crate::inst::{Alu, AluImm, Fence, Inst, Load, Shift, Store, Test, Unary, Vector, Word};
use crate::{Error, Reg};

/// Declares a method for each operation of a kind, which gives it to the method of the kind.
macro_rules! named {
    (@one $kind:ident $through:ident ($($field:ident: $type:ty),*) $name:ident $operation:ident) => {
        #[inline]
        fn $name(&mut self, $($field: $type),*) {
            self.$through($kind::$operation, $($field),*);
        }
    };
    ($kind:ident $through:ident $fields:tt: $($name:ident = $operation:ident,)*) => {
        $(named! { @one $kind $through $fields $name $operation })*
    };
}

/// Writes instructions at the end of some [`Code`]. The operands are in the order of the
/// assembler's language: what is written first, but for the stores, whose value comes first.
pub trait Emitter {
    fn code(&mut self) -> &mut Code;

    #[inline]
    fn op(&mut self, op: Alu, rd: Reg, rs1: Reg, rs2: Reg) {
        self.code().push(Word::alu(op, rd, rs1, rs2));
    }

    #[inline]
    fn op_imm(&mut self, op: AluImm, rd: Reg, rs1: Reg, value: impl Constant) {
        let word = Imm::new(value).map(|value| Word::alu_imm(op, rd, rs1, value));
        self.code().push_checked(word);
    }

    #[inline]
    fn op_shift(&mut self, op: Shift, rd: Reg, rs1: Reg, amount: u32) {
        let word = Amount::new(amount).map(|amount| Word::shift(op, rd, rs1, amount));
        self.code().push_checked(word);
    }

    #[inline]
    fn op_unary(&mut self, op: Unary, rd: Reg, rs1: Reg) {
        self.code().push(Word::unary(op, rd, rs1));
    }

    #[inline]
    fn op_load(&mut self, op: Load, rd: Reg, base: Reg, offset: impl Constant) {
        let word = Imm::new(offset).map(|offset| Word::load(op, rd, base, offset));
        self.code().push_checked(word);
    }

    #[inline]
    fn op_store(&mut self, op: Store, value: Reg, base: Reg, offset: impl Constant) {
        let word = Imm::new(offset).map(|offset| Word::store(op, value, base, offset));
        self.code().push_checked(word);
    }

    named! { Alu op(rd: Reg, rs1: Reg, rs2: Reg):
        add = Add,
        sub = Sub,
        sll = Sll,
        slt = Slt,
        sltu = Sltu,
        xor = Xor,
        srl = Srl,
        sra = Sra,
        or = Or,
        and = And,
        xnor = Xnor,
        orn = Orn,
        andn = Andn,
        mul = Mul,
        mulh = Mulh,
        mulhu = Mulhu,
        div = Div,
        divu = Divu,
        remu = Remu,
        minu = Minu,
        ror = Ror,
        sh1add = Sh1add,
        sh2add = Sh2add,
        sh3add = Sh3add,
        bclr = Bclr,
        bext = Bext,
        binv = Binv,
        bset = Bset,
    }

    named! { AluImm op_imm(rd: Reg, rs1: Reg, value: impl Constant):
        addi = Addi,
        slti = Slti,
        sltiu = Sltiu,
        xori = Xori,
        ori = Ori,
        andi = Andi,
    }

    named! { Shift op_shift(rd: Reg, rs1: Reg, amount: u32):
        slli = Slli,
        srli = Srli,
        srai = Srai,
        rori = Rori,
        bclri = Bclri,
        bexti = Bexti,
        binvi = Binvi,
        bseti = Bseti,
    }

    named! { Unary op_unary(rd: Reg, rs1: Reg):
        clz = Clz,
        sext_b = SextB,
        sext_h = SextH,
        zext_h = ZextH,
        rev8 = Rev8,
    }

    named! { Load op_load(rd: Reg, base: Reg, offset: impl Constant):
        lb = Lb,
        lh = Lh,
        lw = Lw,
        lbu = Lbu,
        lhu = Lhu,
    }

    named! { Store op_store(value: Reg, base: Reg, offset: impl Constant):
        sb = Sb,
        sh = Sh,
        sw = Sw,
    }

    /// Copies `rs1`, unless it is there already.
    fn mov(&mut self, rd: Reg, rs1: Reg) {
        if rd != rs1 {
            self.code().push(Inst::copy(rd, rs1));
        }
    }

    /// A constant, in one instruction or two.
    fn li(&mut self, rd: Reg, value: impl Constant) {
        let value = value.bits();
        let (upper, lower) = (Upper::nearest(value), Imm::lowest(value));
        let code = self.code();
        if upper == Upper::ZERO {
            code.push(Word::alu_imm(AluImm::Addi, rd, Reg::ZERO, lower));
        } else {
            code.push(Word::lui(rd, upper));
            if lower != Imm::ZERO {
                code.push(Word::alu_imm(AluImm::Addi, rd, rd, lower));
            }
        }
    }

    /// The upper bits of a constant, whose twelve lowest are zero.
    fn lui(&mut self, rd: Reg, value: u32) {
        let word = Upper::new(value).map(|value| Word::lui(rd, value));
        self.code().push_checked(word);
    }

    /// 1 if `rs1` is zero, or else 0.
    fn seqz(&mut self, rd: Reg, rs1: Reg) {
        self.sltiu(rd, rs1, 1);
    }

    /// 0 if `rs1` is zero, or else 1.
    fn snez(&mut self, rd: Reg, rs1: Reg) {
        self.sltu(rd, Reg::ZERO, rs1);
    }

    /// Every bit of `rs1` inverted.
    fn not(&mut self, rd: Reg, rs1: Reg) {
        self.xori(rd, rs1, -1);
    }

    /// A jump to instruction `to`.
    fn jump_to(&mut self, to: usize) {
        self.jump_and_link(Reg::ZERO, to);
    }

    /// A call of the code at instruction `to`, which returns through `link`.
    fn jump_and_link(&mut self, link: Reg, to: usize) {
        let code = self.code();
        let inst = code::jump(link, code::distance(code.len(), to));
        code.push_checked(inst);
    }

    /// Goes to instruction `to`, which is written already, however far it is, and leaves the
    /// address of what follows in `link`: one instruction, or two that use `scratch`.
    fn goto(&mut self, link: Reg, scratch: Reg, to: usize) {
        let code = self.code();
        let (first, second) = code::goto(link, scratch, code::distance(code.len(), to));
        code.push(first);
        code.extend(second);
    }

    /// A branch to instruction `to`, which is written already.
    fn branch_to(&mut self, test: Test, rs1: Reg, rs2: Reg, to: usize) {
        let code = self.code();
        let at = code.len();
        code.push(code::open_branch(test, rs1, rs2));
        code.set_destination(at, to);
    }

    /// Goes to the address in `base`.
    fn jump_register(&mut self, base: Reg) {
        self.jalr(Reg::ZERO, base, 0);
    }

    fn jalr(&mut self, rd: Reg, base: Reg, offset: impl Constant) {
        let inst = Imm::new(offset).map(|offset| Inst::Jalr { rd, base, offset });
        self.code().push_checked(inst.map(Inst::encode));
    }

    /// Goes to an absolute address, through `scratch`.
    fn jump_far(&mut self, scratch: Reg, address: u32) {
        let (value, offset) = (Upper::nearest(address), Imm::lowest(address));
        self.code().push(Inst::Lui { rd: scratch, value });
        self.jalr(Reg::ZERO, scratch, offset.value());
    }

    fn ret(&mut self) {
        self.jump_register(Reg::RA);
    }

    /// A branch over the next `count` instructions.
    fn skip(&mut self, test: Test, rs1: Reg, rs2: Reg, count: usize) {
        let to = self.code().len() + 1 + count;
        self.branch_to(test, rs1, rs2, to);
    }

    fn fence(&mut self, fence: Fence) {
        self.code().push(Inst::Fence(fence));
    }

    /// The processor's cycle counter.
    fn read_cycles(&mut self, rd: Reg) {
        self.code().push(Inst::ReadCycles { rd });
    }

    /// 16 bytes from where a5 points, which then moves past them.
    fn vector_load(&mut self, vector: Vector) {
        self.code().push(Inst::VectorLoad(vector));
    }

    /// 16 bytes to where a3 points, which then moves past them.
    fn vector_store(&mut self, vector: Vector) {
        self.code().push(Inst::VectorStore(vector));
    }

    /// The address of the table, if these are the first instructions after it.
    fn table_address(&mut self, rd: Reg) {
        let code = self.code();
        if !code.is_empty() {
            return code.fail(code.len(), Error::Destination(0));
        }
        let back = code::distance(code.entries(), 0).cast_unsigned();
        code.push(Inst::Auipc {
            rd,
            value: Upper::nearest(back),
        });
        let rest = Imm::lowest(back);
        if rest != Imm::ZERO {
            self.addi(rd, rd, rest.value());
        }
    }

    /// The number of the page of `1 << shift` bytes that `address` is in, with the bits that an
    /// address aligned to `1 << align` bytes does not have above it. The number of a real page is
    /// then a proof of both.
    fn aligned_page(&mut self, rd: Reg, address: Reg, shift: u32, align: u32) {
        let Some(rest) = shift.checked_sub(align) else {
            let code = self.code();
            return code.fail(code.len(), Error::Amount(align));
        };
        let from = if align == 0 {
            address
        } else {
            self.rori(rd, address, align);
            rd
        };
        self.srli(rd, from, rest);
    }
}

impl Emitter for Code {
    fn code(&mut self) -> &mut Code {
        self
    }
}
