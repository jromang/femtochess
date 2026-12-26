//! The words that the JITs emit, recorded: a change that is not meant to alter the emitted code
//! must leave each of them as it is, and then nothing has to be measured again on the board.
//!
//! `words.tsv` holds, for each group of programs, how many images were published and the digest of
//! their words. An image is taken as the platform gets it, before it is bound to an address. Then
//! its second translation is asked for in turn for every part of the text, as if a search had
//! found that part busy (for the first few images of a group).
//!
//! The code differs in the builds that check it, which count the guest's instructions: the first
//! column says which build a line is of. The board's is `plain`:
//!
//! ```sh
//! cargo nextest run -p femtochess-retro-cpu -p femtochess-retro --lib \
//!     --features m68k-jit,h8-jit,avr-jit,sparc-jit,arm-jit -E 'test(/(opcodes|jit::words)::/)'
//! ```
//!
//! After a change that is meant to alter the code, record it again with `FEMTOCHESS_BLESS=1`, in
//! both builds. `FEMTOCHESS_DUMP=folder` writes the words of each image, to compare two builds.
//!
//! Each test needs a process of its own, as nextest gives it: a process has one platform.

use crate::jit68k::Program;
use crate::rv32::{Call, Image, Native, tier::Plan};
use sha2::{Digest, Sha256};
use std::cell::{Cell, RefCell};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const BUILD: &str = if cfg!(feature = "jit-check") {
    "checked"
} else {
    "plain"
};

/// Where the board's PSRAM starts: the address of every first translation.
const FIRST: u32 = 0x4800_0000;
/// The profile counts for each 64 bytes of text, and a second translation takes six such parts.
const PARTS: usize = 6;
/// How many images of a group are translated a second time.
const TWICE: usize = 4;

thread_local! {
    static SEEN: RefCell<Vec<Vec<u32>>> = const { RefCell::new(Vec::new()) };
    /// How many first translations of the group there were.
    static FIRSTS: Cell<usize> = const { Cell::new(0) };
    /// Whether the image is a second translation that was asked for here.
    static SECOND: Cell<bool> = const { Cell::new(false) };
}

/// Accepts an image and runs nothing: the processor's interpreter goes on alone.
#[derive(Debug)]
struct Declined;
impl Native for Declined {
    fn enter(&self, _: Call<'_>) {}
}

fn publish(image: &mut Image) -> Option<Arc<dyn Native>> {
    let mut words = image.words().to_vec();
    if let Some(Plan::Ready(hot)) = &image.plan {
        if !SECOND.get() {
            return Some(Arc::new(Declined));
        }
        words.extend(hot.words());
        words.extend(hot.labels().flat_map(|(entry, at)| [entry as u32, at]));
    }
    SEEN.with_borrow_mut(|seen| seen.push(words));
    image.bind(FIRST, None)?;
    if let Some(Plan::Warm(seed)) = &image.plan
        && FIRSTS.replace(FIRSTS.get() + 1) < TWICE
    {
        SECOND.set(true);
        for first in (0..seed.parts()).step_by(PARTS) {
            seed.busy(first..first + PARTS).publish(image.bounds);
        }
        SECOND.set(false);
    }
    Some(Arc::new(Declined))
}

fn execute(
    program: &Arc<Program>,
    _: &mut [u32; 8],
    _: &mut crate::jit68k::Ram,
    _: u32,
) -> Option<u32> {
    SEEN.with_borrow_mut(|seen| seen.push(program.words().to_vec()));
    None
}

/// Makes this process's JITs show their words, and run nothing.
pub fn install() {
    crate::rv32::install_regions(publish);
    crate::jit68k::install(execute);
}

/// Compares what this test's thread has published with the line `name`.
pub fn check(name: &str) {
    let seen = SEEN.take();
    FIRSTS.set(0);
    assert!(!seen.is_empty(), "{name}: nothing was translated");
    if let Some(folder) = std::env::var_os("FEMTOCHESS_DUMP") {
        dump(Path::new(&folder), name, &seen);
    }
    let mut digest = Sha256::new();
    for words in &seen {
        digest.update((words.len() as u64).to_le_bytes());
        digest.update(bytemuck::cast_slice::<_, u8>(words));
    }
    let digest = digest.finalize();
    let digest = digest[..8].iter().fold(String::new(), |mut hex, byte| {
        write!(hex, "{byte:02x}").expect("written");
        hex
    });
    let now = format!("{}\t{digest}", seen.len());
    let key = format!("{BUILD}\t{name}");
    if std::env::var_os("FEMTOCHESS_BLESS").is_some() {
        return bless(&key, &now);
    }
    let text = std::fs::read_to_string(path()).expect("words.tsv");
    let recorded = text
        .lines()
        .find_map(|line| line.strip_prefix(&key)?.strip_prefix('\t'));
    assert_eq!(Some(now.as_str()), recorded, "{key}: other words");
}

fn path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/rv32/tests/words.tsv")
}

/// Puts a line in its place, one process at a time.
fn bless(key: &str, value: &str) {
    use std::io::{Read as _, Seek as _, Write as _};
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path())
        .expect("words.tsv");
    file.lock().expect("locked");
    let mut text = String::new();
    file.read_to_string(&mut text).expect("read");
    let start = format!("{key}\t");
    let mut lines: Vec<String> = text
        .lines()
        .filter(|line| !line.starts_with(&start))
        .map(String::from)
        .collect();
    lines.push(format!("{start}{value}"));
    lines.sort();
    file.set_len(0).expect("emptied");
    file.rewind().expect("rewound");
    file.write_all((lines.join("\n") + "\n").as_bytes())
        .expect("written");
}

fn dump(folder: &Path, name: &str, seen: &[Vec<u32>]) {
    std::fs::create_dir_all(folder).expect("a folder");
    let mut text = String::new();
    for (i, words) in seen.iter().enumerate() {
        for (at, word) in words.iter().enumerate() {
            writeln!(text, "{i} {at:05x} {word:08x}").expect("written");
        }
    }
    let file = format!("{BUILD}-{}.txt", name.replace(' ', "-"));
    std::fs::write(folder.join(file), text).expect("written");
}
