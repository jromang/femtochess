//! Exercise the firmware's decoder with the production Python packer.
use std::process::Command;

use femtochess_board_logic::assets::{Error, restore};
use femtochess_i18n::Language;

fn size(bytes: &[u8]) -> usize {
    u32::from_le_bytes(*bytes.first_chunk().expect("a fixture size is four bytes")) as usize
}

struct Fixture {
    glyphs: usize,
    original: Vec<u8>,
    packed: Vec<u8>,
}

fn python(script: &str, argument: &str) -> Vec<u8> {
    let output = Command::new("python3")
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../boards/corep4x"))
        .args(["-c", script, argument])
        .output()
        .expect("Python should run");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

fn fixture(fault: &str) -> Fixture {
    let bytes = python(
        "import sys, test_pack; sys.stdout.buffer.write(test_pack.rust_fixture(sys.argv[1]))",
        fault,
    );
    let glyphs = size(&bytes[4..]);
    let (original, packed) = bytes[8..].split_at(size(&bytes));
    Fixture {
        glyphs,
        original: original.to_vec(),
        packed: packed.to_vec(),
    }
}

// Workspace tests enable the launcher's extra messages in Language::source().
// Compare the packer's output to the Rust sources without the launcher.
fn assert_firmware_text(language: Language, decoded: &str) {
    let desktop = python(
        "import sys, pack; sys.stdout.buffer.write((pack.LOCALES / 'desktop' / (sys.argv[1] + '.ftl')).read_bytes())",
        language.code(),
    );
    let source = language.source().as_bytes();
    let expected = source
        .strip_suffix(desktop.as_slice())
        .and_then(|base| base.strip_suffix(b"\n"))
        .unwrap_or(source);
    assert!(
        decoded.as_bytes() == expected,
        "the {} frame should match the firmware source byte for byte",
        language.code()
    );
}

#[test]
#[ignore = "needs Python with the firmware dependency group"]
fn valid_frames_can_still_hold_bad_data() {
    let count = Language::ALL.len();
    let crc = fixture("crc");
    let mut data = vec![0; crc.original.len()];
    assert!(matches!(
        restore(&crc.packed, &mut data, crc.glyphs, count),
        Err(Error::Checksum)
    ));
    let utf8 = fixture("utf8");
    let languages = restore(&utf8.packed, &mut data, utf8.glyphs, count).expect("valid boot data");
    assert!(matches!(languages.read("fr"), Err(Error::Text(_))));
}

#[test]
#[ignore = "needs Python with the firmware dependency group"]
fn firmware_reads_the_packers_output() {
    let Fixture {
        original,
        packed,
        glyphs,
    } = fixture("valid");
    let packed = packed.as_slice();
    let mut data = vec![0; original.len()];
    let count = Language::ALL.len();
    let languages = restore(packed, &mut data, glyphs, count).expect("a valid archive");
    assert_eq!(original, data);
    for language in Language::ALL.into_iter().rev() {
        let decoded = languages
            .read(language.code())
            .expect("a valid language frame");
        assert_firmware_text(language, &decoded);
    }
    assert!(matches!(languages.read("xx"), Err(Error::Language)));
    assert!(restore(packed, &mut data[1..], glyphs, count).is_err());
    assert!(restore(packed, &mut data, glyphs - 1, count).is_err());
    assert!(restore(packed, &mut data, glyphs, count + 1).is_err());
    let table = packed.len() - 17 - 8 * (count + 2);
    for cut in [0, 1, table, packed.len() - 1] {
        assert!(restore(&packed[..cut], &mut data, glyphs, count).is_err());
    }
    for at in [
        0,
        table,
        table + 8,
        table + 12,
        table + 16,
        table + 20,
        packed.len() - 1,
    ] {
        let mut bad = packed.to_vec();
        bad[at] ^= 0xff;
        assert!(restore(&bad, &mut data, glyphs, count).is_err());
    }
    let mut oversized = packed.to_vec();
    oversized[table + 12..table + 16].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(
        restore(&oversized, &mut data, glyphs, count),
        Err(Error::Size)
    ));
    let mut bad = packed.to_vec();
    let header = size(&packed[table + 8..]);
    bad[header - 1] ^= 1;
    assert!(matches!(
        restore(&bad, &mut data, glyphs, count),
        Err(Error::Checksum)
    ));
    // A bad language must not prevent independent reads in arbitrary order.
    let mut bad = packed.to_vec();
    bad[table - 1] ^= 1;
    let languages = restore(&bad, &mut data, glyphs, count).expect("the boot data are intact");
    assert!(matches!(languages.read("nl"), Err(Error::Checksum)));
    assert_firmware_text(Language::Fr, &languages.read("fr").expect("intact"));
}
