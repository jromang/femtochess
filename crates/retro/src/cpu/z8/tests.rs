mod conformance;

use super::*;

struct Board([u8; 4096]);

impl Bus for Board {
    fn program(&self, address: u16) -> u8 {
        self.0[usize::from(address) & 4095]
    }
    fn read_sensors(&self) -> u8 {
        0xa5
    }
    fn output(&mut self, _: u8, _: u8) {}
}

fn program(code: &[u8]) -> (Cpu, Board) {
    let mut board = Board([0xff; 4096]);
    board.0[12..12 + code.len()].copy_from_slice(code);
    (Cpu::new(), board)
}

#[test]
fn arithmetic_and_comparison_flags() {
    let mut cpu = Cpu::new();
    for op in [0, 1, 2, 3, 10] {
        for carry in [0, C] {
            for a in 0..=255u8 {
                for b in 0..=255u8 {
                    cpu.r[FLAGS] = carry | D | H;
                    let c = i16::from(op & 1 != 0 && carry != 0);
                    let sign = if op >= 2 { -1 } else { 1 };
                    let wide = i16::from(a) + sign * (i16::from(b) + c);
                    let signed = i16::from(a as i8) + sign * (i16::from(b as i8) + c);
                    let low = i16::from(a & 15) + sign * (i16::from(b & 15) + c);
                    assert_eq!(cpu.alu(op, a, b), wide as u8);
                    let f = cpu.r[FLAGS];
                    assert_eq!(f & C != 0, !(0..=255).contains(&wide));
                    assert_eq!(f & V != 0, !(-128..=127).contains(&signed));
                    assert_eq!(f & Z != 0, wide as u8 == 0);
                    assert_eq!(f & S != 0, (wide as i8) < 0);
                    assert_eq!(f & D != 0, op >= 2);
                    assert_eq!(f & H != 0, op == 10 || !(0..=15).contains(&low));
                }
            }
        }
    }
}

#[test]
fn register_bank_indexing_and_program_reads() {
    let (mut cpu, mut b) = program(&[
        0x31, 0x20, // SRP #20
        0x0c, 0x08, 0x1c, 0xff, // RR0 = 08ff
        0x2c, 0x30, // R2 points at register 30
        0xc3, 0x20, // LDCI @R2,@RR0
        0xc7, 0x32, 0xff, // LD R3,ff(R2), wrapping to 30
        0x48, 0xe3, // LD R4,R3 through the working register window
        0x58, 0x00, 0x68, 0x03, // split input ports
    ]);
    b.0[0x8ff] = 0x42;
    for _ in 0..9 {
        cpu.step(&mut b).expect("an instruction");
    }
    assert_eq!(&cpu.r[0x20..0x27], &[9, 0, 0x31, 0x42, 0x42, 0xaf, 0xf5]);
    assert_eq!(cpu.r[0x30], 0x42);
    assert_eq!(cpu.cycles(), 2 * (7 * 6 + 18 + 10));
}

#[test]
fn call_loop_and_return_use_the_internal_stack() {
    let (mut cpu, mut b) = program(&[
        0xd6, 0x00, 0x10, // CALL 0010
        0x0f, // reserved
        0x4c, 2, 0x4a, 0xfe, // LD R4,#2 and DJNZ R4 back to itself
        0xaf, // RET
    ]);
    cpu.r[SP] = 0x80;
    for _ in 0..5 {
        cpu.step(&mut b).expect("an instruction");
    }
    assert_eq!((cpu.pc, cpu.r[4], cpu.r[SP]), (15, 0, 0x80));
    assert_eq!(cpu.cycles(), 2 * (20 + 6 + 12 + 10 + 14));
    assert_eq!(cpu.step(&mut b), Err(Halt::Crashed));
}

#[test]
fn timer_interrupts_save_flags_and_return_to_the_next_instruction() {
    for t in 0..2 {
        let (mut cpu, mut b) = program(&[0x9f, 0xff]); // EI, NOP
        let vector = 8 + 2 * t;
        b.0[vector..vector + 2].copy_from_slice(&[0x08, 0x00]);
        b.0[0x800] = 0xbf; // IRET
        cpu.r[SP] = 0x80;
        cpu.r[FLAGS] = S | C;
        cpu.r[IMR] = 0x10 << t;
        cpu.write(&mut b, IRQ as u8, 0x30);
        assert_eq!(cpu.r[IRQ], 0);
        cpu.r[PRE - 2 * t] = 6; // internal, divide by four, single pass
        cpu.r[T0 - 2 * t] = 3;
        cpu.write(&mut b, TMR as u8, 3 << (2 * t));
        cpu.step(&mut b).expect("an instruction");
        assert_eq!(cpu.r[IRQ], 0);
        cpu.step(&mut b).expect("an instruction");
        assert_eq!(cpu.r[IRQ], 0x10 << t);
        cpu.step(&mut b).expect("an instruction");
        assert_eq!((cpu.pc, cpu.r[SP], cpu.r[IRQ]), (0x800, 0x7d, 0));
        cpu.r[FLAGS] = 0;
        cpu.step(&mut b).expect("an instruction");
        assert_eq!((cpu.pc, cpu.r[SP], cpu.r[FLAGS]), (14, 0x80, S | C));
        assert_eq!(cpu.cycles(), 2 * (6 + 6 + 27 + 16));
    }
}
