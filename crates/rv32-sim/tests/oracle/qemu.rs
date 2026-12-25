//! `qemu-riscv32` as the oracle. The results it gave for one program are kept in `qemu.txt`, which
//! every run of the tests compares with; the programs of other seeds need QEMU itself.

use crate::program::{CODE, DATA, Program};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

const RECORDED: &str = include_str!("qemu.txt");
const SEED: u32 = 270;
const ROUNDS: usize = 24;

/// A static executable: the code, then the data.
fn elf(program: &Program) -> Vec<u8> {
    const HEADERS: u32 = 52 + 2 * 32;
    const PAGE: u32 = 0x1000;
    let (code, data) = (program.code(), program.data());
    let data_at = (PAGE + code.len() as u32).next_multiple_of(PAGE);
    let mut file = b"\x7fELF\x01\x01\x01\0\0\0\0\0\0\0\0\0".to_vec();
    let half = |file: &mut Vec<u8>, value: u16| file.extend(value.to_le_bytes());
    let word = |file: &mut Vec<u8>, value: u32| file.extend(value.to_le_bytes());
    half(&mut file, 2); // ET_EXEC
    half(&mut file, 243); // EM_RISCV
    for value in [1, CODE, 52, 0, 1] {
        // version, entry, program headers, no sections, EF_RISCV_RVC
        word(&mut file, value);
    }
    for value in [52, 32, 2, 0, 0, 0] {
        half(&mut file, value);
    }
    const READ_EXECUTE: u32 = 5;
    const READ_WRITE: u32 = 6;
    for (at, address, length, access) in [
        (PAGE, CODE, code.len() as u32, READ_EXECUTE),
        (data_at, DATA, data.len() as u32, READ_WRITE),
    ] {
        for value in [1, at, address, address, length, length, access, PAGE] {
            word(&mut file, value);
        }
    }
    assert_eq!(file.len(), HEADERS as usize);
    file.resize(PAGE as usize, 0);
    file.extend(code);
    file.resize(data_at as usize, 0);
    file.extend(data);
    file
}

fn run(program: &Program, folder: &Path) -> Vec<u32> {
    use std::os::unix::fs::PermissionsExt as _;
    let path = folder.join("program.elf");
    std::fs::write(&path, elf(program)).expect("the program is written");
    let executable = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(&path, executable).expect("the program is executable");
    let output = Command::new("qemu-riscv32")
        .args(["-cpu", "max"])
        .arg(&path)
        .output()
        .expect("qemu-riscv32 is installed");
    assert!(output.status.success(), "{output:?}");
    output
        .stdout
        .as_chunks()
        .0
        .iter()
        .map(|bytes| u32::from_le_bytes(*bytes))
        .collect()
}

fn listing(program: &Program, results: &[u32]) -> String {
    assert_eq!(results.len(), program.tested.len());
    let mut text = String::new();
    for (word, result) in program.tested.iter().zip(results) {
        writeln!(text, "{word:08x} {result:08x}").expect("a string takes all");
    }
    text
}

/// The first difference: an instruction's number, its bits, and its result.
fn compare(ours: &str, theirs: &str) {
    for (index, (ours, theirs)) in ours.lines().zip(theirs.lines()).enumerate() {
        assert_eq!(ours, theirs, "instruction {index}");
    }
    assert_eq!(ours.lines().count(), theirs.lines().count());
}

#[test]
fn every_instruction_gives_the_results_recorded_from_qemu() {
    let program = Program::random(SEED, ROUNDS);
    let recorded: String = RECORDED
        .lines()
        .filter(|line| !line.starts_with('#'))
        .flat_map(|line| [line, "\n"])
        .collect();
    compare(&listing(&program, &program.interpret()), &recorded);
}

/// Also checks the recorded results; with `FEMTOCHESS_RECORD=1`, writes them again.
#[test]
#[ignore = "needs qemu-riscv32"]
fn measure_the_interpreter_against_qemu() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let program = Program::random(SEED, ROUNDS);
    let results = listing(&program, &run(&program, &folder));
    let recorded = format!(
        "# What qemu-riscv32 answers to the program of seed {SEED}: an instruction, its result.\n\
         # Generated: FEMTOCHESS_RECORD=1 cargo test -p femtochess-rv32-sim -- --ignored qemu\n\
         {results}"
    );
    if std::env::var_os("FEMTOCHESS_RECORD").is_some() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/oracle/qemu.txt");
        std::fs::write(path, &recorded).expect("the results are written");
    } else {
        compare(RECORDED, &recorded);
    }
    let mut instructions = 0;
    for seed in 0..200 {
        let program = Program::random(seed, 200);
        let theirs = listing(&program, &run(&program, &folder));
        compare(&listing(&program, &program.interpret()), &theirs);
        instructions += program.tested.len();
    }
    eprintln!("{instructions} results alike");
}
