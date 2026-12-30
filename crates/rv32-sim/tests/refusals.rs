//! What the emitted code must never do, and how the interpreter says it did.

use femtochess_rv32_sim::{
    Access, Backing, Cause, Code, Fault, Inst, MapError, Memory, Refusal, Section, Segment, Trap,
    call,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

const CODE: u32 = 0x4800_0000;
const RAM: u32 = 0x2000_0000;
const ROM: u32 = 0x3000_0000;
const WORD: u32 = 0x3800_0000;
const RETURN: u32 = 0x8067;

#[test]
fn halfword_dispatch_reads_either_unsigned_offset_within_the_image() {
    // lhu a0,0(a0), then return to the simulated caller.
    let words = vec![0x0005_5503, RETURN, 0xfedc_8765];
    let code = Code::new(vec![Arc::new(Section::new(CODE, words))]);
    let read = |at| call(&code, CODE, [at, 0, 0, 0], Memory::new(Vec::new()), 10);
    assert_eq!(read(CODE + 8), Ok(0x8765));
    assert_eq!(read(CODE + 10), Ok(0xfedc));
    let odd = read(CODE + 9).expect_err("a halfword needs an even address");
    assert!(matches!(
        odd.cause,
        Cause::Memory(Fault {
            refusal: Refusal::Misaligned,
            ..
        })
    ));
    let past = read(CODE + 12).expect_err("the table ends with its last word");
    assert!(matches!(past.cause, Cause::Memory(_)));
}

#[test]
fn a_chained_jump_only_reaches_live_pages_and_their_tables() {
    let target = CODE + Code::ALIGNMENT;
    let mut code = Code::paged();
    // jr a0, then lw a0,8(a0) in the target mapping.
    let caller = Arc::new(Section::new(CODE, vec![0x0005_0067]));
    assert_eq!(
        Code::new(Vec::new()).map(Arc::clone(&caller)),
        Err(MapError::Fixed)
    );
    assert_eq!(code.map(Arc::clone(&caller)), Ok(()));
    assert_eq!(code.map(caller), Err(MapError::Occupied));
    assert_eq!(
        code.map(Arc::new(Section::new(
            target,
            vec![0x0085_2503, RETURN, 42],
        ))),
        Ok(())
    );
    let invoke = |code: &Code| call(code, CODE, [target, 0, 0, 0], Memory::new(Vec::new()), 10);
    assert_eq!(invoke(&code), Ok(42));
    assert!(!code.unmap(target + 4));
    assert!(code.unmap(target));
    assert!(!code.unmap(target));
    let trap = invoke(&code).expect_err("the destination mapping has been released");
    assert_eq!(trap.pc, CODE);
    assert_eq!(trap.cause, Cause::OutsideCode(target));
}

/// Calls `words` with a0 on 32 bytes of RAM, a1 on 32 bytes of ROM and a2 on a shared word.
fn run(words: &[u32], ram: &mut [u8; 32], shared: &AtomicU32) -> Result<u32, Box<Trap>> {
    let rom = [7; 32];
    let segment = |name, base, backing| Segment {
        name,
        base,
        backing,
    };
    let memory = Memory::new(vec![
        segment("ram", RAM, Backing::Writable(ram)),
        segment("rom", ROM, Backing::ReadOnly(&rom)),
        segment("word", WORD, Backing::Shared(shared)),
    ]);
    let code = Code::new(vec![Arc::new(Section::new(CODE, words.to_vec()))]);
    call(&code, CODE, [RAM, ROM, WORD, 3], memory, 100)
}

fn fault(words: &[u32]) -> Trap {
    let mut ram = [0; 32];
    let trap = run(words, &mut ram, &AtomicU32::new(0)).expect_err("a fault");
    assert_eq!(ram, [0; 32], "a refused store changes nothing");
    *trap
}

/// What was refused of the last instruction before a return.
fn refusal(word: u32) -> (Access, u32, Refusal) {
    let trap = fault(&[0x13, word, RETURN]);
    assert_eq!((trap.pc, trap.offset, trap.word), (CODE + 4, 4, word));
    let Cause::Memory(Fault {
        access,
        address,
        refusal,
        ..
    }) = trap.cause
    else {
        panic!("{trap}");
    };
    (access, address, refusal)
}

#[test]
fn an_access_stays_inside_the_memories_that_the_call_was_given() {
    let ram = |length| Refusal::Outside {
        name: "ram",
        base: RAM,
        length,
    };
    // sw a3,32(a0); sb a3,-1(a0); lw a3,32(a0); lbu a3,-1(a0)
    for (word, access, address) in [
        (0x02d5_2023, Access::Store, RAM + 32),
        (0xfed5_0fa3, Access::Store, RAM - 1),
        (0x0205_2683, Access::Load, RAM + 32),
        (0xfff5_4683, Access::Load, RAM - 1),
    ] {
        assert_eq!(refusal(word), (access, address, ram(32)));
    }
    // sw a3,0(a1): the ROM; sw a3,0(sp): the caller's part of the stack
    assert_eq!(
        refusal(0x00d5_a023),
        (Access::Store, ROM, Refusal::ReadOnly("rom"))
    );
    assert!(matches!(
        refusal(0x00d1_2023).2,
        Refusal::Outside { name: "stack", .. }
    ));
    // sh a3,1(a0); lb a3,0(a2)
    assert_eq!(
        refusal(0x00d5_10a3),
        (Access::Store, RAM + 1, Refusal::Misaligned)
    );
    assert_eq!(
        refusal(0x0006_0683),
        (Access::Load, WORD, Refusal::PartOfShared("word"))
    );
}

#[test]
fn a_fault_names_the_place_and_the_instruction() {
    let text = fault(&[0x13, 0x02d5_2023, RETURN]).to_string();
    assert_eq!(
        text,
        "at 0x48000004 (+0x4), 02d52023 Store { width: Word, rs1: 10, rs2: 13, offset: 32 }: \
         store of 4 bytes at 0x20000020: no memory is there; the nearest is `ram`, 0x20 bytes at \
         0x20000000"
    );
}

#[test]
fn the_code_neither_leaves_its_image_nor_runs_what_is_no_instruction() {
    // j +64; ret into a0; a zero word; rdcycle; a vector load through another register
    assert_eq!(
        fault(&[0x0400_006f, RETURN]).cause,
        Cause::OutsideCode(CODE + 64)
    );
    assert_eq!(fault(&[0x0005_0067]).cause, Cause::OutsideCode(RAM));
    for word in [0, 0xc000_2073, 0x0313_009f] {
        let trap = fault(&[word, RETURN]);
        assert_eq!((trap.inst, trap.cause), (None, Cause::Unknown));
    }
    // Past the last word.
    let trap = fault(&[0x13]);
    assert_eq!(trap.cause, Cause::OutsideCode(CODE + 4));
}

#[test]
fn a_call_ends_in_time_with_the_preserved_registers_as_they_were() {
    assert_eq!(fault(&[0x6f]).cause, Cause::TooLong(100));
    // li s1,1; addi sp,sp,-16
    for (word, register, after) in [(0x0010_0493, 9, 1), (0xff01_0113, 2, 0x1000_03f0)] {
        let trap = fault(&[word, RETURN]);
        assert!(
            matches!(trap.cause, Cause::NotRestored { register: r, after: a, .. }
                if r == register && a == after),
            "{trap}"
        );
    }
}

#[test]
fn a_wait_for_another_thread_is_not_work() {
    // lw a3,0(a2); beqz a3,-4; mv a0,a3
    let wait = [0x0006_2683, 0xfe06_8ee3, 0x0006_8513, RETURN];
    let shared = AtomicU32::new(0);
    let answer = std::thread::scope(|threads| {
        threads.spawn(|| {
            std::thread::yield_now();
            shared.store(42, Ordering::Release);
        });
        run(&wait, &mut [0; 32], &shared)
    });
    assert_eq!(answer.map_err(|trap| trap.to_string()), Ok(42));
}

#[test]
fn the_vector_transfers_move_sixteen_aligned_bytes_and_their_pointers() {
    // mv a5,a0; addi a3,a0,16; load q2; store q2; sub a0,a3,a5
    let copy = [
        0x0005_0793,
        0x0105_0693,
        0x0313_889f,
        0x8312_889f,
        0x40f6_8533,
        RETURN,
    ];
    let mut ram: [u8; 32] = std::array::from_fn(|i| if i < 16 { i as u8 + 1 } else { 0 });
    let result = run(&copy, &mut ram, &AtomicU32::new(0));
    assert_eq!(result.map_err(|trap| trap.to_string()), Ok(16));
    assert_eq!(ram[..16], ram[16..]);
    // With a5 eight bytes further on.
    let trap = fault(&[0x0085_0793, 0x0313_809f, RETURN]);
    assert_eq!(trap.inst, Some(Inst::VectorLoad { q: 0, rs1: 15 }));
    assert!(matches!(trap.cause, Cause::Memory(fault) if fault.refusal == Refusal::Misaligned));
}
