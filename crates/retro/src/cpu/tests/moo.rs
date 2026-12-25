//! SingleStepTests' MOO files, the binary form of the x86 suites, which were recorded from real
//! processors (https://github.com/dbalsom/moo, format 1.2). The bus's cycles are left out: they
//! depend on what the prefetch queue holds, which the cores do not model.

use super::json::{files, head};
use super::{Case, RAM, State};

/// The registers, in the order of the format's mask.
const REGISTERS: [&str; 14] = [
    "ax", "bx", "cx", "dx", "cs", "ss", "ds", "es", "sp", "bp", "si", "di", "ip", "flags",
];

/// Reads `N` bytes from the front of `bytes`.
fn take<const N: usize>(bytes: &mut &[u8]) -> Option<[u8; N]> {
    let (first, rest) = bytes.split_first_chunk::<N>()?;
    *bytes = rest;
    Some(*first)
}

fn long(bytes: &mut &[u8]) -> Option<u32> {
    take(bytes).map(u32::from_le_bytes)
}

/// The next chunk, its name and its content; `None` at the end, or where the file was cut.
fn chunk<'a>(bytes: &mut &'a [u8]) -> Option<([u8; 4], &'a [u8])> {
    let name = take::<4>(bytes)?;
    let length = usize::try_from(long(bytes)?).ok()?;
    let (content, rest) = bytes.split_at_checked(length)?;
    *bytes = rest;
    Some((name, content))
}

impl State {
    /// Adds the registers and the memory of an `INIT` or `FINA` chunk.
    fn add_chunks(&mut self, mut bytes: &[u8]) -> Option<()> {
        while let Some((name, mut content)) = chunk(&mut bytes) {
            match &name {
                b"REGS" => {
                    let mask = u16::from_le_bytes(take(&mut content)?);
                    for (bit, register) in REGISTERS.iter().enumerate() {
                        if mask >> bit & 1 != 0 {
                            let value = u16::from_le_bytes(take(&mut content)?);
                            self.registers.insert((*register).to_string(), value.into());
                        }
                    }
                }
                b"RAM " => {
                    let memory = self.memories.entry(RAM.to_string()).or_default();
                    for _ in 0..long(&mut content)? {
                        let address = long(&mut content)?;
                        memory.insert(address, take::<1>(&mut content)?[0].into());
                    }
                }
                _ => {}
            }
        }
        Some(())
    }
}

fn case(mut bytes: &[u8]) -> Option<Case> {
    long(&mut bytes)?;
    let mut case = Case {
        steps: 1,
        ..Case::default()
    };
    while let Some((name, mut content)) = chunk(&mut bytes) {
        match &name {
            b"NAME" => {
                long(&mut content)?;
                case.name = String::from_utf8_lossy(content).into_owned();
            }
            b"INIT" => {
                case.initial.add_chunks(content)?;
                case.expected = case.initial.clone();
            }
            b"FINA" => case.expected.add_chunks(content)?,
            _ => {}
        }
    }
    Some(case)
}

/// The cases of a fetched suite, by opcode.
pub(in crate::cpu) fn fetched(folder: &str) -> impl Iterator<Item = (String, Vec<Case>)> {
    files(folder).into_iter().map(|(kind, path)| {
        let bytes = head(&path);
        let mut rest = bytes.as_slice();
        let mut cases = Vec::new();
        while let Some((name, content)) = chunk(&mut rest) {
            if &name == b"TEST" {
                cases.push(case(content).unwrap_or_else(|| panic!("{kind}: a test is cut short")));
            }
        }
        (kind, cases)
    })
}

#[test]
fn a_test_is_read_from_its_chunks() {
    let chunk = |name: &[u8; 4], content: &[u8]| {
        let length = u32::try_from(content.len()).expect("a short chunk");
        [name.as_slice(), &length.to_le_bytes(), content].concat()
    };
    // AX and FLAGS, then a byte of memory; and AX alone after.
    let registers = chunk(b"REGS", &[0x01, 0x20, 0x34, 0x12, 0x02, 0xf0]);
    let memory = chunk(b"RAM ", &[1, 0, 0, 0, 0x00, 0x01, 0x0f, 0x00, 0x90]);
    let before = chunk(b"INIT", &[registers, memory].concat());
    let after = chunk(b"FINA", &chunk(b"REGS", &[0x01, 0x00, 0x35, 0x12]));
    let case = case(&[vec![0; 4], before, after].concat()).expect("a whole test");
    assert_eq!(case.initial.registers["ax"], 0x1234);
    assert_eq!(case.expected.registers["ax"], 0x1235);
    assert_eq!(case.expected.registers["flags"], 0xf002);
    assert_eq!(case.expected.memories[RAM][&0xf_0100], 0x90);
}
