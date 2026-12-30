//! The encoder against the simulator's decoder, which was written apart from it.

use super::*;
use femtochess_rv32_sim as sim;

fn alu(op: Alu) -> sim::Alu {
    use sim::Alu as To;
    match op {
        Alu::Add => To::Add,
        Alu::Sub => To::Sub,
        Alu::Sll => To::Sll,
        Alu::Slt => To::Slt,
        Alu::Sltu => To::Sltu,
        Alu::Xor => To::Xor,
        Alu::Srl => To::Srl,
        Alu::Sra => To::Sra,
        Alu::Or => To::Or,
        Alu::And => To::And,
        Alu::Xnor => To::Xnor,
        Alu::Orn => To::Orn,
        Alu::Andn => To::Andn,
        Alu::Mul => To::Mul,
        Alu::Mulh => To::Mulh,
        Alu::Mulhu => To::Mulhu,
        Alu::Div => To::Div,
        Alu::Divu => To::Divu,
        Alu::Remu => To::Remu,
        Alu::Minu => To::Minu,
        Alu::Ror => To::Ror,
        Alu::Sh1add => To::Sh1add,
        Alu::Sh2add => To::Sh2add,
        Alu::Sh3add => To::Sh3add,
        Alu::Bclr => To::Bclr,
        Alu::Bext => To::Bext,
        Alu::Binv => To::Binv,
        Alu::Bset => To::Bset,
    }
}

fn immediate(op: AluImm) -> sim::Alu {
    match op {
        AluImm::Addi => sim::Alu::Add,
        AluImm::Slti => sim::Alu::Slt,
        AluImm::Sltiu => sim::Alu::Sltu,
        AluImm::Xori => sim::Alu::Xor,
        AluImm::Ori => sim::Alu::Or,
        AluImm::Andi => sim::Alu::And,
    }
}

fn shift(op: Shift) -> sim::Alu {
    match op {
        Shift::Slli => sim::Alu::Sll,
        Shift::Srli => sim::Alu::Srl,
        Shift::Srai => sim::Alu::Sra,
        Shift::Rori => sim::Alu::Ror,
        Shift::Bclri => sim::Alu::Bclr,
        Shift::Bexti => sim::Alu::Bext,
        Shift::Binvi => sim::Alu::Binv,
        Shift::Bseti => sim::Alu::Bset,
    }
}

fn unary(op: Unary) -> sim::Unary {
    match op {
        Unary::Clz => sim::Unary::Clz,
        Unary::SextB => sim::Unary::SextB,
        Unary::SextH => sim::Unary::SextH,
        Unary::ZextH => sim::Unary::ZextH,
        Unary::Rev8 => sim::Unary::Rev8,
    }
}

fn load(op: Load) -> sim::Width {
    match op {
        Load::Lb => sim::Width::Byte,
        Load::Lh => sim::Width::Half,
        Load::Lw => sim::Width::Word,
        Load::Lbu => sim::Width::ByteUnsigned,
        Load::Lhu => sim::Width::HalfUnsigned,
    }
}

fn store(op: Store) -> sim::Width {
    match op {
        Store::Sb => sim::Width::Byte,
        Store::Sh => sim::Width::Half,
        Store::Sw => sim::Width::Word,
    }
}

fn compare(test: Test) -> sim::Compare {
    match test {
        Test::Eq => sim::Compare::Eq,
        Test::Ne => sim::Compare::Ne,
        Test::Lt => sim::Compare::Lt,
        Test::Ge => sim::Compare::Ge,
        Test::Ltu => sim::Compare::Ltu,
        Test::Geu => sim::Compare::Geu,
    }
}

