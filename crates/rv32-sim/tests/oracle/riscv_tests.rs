//! The official riscv-tests (riscv-software-src/riscv-tests), as built in the repository that
//! `crates/xtask/test-data.toml` pins. A test enters its next case number in gp, and ends with an
//! `ecall` with gp at 1 when all of them passed.

use femtochess_rv32_sim::{Backing, Cause, Code, Hart, Memory, Section, Segment};
use std::path::Path;
use std::sync::Arc;

/// What the emitters use: RV32I, M, C, Zba, Zbb and Zbs.
const SUITES: [&str; 6] = [
    "rv32ui-p-",
    "rv32um-p-",
    "rv32uc-p-",
    "rv32uzba-p-",
    "rv32uzbb-p-",
    "rv32uzbs-p-",
];
/// One writes instructions and runs them, the other needs accesses that are not aligned. The
/// interpreter refuses both on purpose.
const REFUSED: [&str; 2] = ["rv32ui-p-fence_i", "rv32ui-p-ma_data"];

const MRET: [u8; 4] = 0x3020_0073u32.to_le_bytes();

struct Elf<'a>(&'a [u8]);

impl Elf<'_> {
    fn half(&self, at: usize) -> usize {
        u16::from_le_bytes([self.0[at], self.0[at + 1]]).into()
    }

    fn word(&self, at: usize) -> usize {
        let bytes = self.0[at..at + 4].try_into().expect("four bytes");
        u32::from_le_bytes(bytes) as usize
    }

    /// Address, content and whether it can be written, of each loaded part.
    fn loaded(&self) -> Vec<(u32, Vec<u8>, bool)> {
        let (headers, size, count) = (self.word(28), self.half(42), self.half(44));
        (0..count)
            .map(|i| headers + i * size)
            .filter(|&header| self.word(header) == 1)
            .map(|header| {
                let field = |i: usize| self.word(header + 4 * i);
                let mut bytes = self.0[field(1)..field(1) + field(4)].to_vec();
                bytes.resize(field(5).next_multiple_of(4), 0);
                (field(3) as u32, bytes, field(6) & 1 == 0)
            })
            .collect()
    }

    /// The address of the symbol `name`.
    fn symbol(&self, name: &str) -> Option<u32> {
        let (sections, size, count) = (self.word(32), self.half(46), self.half(48));
        let field = |section: usize, i: usize| self.word(sections + section * size + 4 * i);
        let table = (0..count).find(|&section| field(section, 1) == 2)?;
        let names = field(field(table, 6), 4);
        (0..field(table, 5) / 16)
            .map(|i| field(table, 4) + 16 * i)
            .find(|&symbol| {
                self.0[names + self.word(symbol)..].starts_with(format!("{name}\0").as_bytes())
            })
            .map(|symbol| self.word(symbol + 4) as u32)
    }
}

/// From the return to user mode on, which ends the set-up of a machine mode that the interpreter
/// lacks.
fn run(path: &Path) {
    let name = path.display();
    let file = std::fs::read(path).expect("a test's file");
    let elf = Elf(&file);
    let set_up = elf.symbol("reset_vector").expect("the set-up");
    let mut parts = elf.loaded();
    let (base, bytes, _) = &parts[0];
    let start = (set_up..)
        .take(bytes.len())
        .find(|address| bytes[(address - base) as usize..].starts_with(&MRET))
        .expect("the end of the set-up")
        + 4;
    let words = |bytes: &[u8]| {
        let words = bytes.as_chunks().0.iter();
        words.map(|bytes| u32::from_le_bytes(*bytes)).collect()
    };
    // One of the tests writes to data that lies in its code: all of it is read from the memory.
    let nothing_to_read = Section::new(0, Vec::new());
    let code = parts
        .iter()
        .filter(|(_, _, writable)| !writable)
        .map(|(base, bytes, _)| Section::new(*base, words(bytes)));
    let code = std::iter::once(nothing_to_read)
        .chain(code)
        .map(Arc::new)
        .collect();
    let segments = parts
        .iter_mut()
        .map(|(base, bytes, _)| Segment {
            name: "test",
            base: *base,
            backing: Backing::Writable(bytes),
        })
        .collect();
    let (code, mut memory) = (Code::new(code), Memory::new(segments));
    let mut hart = Hart::new(start);
    for _ in 0..100_000 {
        if let Err(trap) = hart.step(&code, &mut memory) {
            assert_eq!(
                (trap.word, trap.cause),
                (0x73, Cause::Unknown),
                "{name}: {trap}"
            );
            assert_eq!(hart.x[3], 1, "{name}: case {}", hart.x[3] >> 1);
            return;
        }
    }
    panic!("{name}: no end");
}

#[test]
#[ignore = "needs the fetched data"]
fn the_official_tests_pass() {
    let folder = femtochess_test_support::data("riscv/bonsai/misc/riscv-tests-isa");
    let mut passed = 0;
    for entry in std::fs::read_dir(folder).expect("the tests' folder") {
        let path = entry.expect("a file").path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if SUITES.iter().any(|suite| name.starts_with(suite))
            && path.extension().is_none()
            && !REFUSED.contains(&name)
        {
            run(&path);
            passed += 1;
        }
    }
    // 40 + 8 + 1 + 3 + 18 + 8.
    assert_eq!(passed, 78);
}
