use super::*;
use crate::{Code, Emitter, Test};

const T0: Reg = Reg::new(5);
const T1: Reg = Reg::new(6);
const T2: Reg = Reg::new(7);
const ZERO: Reg = Reg::ZERO;

fn code(write: impl FnOnce(&mut Code)) -> Vec<Word> {
    let mut code = Code::default();
    write(&mut code);
    code.to_vec()
}

fn linked(mut code: Vec<Word>, entries: &[usize]) -> Vec<Word> {
    let mut needs = vec![0; code.len() + 1];
    super::linked(&mut code, entries.iter().copied(), &mut needs).expect("linked code");
    code
}

/// A jump that leaves the address of what follows it: a call.
fn call(bytes: i32) -> Word {
    crate::code::jump(Reg::RA, bytes)
        .expect("in reach")
        .encode()
}

#[test]
fn both_ways_must_replace_a_value_before_it_can_go() {
    let program = |replaced: [bool; 2], compared: Reg| {
        code(|code| {
            code.li(T0, 1);
            code.branch_to(Test::Eq, compared, ZERO, 4);
            for replaced in replaced {
                if replaced {
                    code.li(T0, 0);
                } else {
                    code.sw(T0, T1, 0);
                }
                if code.len() == 3 {
                    code.jump_to(5);
                }
            }
            code.ret();
        })
    };
    for replaced in [[false, true], [true, false]] {
        let before = program(replaced, ZERO);
        assert_eq!(linked(before.clone(), &[0])[0], before[0]);
    }
    let tested = program([true, true], T0);
    assert_eq!(linked(tested.clone(), &[0])[0], tested[0]);
    assert_eq!(linked(program([true, true], ZERO), &[0])[0], Word::NOP);
}

#[test]
fn loops_and_calls_keep_every_register() {
    for transfer in 0..3 {
        let before = code(|code| {
            code.li(T0, 1);
            match transfer {
                0 => code.jump_to(0),
                1 => code.push(call(8)),
                _ => code.ret(),
            }
            code.li(T0, 0);
            code.li(T0, 0);
        });
        assert_eq!(linked(before.clone(), &[0])[0], before[0]);
    }
}

#[test]
fn a_sign_extension_joins_what_makes_its_operand() {
    type Write = fn(&mut Code);
    let cases: [(Write, Write, Write); 3] = [
        (
            |code| code.lbu(T0, T1, -1),
            |code| code.sext_b(T2, T0),
            |code| code.lb(T2, T1, -1),
        ),
        (
            |code| code.lhu(T0, T1, 2),
            |code| code.sext_h(T2, T0),
            |code| code.lh(T2, T1, 2),
        ),
        (
            |code| code.srli(T0, T1, 16),
            |code| code.sext_h(T2, T0),
            |code| code.srai(T2, T1, 16),
        ),
    ];
    for (producer, extension, joined) in cases {
        let last: Write = |code| code.li(T0, 0);
        let before = code(|code| {
            producer(code);
            extension(code);
            last(code);
        });
        let mut expected = code(joined);
        expected.extend([Word::NOP, before[2]]);
        assert_eq!(linked(before.clone(), &[0]), expected);
        // Not if something else jumps between them, or wants the first value.
        assert_eq!(linked(before.clone(), &[0, 1]), before);
        assert_eq!(linked(before[..2].to_vec(), &[0]), before[..2]);
    }
    let in_place = code(|code| {
        code.lbu(T0, T1, 0);
        code.sext_b(T0, T0);
    });
    let joined = code(|code| code.lb(T0, T1, 0));
    assert_eq!(linked(in_place, &[0]), [joined[0], Word::NOP]);
    // Each extension goes with its own width.
    let others = code(|code| {
        code.lbu(T0, T1, 0);
        code.srli(T0, T1, 15);
        code.sext_h(T0, T0);
    });
    assert_eq!(signed_result(others[0], others[2]), None);
    assert_eq!(signed_result(others[1], others[2]), None);
}

#[test]
fn an_address_is_folded_into_its_access_once() {
    let in_place = code(|code| {
        code.addi(T0, T0, 1);
        code.lbu(T0, T0, 0);
    });
    assert_eq!(linked(in_place.clone(), &[0]), in_place);
    let before = code(|code| {
        code.addi(T0, T1, 1);
        code.lbu(T0, T0, 0);
    });
    let folded = code(|code| code.lbu(T0, T1, 1));
    assert_eq!(linked(before.clone(), &[0]), [Word::NOP, folded[0]]);
    assert_eq!(linked(before.clone(), &[0, 1]), before);
}

#[test]
fn chains_stop_at_calls_at_loops_and_out_of_reach() {
    let mut chain = code(|code| {
        code.branch_to(Test::Ne, ZERO, ZERO, 2);
        code.push(call(8));
        code.jump_to(3);
        code.jump_to(4);
        code.ret();
        code.jump_to(1);
    });
    let expected = code(|code| {
        code.branch_to(Test::Ne, ZERO, ZERO, 4);
        code.push(call(8));
        code.jump_to(4);
        code.jump_to(4);
        code.ret();
        code.jump_to(1);
    });
    assert_eq!(thread_edges(&mut chain), 2);
    assert_eq!(chain, expected);
    let mut cycle = code(|code| {
        code.jump_to(1);
        code.jump_to(0);
    });
    assert_eq!(thread_edges(&mut cycle), 0);
    let mut far = code(|code| {
        code.branch_to(Test::Eq, ZERO, ZERO, 1);
        code.jump_to(1024);
        code.extend([Word::NOP; 1023]);
    });
    assert_eq!(thread_edges(&mut far), 0);
}

#[test]
fn only_a_jump_that_nothing_else_reaches_is_folded() {
    let before = code(|code| {
        code.branch_to(Test::Eq, ZERO, ZERO, 2);
        code.jump_to(3);
        code.ret();
        code.ret();
    });
    let direct = code(|code| code.branch_to(Test::Ne, ZERO, ZERO, 3));
    assert_eq!(linked(before.clone(), &[0])[..2], [direct[0], Word::NOP]);
    assert_eq!(linked(before.clone(), &[0, 1]), before);
}
