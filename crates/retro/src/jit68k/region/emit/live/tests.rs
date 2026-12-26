use super::super::{CV, Code, D, Emitter, Inst, NZ, Reg, Resume, SideExits, T, Test, V, X, ZERO};
use super::*;

/// Some code with its guards, whose exits differ in nothing.
#[derive(Default)]
struct Run {
    code: Code,
    guards: Vec<Guard<Recovery>>,
}

impl Emitter for Run {
    fn code(&mut self) -> &mut Code {
        &mut self.code
    }
}

impl SideExits for Run {
    type Recovery = Recovery;
    const MAX_EXIT_WORDS: usize = 0;
    const FLUSH_AT: usize = usize::MAX;
    fn guards(&mut self) -> &mut Vec<Guard<Recovery>> {
        &mut self.guards
    }
    fn recover(&mut self, _: Recovery) {}
}

impl Run {
    fn new(write: impl FnOnce(&mut Self)) -> Self {
        let mut run = Self::default();
        write(&mut run);
        run
    }

    fn guard(&mut self, test: Test, reg: Reg) {
        let recovery = Recovery {
            resume: Resume::Linked(0x10),
            pending: 0,
            prior: 0,
            flags: None,
            rom_probe: None,
            merge_byte: None,
            replay: Replay::default(),
        };
        self.exit_if(test, reg, ZERO, recovery);
    }

    /// The guard of most runs, which looks at the flags.
    fn check(&mut self) {
        self.guard(Test::Eq, NZ);
    }

    fn clear(&mut self, reg: Reg) {
        self.li(reg, 0);
    }

    fn forward(&mut self) {
        width::forward(&mut self.code, &self.guards);
    }

    /// Moves what only the exits need to them. Returns the instructions to replay.
    fn sink(&mut self) -> Vec<Word> {
        let mut words = Vec::new();
        sink(&mut self.code, &mut self.guards, 0, &mut words);
        words
    }
}

fn copy(rd: Reg, rs: Reg) -> Word {
    Inst::copy(rd, rs).encode()
}

#[test]
fn reuses_signed_words_after_a_partial_register_write() {
    let merged = |run: &mut Run| {
        run.sext_h(NZ, V);
        run.xor(T, D.at(0), V);
        run.zext_h(T, T);
        run.xor(D.at(0), D.at(0), T);
        run.check();
    };
    let mut run = Run::new(|run| {
        merged(run);
        run.sext_h(T, D.at(0));
        run.addi(V, T, 1);
    });
    let expected = Run::new(|run| {
        run.mov(T, NZ);
        run.addi(V, NZ, 1);
    });
    run.forward();
    assert_eq!(run.code[5..], expected.code[..]);
    // Reading the high half must still use D.
    let mut high = Run::new(|run| {
        merged(run);
        run.srli(V, D.at(0), 16);
    });
    let last = high.code[5];
    high.forward();
    assert_eq!(high.code[5], last);
}

#[test]
fn byte_equivalence_does_not_imply_word_equivalence() {
    let mut run = Run::new(|run| {
        run.sext_b(NZ, V);
        run.andi(D.at(0), D.at(0), !255);
        run.or(D.at(0), D.at(0), V);
        run.sext_b(T, D.at(0));
        run.sext_h(V, D.at(0));
    });
    let last = run.code[4];
    run.forward();
    assert_eq!(run.code[3..], [copy(T, NZ), last]);
}

#[test]
fn forwarding_stops_at_redefinitions_and_rom_joins() {
    let mut run = Run::new(|run| {
        run.mov(T, D.at(0));
        run.clear(D.at(0));
        run.mov(V, T);
    });
    run.forward();
    assert_eq!(run.code[2], copy(V, T));
    let mut run = Run::new(|run| {
        run.mov(T, D.at(0));
        run.check();
        run.mov(V, D.at(0));
        run.mov(NZ, T);
        run.mov(CV, V);
    });
    run.guards[0].recovery.rom_probe = Some(0);
    run.forward();
    assert_eq!(run.code[3..], [copy(NZ, T), copy(CV, V)]);
}

#[test]
fn replay_lists_are_disjoint_and_bounded() {
    let clear = |reg| copy(reg, ZERO);
    let six = || (0..6).map(|i| clear(D.at(i)));
    let mut words = Vec::new();
    let mut first = Replay::default();
    let mut second = Replay::default();
    for word in six() {
        assert!(first.push(&mut words, word));
    }
    assert!(!first.push(&mut words, clear(X)));
    assert!(second.push(&mut words, clear(CV)));
    let mut code = Code::default();
    second.emit(&words, &mut code);
    first.emit(&words, &mut code);
    assert_eq!(code[0], clear(CV));
    assert!(code[1..].iter().copied().eq(six().rev()));
    words.resize(1 << 16, Word::NOP);
    assert!(!Replay::default().push(&mut words, clear(T)));
}

#[test]
fn internal_back_edge_keeps_the_original_definitions() {
    let mut run = Run::new(|run| {
        run.mov(CV, X);
        run.check();
        run.clear(CV);
        run.jump_to(1);
    });
    let before = run.code.to_vec();
    let mut words = Vec::new();
    optimize(&mut run.code, &mut run.guards, 0, &mut words);
    assert!(words.is_empty());
    assert_eq!(run.code[..], before);
}

#[test]
fn replay_keeps_order_and_branch_operands() {
    let mut run = Run::new(|run| {
        run.mov(T, V);
        run.mov(CV, T);
        run.mov(NZ, X);
        run.check();
        run.clear(CV);
        run.clear(T);
        run.clear(NZ);
    });
    let before = run.code.to_vec();
    let words = run.sink();
    assert_eq!(run.code[..2], [Word::NOP; 2]);
    assert_eq!(run.code[2..], before[2..]);
    let mut replay = Code::default();
    run.guards[0].recovery.replay.emit(&words, &mut replay);
    assert_eq!(replay[..], before[..2]);
}

#[test]
fn earlier_exit_preserves_inputs_of_later_replay() {
    let mut run = Run::new(|run| {
        run.mov(V, X);
        run.check();
        run.mov(CV, V);
        run.check();
        run.clear(CV);
        run.clear(V);
    });
    let words = run.sink();
    assert_eq!(run.code[0], copy(V, X));
    assert_eq!(run.code[2], Word::NOP);
    assert_eq!(words, [copy(CV, V)]);
}

#[test]
fn never_delay_a_clobbered_source_load_or_rom_retry() {
    // The guard consumes V so the overwrite cannot move with the copy.
    let mut run = Run::new(|run| {
        run.lbu(V, D.at(0), 0);
        run.mov(CV, V);
        run.clear(V);
        run.guard(Test::Eq, V);
        run.clear(CV);
        run.clear(V);
    });
    let before = run.code.to_vec();
    run.sink();
    assert_eq!(run.code[..], before);
    let mut run = Run::new(|run| {
        run.mov(CV, V);
        run.check();
        run.clear(CV);
    });
    run.guards[0].recovery.rom_probe = Some(0);
    let before = run.code.to_vec();
    run.sink();
    assert_eq!(run.code[..], before);
}