/// What the simulator should make of an instruction.
fn expected(inst: Inst) -> Option<sim::Inst> {
    let n = |reg: Reg| u8::try_from(reg.number()).expect("a register");
    Some(match inst {
        Inst::Alu { op, rd, rs1, rs2 } => sim::Inst::Register {
            alu: alu(op),
            rd: n(rd),
            rs1: n(rs1),
            rs2: n(rs2),
        },
        Inst::AluImm { op, rd, rs1, value } => sim::Inst::Immediate {
            alu: immediate(op),
            rd: n(rd),
            rs1: n(rs1),
            value: value.value().cast_unsigned(),
        },
        Inst::Shift {
            op,
            rd,
            rs1,
            amount,
        } => sim::Inst::Immediate {
            alu: shift(op),
            rd: n(rd),
            rs1: n(rs1),
            value: amount.value(),
        },
        Inst::Unary { op, rd, rs1 } => sim::Inst::One {
            unary: unary(op),
            rd: n(rd),
            rs1: n(rs1),
        },
        Inst::Lui { rd, value } => sim::Inst::Upper {
            rd: n(rd),
            value: value.value(),
        },
        Inst::Auipc { rd, value } => sim::Inst::UpperPc {
            rd: n(rd),
            value: value.value(),
        },
        Inst::Load {
            op,
            rd,
            base,
            offset,
        } => sim::Inst::Load {
            width: load(op),
            rd: n(rd),
            rs1: n(base),
            offset: offset.value(),
        },
        Inst::Store {
            op,
            value,
            base,
            offset,
        } => sim::Inst::Store {
            width: store(op),
            rs1: n(base),
            rs2: n(value),
            offset: offset.value(),
        },
        Inst::Branch {
            test,
            rs1,
            rs2,
            offset,
        } => sim::Inst::Branch {
            compare: compare(test),
            rs1: n(rs1),
            rs2: n(rs2),
            offset: offset.bytes(),
        },
        Inst::Jal { rd, offset } => sim::Inst::Jump {
            rd: n(rd),
            offset: offset.bytes(),
        },
        Inst::Jalr { rd, base, offset } => sim::Inst::JumpRegister {
            rd: n(rd),
            rs1: n(base),
            offset: offset.value(),
        },
        Inst::Fence(_) => sim::Inst::Fence,
        Inst::VectorLoad(q) => sim::Inst::VectorLoad {
            q: u8::try_from(q.encode() >> 10).expect("a register"),
            rs1: 15,
        },
        Inst::VectorStore(q) => sim::Inst::VectorStore {
            q: u8::try_from(q.encode() >> 10).expect("a register"),
            rs1: 13,
        },
        // The simulator has no counters.
        Inst::ReadCycles { .. } | Inst::Unresolved => return None,
    })
}

/// Every operation, with registers and constants on both sides of each bit of their fields.
fn instructions() -> Vec<Inst> {
    let registers = [0, 1, 2, 7, 8, 15, 16, 24, 31].map(Reg::new);
    let constants = [-2048, -1025, -1, 0, 1, 31, 32, 1024, 2047].map(Imm::constant);
    let mut all = Vec::new();
    for rd in registers {
        for rs1 in registers {
            for rs2 in registers {
                all.extend(Alu::ALL.iter().map(|&op| Inst::Alu { op, rd, rs1, rs2 }));
                for bytes in [-4096, -2050, -2, 0, 2, 32, 1056, 2048, 4094] {
                    let offset = BranchOffset::new(bytes).expect("in reach");
                    all.extend(Test::ALL.iter().map(|&test| Inst::Branch {
                        test,
                        rs1,
                        rs2,
                        offset,
                    }));
                }
            }
            for value in constants {
                all.extend(
                    AluImm::ALL
                        .iter()
                        .map(|&op| Inst::AluImm { op, rd, rs1, value }),
                );
                let (base, offset) = (rs1, value);
                all.extend(Load::ALL.iter().map(|&op| Inst::Load {
                    op,
                    rd,
                    base,
                    offset,
                }));
                all.extend(Store::ALL.iter().map(|&op| Inst::Store {
                    op,
                    value: rd,
                    base,
                    offset,
                }));
                all.push(Inst::Jalr { rd, base, offset });
            }
            for amount in [0, 1, 15, 16, 31] {
                let amount = Amount::new(amount).expect("in range");
                all.extend(Shift::ALL.iter().map(|&op| Inst::Shift {
                    op,
                    rd,
                    rs1,
                    amount,
                }));
            }
            all.extend(Unary::ALL.iter().map(|&op| Inst::Unary { op, rd, rs1 }));
        }
        for value in [0, 0x1000, 0x7fff_f000, 0x8000_0000, 0xffff_f000] {
            let value = Upper::new(value).expect("twenty bits");
            all.extend([Inst::Lui { rd, value }, Inst::Auipc { rd, value }]);
        }
        for bytes in [-0x10_0000, -2050, -2, 0, 2, 0x7fe, 0x800, 0x1000, 0xf_fffe] {
            let offset = JumpOffset::new(bytes).expect("in reach");
            all.push(Inst::Jal { rd, offset });
        }
        all.push(Inst::ReadCycles { rd });
    }
    all.extend(Vector::ALL.map(Inst::VectorLoad));
    all.extend(Vector::ALL.map(Inst::VectorStore));
    all.extend(Fence::ALL.iter().copied().map(Inst::Fence));
    all.push(Inst::Unresolved);
    all
}

