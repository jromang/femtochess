// Standalone RV32 assembler check. See corep4x/search.md for the pinned crate.
use asmkit::{Arch, CodeBuffer, Environment, riscv::*};

fn main() {
    let mut buffer = CodeBuffer::new(Environment::new(Arch::RISCV32));
    let mut asm = Assembler::new(&mut buffer);
    asm.sh2add(A0, A1, A0);
    asm.c_xor(A0, A2);
    asm.c_jr(RA);
    let code = buffer.finish().unwrap();
    let bytes = code.data();
    println!("{:02x?}", bytes);
    assert_eq!(bytes, [0x33, 0xc5, 0xa5, 0x20, 0x31, 0x8d, 0x82, 0x80]);
    std::fs::write("leaf.bin", bytes).unwrap();
}
