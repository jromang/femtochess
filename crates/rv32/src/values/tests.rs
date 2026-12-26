use super::*;
use crate::{Code, Emitter, Test};

const T0: Reg = Reg::new(5);
const T1: Reg = Reg::new(6);
const T2: Reg = Reg::new(7);
const S0: Reg = Reg::new(8);
const A0: Reg = Reg::new(10);
const A1: Reg = Reg::new(11);

fn code(write: impl FnOnce(&mut Code)) -> Vec<Word> {
    let mut code = Code::default();
    write(&mut code);
    code.to_vec()
}

fn optimized(mut code: Vec<Word>, entries: &[usize]) -> (Vec<Word>, Stats) {
    let stats = optimize(&mut code, entries.iter().copied()).expect("linked code");
    (code, stats)
}

#[test]
fn constants_are_folded_up_to_a_load_or_an_entry() {
    let program = |sum: Option<i32>| {
        code(|code| {
            code.li(T0, 4);
            match sum {
                None => code.addi(T1, T0, 7),
                Some(sum) => code.li(T1, sum),
            }
            code.lw(T0, A0, 0);
            code.li(T0, 3);
            code.ret();
        })
    };
    let (words, stats) = optimized(program(None), &[0]);
    assert_eq!((stats.constants, stats.dead), (1, 1));
    let mut expected = program(Some(11));
    expected[0] = Word::NOP;
    assert_eq!(words, expected);
    let (split, _) = optimized(program(None), &[1]);
    assert_eq!(split[1], program(None)[1]);
}

#[test]
fn a_scaled_index_is_one_instruction_if_nothing_else_needs_it() {
    let program = |needed: bool| {
        code(|code| {
            code.slli(T0, A0, 2);
            code.add(T1, T0, A1);
            if !needed {
                code.li(T0, 0);
            }
            code.ret();
        })
    };
    let (words, stats) = optimized(program(false), &[0]);
    assert_eq!(stats.fused, 1);
    assert_eq!(words[1], code(|code| code.sh2add(T1, A0, A1))[0]);
    assert_eq!(optimized(program(true), &[0]).1.fused, 0);
}

#[test]
fn an_offset_is_folded_but_not_the_value_stored() {
    let program = |offset: i32, value: Reg| {
        code(|code| {
            code.addi(T0, A0, offset);
            code.sw(value, T0, 4);
            code.li(T0, 0);
            code.ret();
        })
    };
    let (words, stats) = optimized(program(-8, T1), &[0]);
    assert_eq!(stats.fused, 1);
    assert_eq!(words[1], code(|code| code.sw(T1, A0, -4))[0]);
    // The value stored is the sum itself, or the offset would be out of range.
    assert_eq!(optimized(program(-8, T0), &[0]).1.fused, 0);
    assert_eq!(optimized(program(2047, T1), &[0]).1.fused, 0);
}

#[test]
fn a_jump_goes_past_another_one_which_keeps_its_entry() {
    let program = code(|code| {
        code.jump_to(1);
        code.jump_to(3);
        code.ret();
        code.ret();
    });
    let (words, stats) = optimized(program.clone(), &[0, 1]);
    assert_eq!(stats.fused, 1);
    assert_eq!(words[0], code(|code| code.jump_to(3))[0]);
    assert_eq!(words[1], program[1]);
}

#[test]
fn a_temporary_gets_a_free_register_of_the_compact_ones() {
    let program = |free: bool| {
        code(|code| {
            code.lw(T0, A0, 0);
            code.sw(T0, A0, 4);
            if free {
                code.li(S0, 0);
            } else {
                code.push(Word::NOP);
            }
            code.li(T0, 0);
            code.ret();
        })
    };
    let (words, stats) = optimized(program(true), &[0]);
    assert_eq!(stats.allocated, 1);
    let expected = code(|code| {
        code.lw(S0, A0, 0);
        code.sw(S0, A0, 4);
    });
    assert_eq!(words[..2], expected);
    assert_eq!(optimized(program(false), &[0]).1.allocated, 0);
}

#[test]
fn only_a_proven_loop_skips_its_constant() {
    let program = code(|code| {
        code.li(T0, 5);
        code.addi(T1, T1, 1);
        code.branch_to(Test::Ne, T1, T0, 0);
        code.ret();
    });
    let (words, stats) = optimized(program.clone(), &[0]);
    assert_eq!(stats.loops, 1);
    assert_eq!(words[2].offset(), Some(-4));
    assert_eq!(optimized(program, &[1]).1.loops, 0);
    let latch = code(|code| {
        code.addi(T1, T1, 1);
        code.branch_to(Test::Eq, T1, T2, 3);
        code.jump_to(0);
        code.ret();
    });
    let (words, stats) = optimized(latch, &[0]);
    assert_eq!(stats.loops, 1);
    assert_eq!(words[2], Word::NOP);
}