#[test]
fn each_instruction_is_encoded_as_another_decoder_reads_it() {
    for inst in instructions() {
        let word = inst.encode();
        assert_eq!(word.inst(), inst, "{:08x}", word.bits());
        assert_eq!(sim::decode(word.bits()), expected(inst), "{inst:?}");
    }
}

#[test]
fn the_registers_named_are_those_replaced() {
    let to = |reg: Reg| if reg == Reg::ZERO { reg } else { Reg::new(9) };
    for inst in instructions() {
        let word = inst.encode();
        let renamed = word.renamed(to);
        let only = Reg::new(9).bit() | Reg::ZERO.bit();
        assert_eq!((renamed.reads() | renamed.writes()) & !only, 0, "{inst:?}");
        assert_eq!(word.renamed(|reg| reg), word);
        assert_eq!(word.inverted().inverted(), word);
    }
}

#[test]
fn what_is_asked_without_decoding_agrees_with_the_instruction() {
    for inst in instructions() {
        let word = inst.encode();
        let (writes, reads) = match inst {
            Inst::Alu { rd, rs1, rs2, .. } => (rd.bit(), rs1.bit() | rs2.bit()),
            // Encoded with x0 as its second operand.
            Inst::Unary {
                op: Unary::ZextH,
                rd,
                rs1,
            } => (rd.bit(), rs1.bit() | Reg::ZERO.bit()),
            Inst::AluImm { rd, rs1, .. }
            | Inst::Shift { rd, rs1, .. }
            | Inst::Unary { rd, rs1, .. }
            | Inst::Load { rd, base: rs1, .. }
            | Inst::Jalr { rd, base: rs1, .. } => (rd.bit(), rs1.bit()),
            Inst::Lui { rd, .. }
            | Inst::Auipc { rd, .. }
            | Inst::Jal { rd, .. }
            | Inst::ReadCycles { rd } => (rd.bit(), 0),
            Inst::Store { value, base, .. } => (0, value.bit() | base.bit()),
            Inst::Branch { rs1, rs2, .. } => (0, rs1.bit() | rs2.bit()),
            _ => (0, 0),
        };
        assert_eq!((word.writes(), word.reads()), (writes, reads), "{inst:?}");
        let offset = match inst {
            Inst::Branch { offset, .. } => Some(offset.bytes()),
            Inst::Jal { offset, .. } => Some(offset.bytes()),
            _ => None,
        };
        assert_eq!(word.offset(), offset, "{inst:?}");
        let is_branch = matches!(inst, Inst::Branch { .. });
        let is_call = matches!(inst, Inst::Jal { rd, .. } if rd != Reg::ZERO);
        let is_jump = matches!(inst, Inst::Jal { rd: Reg::ZERO, .. });
        assert_eq!(
            (word.is_branch(), word.is_call(), word.is_jump()),
            (is_branch, is_call, is_jump)
        );
        let is_pure = matches!(
            inst,
            Inst::Alu { .. }
                | Inst::AluImm { .. }
                | Inst::Shift { .. }
                | Inst::Unary { .. }
                | Inst::Lui { .. }
        );
        let is_access = matches!(inst, Inst::Load { .. } | Inst::Store { .. });
        assert_eq!(
            (word.is_pure(), word.is_plain()),
            (is_pure, is_pure || is_access)
        );
    }
}
