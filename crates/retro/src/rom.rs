//! ROMs from the user's files. FemtoChess knows each machine's program by its hashes
//! ([`KNOWN`], the same as `tools/installer/roms.json`), never the ROM itself: it looks for it in
//! whatever the user gives (a MAME set, a collection of sets, zips within zips) and installs it
//! as MAME's set on the card (`engines/retro/rebel5.zip`…), where the machines read it.

use std::io::Read;
use std::path::Path;

use sha2::{Digest, Sha256};

/// A ROM file FemtoChess knows: its MAME set, the file's name in it, and its hashes. A set may
/// have several files, listed in the order the machine reads them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KnownRom {
    pub set: &'static str,
    /// The machine, for the screens.
    pub name: &'static str,
    pub file: &'static str,
    pub size: usize,
    pub crc32: u32,
    pub sha256: [u8; 32],
}

const fn hex32(text: &str) -> [u8; 32] {
    let b = text.as_bytes();
    let mut out = [0u8; 32];
    let mut i = 0;
    while i < 32 {
        out[i] = (nibble(b[2 * i]) << 4) | nibble(b[2 * i + 1]);
        i += 1;
    }
    out
}

const fn nibble(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        _ => 0,
    }
}

/// The ROM files FemtoChess knows (`tools/installer/roms.json`).
pub const KNOWN: [KnownRom; 55] = [
    KnownRom {
        set: "rebel5",
        name: "Rebel 5.0 1986",
        file: "rebel5.bin",
        size: 32768,
        crc32: 0x1723_2752,
        sha256: hex32("89d1854f1b2a46a8e5cfc3d1c781dd17060cfb5a33e61d955ebaf889b75a002e"),
    },
    KnownRom {
        set: "mm4",
        name: "MM IV 1987",
        file: "710",
        size: 32768,
        crc32: 0xf68a_4124,
        sha256: hex32("5baa777949f1ab84865b50e88550db6d49e64b4b95f02ff4d2e489cc47aefd54"),
    },
    KnownRom {
        set: "mm5",
        name: "MM V 1990",
        file: "mm5.bin",
        size: 32768,
        crc32: 0x89c3_d9d2,
        sha256: hex32("0db6454d3ae2d7e8c6b43134ed3e63cb53cf05a76141544093d10539b040ad34"),
    },
    KnownRom {
        set: "supercon",
        name: "Super Constellation 1984",
        file: "novag_8443",
        size: 32768,
        crc32: 0xb853_cf6e,
        sha256: hex32("ca54965fa7d27f845338b3698ff1fab3e6f979c5fb9d166bc0f793f808cf082a"),
    },
    KnownRom {
        set: "supercon",
        name: "Super Constellation 1984",
        file: "novag_8442",
        size: 32768,
        crc32: 0xc8f8_2331,
        sha256: hex32("e46df430cd05ddafaed88d27ff4ea661c09c47fd7fe37a9975aedb60bb7413fd"),
    },
    KnownRom {
        set: "fexcelp",
        name: "Par Excellence 1986",
        file: "101-1077a01.ic5",
        size: 32768,
        crc32: 0x6200_6320,
        sha256: hex32("a3ae8d0577e7650ac79b0cdabc17242dac7bd8ea0adea209c38c134fcf790005"),
    },
    // Richard Lang's 68000 programs: the even bytes' ROM, then the odd bytes'.
    KnownRom {
        set: "amsterd",
        name: "Amsterdam 1985",
        file: "amsterda-u.bin",
        size: 32768,
        crc32: 0x0a75_514e,
        sha256: hex32("1a87327acaee900f331bf566f90cc384fd7834137c108a3981b7b94c17f394f0"),
    },
    KnownRom {
        set: "amsterd",
        name: "Amsterdam 1985",
        file: "amsterda-l.bin",
        size: 32768,
        crc32: 0x6e17_d8fa,
        sha256: hex32("6213cccaab1965e7a97a0cbe978adbb95ae086d132692c2483db312bad9d8e89"),
    },
    KnownRom {
        set: "dallas16",
        name: "Dallas 1986",
        file: "dallas-u.bin",
        size: 32768,
        crc32: 0x70b7_41f7,
        sha256: hex32("02e764eff68ae90b4f727e02161ff3f2b3dd01f4575095056794fe0792bc13a4"),
    },
    KnownRom {
        set: "dallas16",
        name: "Dallas 1986",
        file: "dallas-l.bin",
        size: 32768,
        crc32: 0x6930_0ad3,
        sha256: hex32("47beff3d0186900bdb32196b3dccab497212a1759a371b78f15f72e26e727b35"),
    },
    KnownRom {
        set: "roma16",
        name: "Roma 1987",
        file: "roma16-u.bin",
        size: 32768,
        crc32: 0x111d_030f,
        sha256: hex32("f00c2472c962999bda4a0da8a2a1a5d76809d2a5d95698d651acf1b0dce71e71"),
    },
    KnownRom {
        set: "roma16",
        name: "Roma 1987",
        file: "roma16-l.bin",
        size: 32768,
        crc32: 0x736e_1c8d,
        sha256: hex32("7c7f757dc0bc7e06e254713648416f6e662b80ac5210495698506489f99cc6fa"),
    },
    // Not a program: MM V's opening library module (MAME's software list `mephisto_mm5`).
    KnownRom {
        set: "hg550",
        name: "HG 550 opening library 1990",
        file: "hg_550",
        size: 16384,
        crc32: 0x0359_f13d,
        sha256: hex32("b29979058d09dc765563292bb7eed5507438791707a9568e2764dbc17810f0d7"),
    },
    KnownRom {
        set: "ssensor4",
        name: "Super Sensor IV 1981",
        file: "5611_1i_orange.u4",
        size: 8192,
        crc32: 0xf4ee_99d1,
        sha256: hex32("8c4fe99ddf13af30cc2627bba0c360f22c46735610a82ebda7b401e212298534"),
    },
    KnownRom {
        set: "const",
        name: "Constellation 1983",
        file: "8315_white",
        size: 8192,
        crc32: 0x76e6_c97b,
        sha256: hex32("197b95f7cd3365eec09d6db9bbbc32d42b061c3296a084865c436bd252c5ae9f"),
    },
    KnownRom {
        set: "const",
        name: "Constellation 1983",
        file: "8314_orange",
        size: 8192,
        crc32: 0x8939_5a86,
        sha256: hex32("c8c50bb5ae0db092f26cd7196f594f1e89d11cf934dd2fef8993bfc231762af0"),
    },
    KnownRom {
        set: "const36",
        name: "Constellation 3.6 1984",
        file: "novag-831a_6133-8316.u2",
        size: 16384,
        crc32: 0x7da7_60f3,
        sha256: hex32("f4ebb4af7d8f21cedf47b80bb757b08b48378cb2543b4b294a226173d4b57758"),
    },
    KnownRom {
        set: "constq",
        name: "Constellation Quattro 1986",
        file: "novag_854-501.u2",
        size: 16384,
        crc32: 0xb083_d5c4,
        sha256: hex32("fb8ab4e21c1aa66ba73fee2a04ba0aaf6cd0258b849dbcfa9d4ff415b69938cd"),
    },
    KnownRom {
        set: "hg440",
        name: "HG 440 opening library 1987",
        file: "hg440.rom",
        size: 16384,
        crc32: 0x81ff_cdfd,
        sha256: hex32("457e54af77f73c718f1ed973add300828745cdc0d4e1c86a0be728020931f9d3"),
    },
    KnownRom {
        set: "fexcela",
        name: "Excellence 1985",
        file: "101-1072b01.ic5",
        size: 16384,
        crc32: 0xfd2f_6064,
        sha256: hex32("06c643befa7ed652e75a99b29f2cbf493c3ecd3d61c7a98038e10fd75d250425"),
    },
    KnownRom {
        set: "fexcel",
        name: "Excellence 1987",
        file: "101-1080a01.ic5",
        size: 32768,
        crc32: 0x846f_8e40,
        sha256: hex32("040ac73b23991777094372f7cd328884ae801fd3e4a5ffdfcf3bdb59fcdc335b"),
    },
    KnownRom {
        set: "glasgow",
        name: "Glasgow 1984",
        file: "me3_3_1u.410",
        size: 16384,
        crc32: 0xbc80_53ba,
        sha256: hex32("f9522b7fa2f57485606aa76ae2e82026ed86ae26c325f05b4529f42157e021f3"),
    },
    KnownRom {
        set: "glasgow",
        name: "Glasgow 1984",
        file: "me3_1_1l.410",
        size: 16384,
        crc32: 0xd526_3c39,
        sha256: hex32("e21f55d0879d031c44e8f141806bcf3ba80b2c8073d15091763a9195e95b82de"),
    },
    KnownRom {
        set: "glasgow",
        name: "Glasgow 1984",
        file: "me3_4_2u.410",
        size: 16384,
        crc32: 0x8dba_504a,
        sha256: hex32("f1ea9d8ee23b5cc1963b97eb71635ca1aa44b206863bb195b12360b221564f79"),
    },
    KnownRom {
        set: "glasgow",
        name: "Glasgow 1984",
        file: "me3_2_2l.410",
        size: 16384,
        crc32: 0xb3f2_7827,
        sha256: hex32("3de7efcefb80e0b43f6ed6e7baa060ecf8b2eb7751a7c321f8a721a9a289bf06"),
    },
    KnownRom {
        set: "dallas32",
        name: "Dallas 68020 1986",
        file: "dallas_68020",
        size: 65536,
        crc32: 0x00ab_8e11,
        sha256: hex32("71c2a9a628ae718420ce88118204bf3e2ee3f308b67cfcf185807507927a8dc6"),
    },
    KnownRom {
        set: "roma32",
        name: "Roma 68020 1987",
        file: "roma32.bin",
        size: 65536,
        crc32: 0x587d_03bf,
        sha256: hex32("fa76d270424479ba3d6f3797c1e77142e806497557d411b94bee323c9d004079"),
    },
    KnownRom {
        set: "sargon25",
        name: "Sargon 2.5 1980",
        file: "4000-4800_ea_8332a161-1",
        size: 4096,
        crc32: 0x0046_0848,
        sha256: hex32("a8cdca9a948f626e39a214a67bd6c34fe14ef037fc342937442e60de04ed1872"),
    },
    KnownRom {
        set: "sargon25",
        name: "Sargon 2.5 1980",
        file: "5000-5800_ea_8332a160-1",
        size: 4096,
        crc32: 0xaac1_dff2,
        sha256: hex32("b997a0c559d8d7d06dab1d0f859561ae6edfcc8e3f0006b56a98eda2d6dacfe1"),
    },
    KnownRom {
        set: "sargon35",
        name: "Sargon 3.5 1983",
        file: "1.bin",
        size: 4096,
        crc32: 0x4501_3729,
        sha256: hex32("e54a21caa5fd3e241e2da2271e9239065c075a9a92a4fdb3c55131aa317716a4"),
    },
    KnownRom {
        set: "sargon35",
        name: "Sargon 3.5 1983",
        file: "2.bin",
        size: 4096,
        crc32: 0x7cbe_3f6f,
        sha256: hex32("d3d360985f5b306e858f0ce63295ccbe34f221269fde6f4580a2289be691b137"),
    },
    KnownRom {
        set: "sargon35",
        name: "Sargon 3.5 1983",
        file: "3.bin",
        size: 4096,
        crc32: 0x7e5b_01eb,
        sha256: hex32("19f7b9eff09e109f6e0bd0c02190422e330d34239cc2efc9bae41c97726fe10e"),
    },
    KnownRom {
        set: "arbv2",
        name: "Sargon 4.0",
        file: "sargon_4.0",
        size: 65536,
        crc32: 0xc519_c9e8,
        sha256: hex32("23eb78060c4a18ed617dbc10ddc7aec57dc2e07b39edcbabb99f9ca126191d42"),
    },
    KnownRom {
        set: "amsterdg",
        name: "Amsterdam (Glasgow)",
        file: "vr_1_1",
        size: 16384,
        crc32: 0xa186_cc81,
        sha256: hex32("703b8b25e75ac315643f782b1bb88a12ee53c6243c9f7e54306cdfb46e8073c3"),
    },
    KnownRom {
        set: "amsterdg",
        name: "Amsterdam (Glasgow)",
        file: "vl_2_1",
        size: 16384,
        crc32: 0x9b32_6226,
        sha256: hex32("f2b1016e5804bbf0c9c37f05ebbd8332d4f297d0c37b30762c996ed0193af752"),
    },
    KnownRom {
        set: "amsterdg",
        name: "Amsterdam (Glasgow)",
        file: "br_3_1",
        size: 16384,
        crc32: 0x372f_d7fe,
        sha256: hex32("c3b3f22185120fd28b0c60509714c61ec23e8b2a52b4c2a216b2c72deb0f34ed"),
    },
    KnownRom {
        set: "amsterdg",
        name: "Amsterdam (Glasgow)",
        file: "bl_4_1",
        size: 16384,
        crc32: 0x533e_584a,
        sha256: hex32("9696ae7aaf139a47d02d62566ccfb5967108b55911af9580ca147b5a4a2394f8"),
    },
    KnownRom {
        set: "dallas16g",
        name: "Dallas (Glasgow)",
        file: "dal_g_pr",
        size: 16384,
        crc32: 0x66de_ade9,
        sha256: hex32("28f6c1d53cb2a339a90e70c2b85b61f5798d7a3b1e3690e72a621afe28cd43cf"),
    },
    KnownRom {
        set: "dallas16g",
        name: "Dallas (Glasgow)",
        file: "dal_g_pl",
        size: 16384,
        crc32: 0xc5b6_171c,
        sha256: hex32("de4492b7e99d17b7dc3d58fb7e0059179bfde8ad05e46b9e4ba96f4b76e2c1a0"),
    },
    KnownRom {
        set: "dallas16g",
        name: "Dallas (Glasgow)",
        file: "dal_g_br",
        size: 16384,
        crc32: 0xe24d_7ec7,
        sha256: hex32("7b8a5811e7856cc1d177ab5dab68e5761ac13cf3bcde5a225e53f82f9832b5fc"),
    },
    KnownRom {
        set: "dallas16g",
        name: "Dallas (Glasgow)",
        file: "dal_g_bl",
        size: 16384,
        crc32: 0x144a_15e2,
        sha256: hex32("691a69a8c6494c472754c336fb9f8e877a07c549dd92d44b186752e2d7340357"),
    },
    KnownRom {
        set: "roma16g",
        name: "Roma (Glasgow)",
        file: "roma_r_low",
        size: 16384,
        crc32: 0xf231_2170,
        sha256: hex32("d11207d59cbf6f74958a62f3b0abdd2440a960a8dde35ad1011adc3e8179ae27"),
    },
    KnownRom {
        set: "roma16g",
        name: "Roma (Glasgow)",
        file: "roma_l_low",
        size: 16384,
        crc32: 0x5fbb_72cc,
        sha256: hex32("6cab190c0f342f8d98f061474091c99b25aade331689729283808caa29490836"),
    },
    KnownRom {
        set: "roma16g",
        name: "Roma (Glasgow)",
        file: "roma_r_high",
        size: 16384,
        crc32: 0xa559_17db,
        sha256: hex32("ddee07d397727d34f747428c9d497a5b508089d1ab17dbfe2a0136cbf71dcc37"),
    },
    KnownRom {
        set: "roma16g",
        name: "Roma (Glasgow)",
        file: "roma_l_high",
        size: 16384,
        crc32: 0x0b20_617b,
        sha256: hex32("9473e3cd7b118f8e653ce0fef97ea65d3ad0e7554e4fb3708a4d555720d3dd52"),
    },
    KnownRom {
        set: "dallas32a",
        name: "Dallas 68020 (2)",
        file: "dallas32a.bin",
        size: 65536,
        crc32: 0x83b9_ff3f,
        sha256: hex32("42e0a2ab5eff54898764f3ba5bfb9b45ff90e0ea6bb8b1f3a45c8840ba675902"),
    },
    KnownRom {
        set: "fexcel12a",
        name: "Excellence EP12a",
        file: "101-1072a01.ic5",
        size: 16384,
        crc32: 0x212b_006d,
        sha256: hex32("76b52845558425f24c03e6f3a92fabb9f7e22cbc7caa07b13746c9db9873a625"),
    },
    KnownRom {
        set: "fexcel12",
        name: "Excellence EP12",
        file: "101-1073a01.ic5",
        size: 16384,
        crc32: 0x3e22_1534,
        sha256: hex32("76a55fde5bde2d6d64f32aed1a0cce2c281b2d1ad371a551f3d45a04d38b367a"),
    },
    KnownRom {
        set: "granits",
        name: "Granit S",
        file: "granit_s-4",
        size: 32768,
        crc32: 0x274d_6aff,
        sha256: hex32("68e87316d447250d210dd8d31902f6ab5b314d1dc8dde86f0525f6827b596f54"),
    },
    KnownRom {
        set: "gms30",
        name: "GMS 3",
        file: "1.bin",
        size: 4096,
        crc32: 0x23a6_87db,
        sha256: hex32("52c1f97d9789c62c70bdedf197388a7967bb3773371778f5f6d843f3a0897e42"),
    },
    KnownRom {
        set: "gms30",
        name: "GMS 3",
        file: "2.bin",
        size: 4096,
        crc32: 0x15a5_8f73,
        sha256: hex32("7ca9093488b2cf536d808ec64bc8893a8a303a1a3d1d1abb22c3ebbcc1e3a6a3"),
    },
    KnownRom {
        set: "gms30",
        name: "GMS 3",
        file: "3.bin",
        size: 4096,
        crc32: 0xbde1_2004,
        sha256: hex32("a1885f19a2979a46bc8fd804eaacbc2b72841aef46e91fbdb35d7c12dceb1cd1"),
    },
    KnownRom {
        set: "gms40",
        name: "GMS 4.0",
        file: "1.bin",
        size: 4096,
        crc32: 0x26e5_7f38,
        sha256: hex32("5bc0ee5fe2572b2faa64ce6229cda387f3671d05d5c4098a2af95001a8b7bb51"),
    },
    KnownRom {
        set: "gms40",
        name: "GMS 4.0",
        file: "2.bin",
        size: 8192,
        crc32: 0x3b1b_26a2,
        sha256: hex32("e939d0a5ca617cff29c7bfa9bdcd74aa7a53be21451c4e3808006fe87c344d7e"),
    },
    KnownRom {
        set: "gms40",
        name: "GMS 4.0",
        file: "3.bin",
        size: 8192,
        crc32: 0xb90f_7f80,
        sha256: hex32("22fb4a9a5c59bd041214abaaea78d70c166c355f2a1995267be3d6a659da50ad"),
    },
];

/// The files of a set, in the order the machine reads them.
pub fn set_files(set: &str) -> impl Iterator<Item = &'static KnownRom> + '_ {
    KNOWN.iter().filter(move |k| k.set == set)
}

/// A machine's ROM from its MAME set (a zip): its files found by their CRC-32, one after the
/// other; `None` if one is missing.
pub fn load_set(zip: &[u8], set: &str) -> Option<Vec<u8>> {
    let mut rom = Vec::new();
    for file in set_files(set) {
        rom.extend(from_zip(zip, file.crc32)?);
    }
    (!rom.is_empty()).then_some(rom)
}

/// A file in a zip archive, from its central directory.
struct Entry<'a> {
    name: &'a [u8],
    method: u16,
    crc: u32,
    packed: usize,
    size: usize,
    local: usize,
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    bytes
        .get(at..at + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    bytes
        .get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// The entries of a zip archive; none if it is not one.
fn entries(zip: &[u8]) -> Vec<Entry<'_>> {
    // The end of the central directory: its signature, searched from the end (past a comment).
    let Some(end) = (0..zip.len().saturating_sub(21))
        .rev()
        .take(0x1_0000 + 22)
        .find(|&at| u32_at(zip, at) == Some(0x0605_4b50))
    else {
        return Vec::new();
    };
    let (Some(count), Some(start)) = (u16_at(zip, end + 10), u32_at(zip, end + 16)) else {
        return Vec::new();
    };
    let mut at = start as usize;
    let mut out = Vec::new();
    for _ in 0..count {
        let Some((entry, next)) = entry_at(zip, at) else {
            break;
        };
        out.push(entry);
        at = next;
    }
    out
}

/// The central directory's entry at `at`, and where the next one starts.
fn entry_at(zip: &[u8], at: usize) -> Option<(Entry<'_>, usize)> {
    if u32_at(zip, at)? != 0x0201_4b50 {
        return None;
    }
    let name_len = usize::from(u16_at(zip, at + 28)?);
    let next = at
        + 46
        + name_len
        + usize::from(u16_at(zip, at + 30)?)
        + usize::from(u16_at(zip, at + 32)?);
    Some((
        Entry {
            name: zip.get(at + 46..at + 46 + name_len)?,
            method: u16_at(zip, at + 10)?,
            crc: u32_at(zip, at + 16)?,
            packed: u32_at(zip, at + 20)? as usize,
            size: u32_at(zip, at + 24)? as usize,
            local: u32_at(zip, at + 42)? as usize,
        },
        next,
    ))
}

/// An entry's bytes, unpacked (stored or deflated) and checked against its CRC-32.
fn unpack(zip: &[u8], entry: &Entry<'_>) -> Option<Vec<u8>> {
    if u32_at(zip, entry.local)? != 0x0403_4b50 {
        return None;
    }
    let data = entry.local
        + 30
        + usize::from(u16_at(zip, entry.local + 26)?)
        + usize::from(u16_at(zip, entry.local + 28)?);
    let bytes = zip.get(data..data.checked_add(entry.packed)?)?;
    let unpacked = match entry.method {
        0 => bytes.to_vec(),
        8 => {
            let mut out = Vec::with_capacity(entry.size);
            flate2::read::DeflateDecoder::new(bytes)
                .take(entry.size as u64 + 1)
                .read_to_end(&mut out)
                .ok()?;
            out
        }
        _ => return None,
    };
    (unpacked.len() == entry.size && crc32(&unpacked) == entry.crc).then_some(unpacked)
}

/// The file in a zip archive whose CRC-32 is `crc`, unpacked and checked.
pub fn from_zip(zip: &[u8], crc: u32) -> Option<Vec<u8>> {
    entries(zip)
        .iter()
        .find(|e| e.crc == crc)
        .and_then(|e| unpack(zip, e))
}

/// The CRC-32 of zip files.
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = flate2::Crc::new();
    crc.update(bytes);
    crc.sum()
}

/// How deep zips may nest (a collection of MAME sets is a zip of zips).
const DEPTH: usize = 4;
/// The largest zip unpacked from another to be searched.
const LARGEST_INNER: usize = 64 << 20;

/// The files of `known` found in `file`: the file itself, or a file of a zip, of a zip in a
/// zip…, each checked by its SHA-256; one copy each.
pub fn scan<'k>(file: &[u8], known: &'k [KnownRom]) -> Vec<(&'k KnownRom, Vec<u8>)> {
    let mut found = Vec::new();
    look(file, known, DEPTH, &mut found);
    found
}

/// The program of `known` these bytes are, by their SHA-256.
fn matches<'k>(bytes: &[u8], known: &'k [KnownRom]) -> Option<&'k KnownRom> {
    let candidates: Vec<&KnownRom> = known.iter().filter(|k| k.size == bytes.len()).collect();
    if candidates.is_empty() {
        return None;
    }
    let sum: [u8; 32] = Sha256::digest(bytes).into();
    candidates.into_iter().find(|k| k.sha256 == sum)
}

/// How deep a folder's folders are searched.
const FOLDERS: usize = 16;

/// The files of `known` found in the files of `dir` and its folders (a download, an
/// emulator's ROMs): ROM-sized files and zips, each searched as [`scan`] does; one copy each.
/// Files that cannot be read are passed over.
pub fn scan_dir<'k>(
    dir: &Path,
    known: &'k [KnownRom],
) -> std::io::Result<Vec<(&'k KnownRom, Vec<u8>)>> {
    let mut found = Vec::new();
    let mut folders = vec![(std::fs::read_dir(dir)?, 0)];
    while let Some((folder, depth)) = folders.pop() {
        for entry in folder.flatten() {
            // Symbolic links are not followed: they may loop.
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() && depth < FOLDERS {
                if let Ok(inner) = std::fs::read_dir(&path) {
                    folders.push((inner, depth + 1));
                }
                continue;
            }
            let size = entry.metadata().map_or(0, |m| m.len());
            let is_zip = path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
            let rom_sized = known.iter().any(|k| k.size as u64 == size);
            if !kind.is_file() || !(rom_sized || is_zip && size <= u64::from(u32::MAX)) {
                continue;
            }
            if let Ok(bytes) = std::fs::read(&path) {
                for (rom, rom_bytes) in scan(&bytes, known) {
                    keep(&mut found, rom, rom_bytes);
                }
            }
            if found.len() == known.len() {
                return Ok(found);
            }
        }
    }
    Ok(found)
}

/// Keeps the first copy of each file.
fn keep<'k>(found: &mut Vec<(&'k KnownRom, Vec<u8>)>, rom: &'k KnownRom, bytes: Vec<u8>) {
    if !found.iter().any(|(k, _)| k == &rom) {
        found.push((rom, bytes));
    }
}

fn look<'k>(
    file: &[u8],
    known: &'k [KnownRom],
    depth: usize,
    found: &mut Vec<(&'k KnownRom, Vec<u8>)>,
) {
    if let Some(rom) = matches(file, known) {
        keep(found, rom, file.to_vec());
        return;
    }
    if depth == 0 {
        return;
    }
    for entry in entries(file) {
        let is_zip = entry.name.len() > 4
            && entry.name[entry.name.len() - 4..].eq_ignore_ascii_case(b".zip");
        if is_zip && entry.size <= LARGEST_INNER {
            if let Some(inner) = unpack(file, &entry) {
                look(&inner, known, depth - 1, found);
            }
        } else if known
            .iter()
            .any(|k| k.size == entry.size && k.crc32 == entry.crc)
            && let Some(bytes) = unpack(file, &entry)
            && let Some(rom) = matches(&bytes, known)
        {
            keep(found, rom, bytes);
        }
    }
}

/// The sets whose files were all found, each as MAME's set to put on the card as
/// `engines/retro/<set>.zip`: (set, zip).
pub fn complete_sets(found: &[(&KnownRom, Vec<u8>)]) -> Vec<(&'static str, Vec<u8>)> {
    let mut sets: Vec<&'static str> = KNOWN.iter().map(|k| k.set).collect();
    sets.dedup();
    sets.into_iter()
        .filter_map(|set| {
            let files: Option<Vec<(&KnownRom, &[u8])>> = set_files(set)
                .map(|k| {
                    found
                        .iter()
                        .find(|(f, _)| *f == k)
                        .map(|(_, bytes)| (k, bytes.as_slice()))
                })
                .collect();
            Some((set, set_zip(&files?)))
        })
        .collect()
}

/// A MAME set: its files, stored.
pub fn set_zip(files: &[(&KnownRom, &[u8])]) -> Vec<u8> {
    let mut zip = Vec::new();
    let mut central = Vec::new();
    for &(rom, bytes) in files {
        let name = rom.file.as_bytes();
        let size = bytes.len() as u32;
        // The fields shared by the local header and the directory's entry.
        let mut shared = Vec::new();
        shared.extend(20u16.to_le_bytes()); // version needed
        shared.extend(0u16.to_le_bytes()); // flags
        shared.extend(0u16.to_le_bytes()); // stored
        shared.extend([0; 4]); // time and date
        shared.extend(crc32(bytes).to_le_bytes());
        shared.extend(size.to_le_bytes());
        shared.extend(size.to_le_bytes());
        shared.extend((name.len() as u16).to_le_bytes());
        shared.extend(0u16.to_le_bytes()); // extra
        central.extend(0x0201_4b50u32.to_le_bytes());
        central.extend(20u16.to_le_bytes()); // made by
        central.extend(&shared);
        central.extend([0; 10]); // comment, disk, attributes
        central.extend((zip.len() as u32).to_le_bytes()); // the local header's offset
        central.extend(name);
        zip.extend(0x0403_4b50u32.to_le_bytes());
        zip.extend(&shared);
        zip.extend(name);
        zip.extend(bytes);
    }
    let directory = zip.len() as u32;
    zip.extend(&central);
    zip.extend(0x0605_4b50u32.to_le_bytes());
    zip.extend([0; 4]);
    zip.extend((files.len() as u16).to_le_bytes());
    zip.extend((files.len() as u16).to_le_bytes());
    zip.extend((central.len() as u32).to_le_bytes());
    zip.extend(directory.to_le_bytes());
    zip.extend(0u16.to_le_bytes());
    zip
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A zip of files, deflated or stored, as archives come.
    fn zip_of(files: &[(&str, &[u8])], deflate: bool) -> Vec<u8> {
        let mut zip = Vec::new();
        let mut central = Vec::new();
        for &(name, data) in files {
            let packed = if deflate {
                let mut out = Vec::new();
                let mut encoder =
                    flate2::write::DeflateEncoder::new(&mut out, flate2::Compression::default());
                encoder.write_all(data).expect("deflate");
                encoder.finish().expect("deflate");
                out
            } else {
                data.to_vec()
            };
            let offset = zip.len() as u32;
            let mut header = Vec::new();
            header.extend(20u16.to_le_bytes());
            header.extend(0u16.to_le_bytes());
            header.extend((if deflate { 8u16 } else { 0 }).to_le_bytes());
            header.extend([0; 4]);
            header.extend(crc32(data).to_le_bytes());
            header.extend((packed.len() as u32).to_le_bytes());
            header.extend((data.len() as u32).to_le_bytes());
            header.extend((name.len() as u16).to_le_bytes());
            header.extend(0u16.to_le_bytes());
            zip.extend(0x0403_4b50u32.to_le_bytes());
            zip.extend(&header);
            zip.extend(name.as_bytes());
            zip.extend(&packed);
            central.extend(0x0201_4b50u32.to_le_bytes());
            central.extend(20u16.to_le_bytes());
            central.extend(&header);
            central.extend([0; 10]);
            central.extend(offset.to_le_bytes());
            central.extend(name.as_bytes());
        }
        let directory = zip.len() as u32;
        zip.extend(&central);
        zip.extend(0x0605_4b50u32.to_le_bytes());
        zip.extend([0; 4]);
        zip.extend((files.len() as u16).to_le_bytes());
        zip.extend((files.len() as u16).to_le_bytes());
        zip.extend((central.len() as u32).to_le_bytes());
        zip.extend(directory.to_le_bytes());
        zip.extend(0u16.to_le_bytes());
        zip
    }

    /// A made-up program and the table row that knows it.
    fn fake() -> (Vec<u8>, KnownRom) {
        let rom: Vec<u8> = (0..32768u32).map(|i| (i * 13 % 251) as u8).collect();
        let known = KnownRom {
            set: "fake",
            name: "Fake 1999",
            file: "fake.bin",
            size: rom.len(),
            crc32: crc32(&rom),
            sha256: Sha256::digest(&rom).into(),
        };
        (rom, known)
    }

    #[test]
    fn finds_the_file_by_its_crc() {
        let (rom, known) = fake();
        let zip = zip_of(&[("readme.txt", b"hello"), ("fake.bin", &rom)], true);
        assert_eq!(from_zip(&zip, known.crc32), Some(rom));
        assert_eq!(from_zip(&zip, 0x1234_5678), None);
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    }

    #[test]
    fn finds_known_programs_in_zips_within_zips() {
        let (rom, known) = fake();
        let set = zip_of(&[("renamed.rom", &rom), ("other.bin", &[7; 32768])], true);
        let collection = zip_of(
            &[("emu/roms/fake.zip", &set), ("emu/readme.txt", b"x")],
            false,
        );
        let outer = zip_of(&[("pack/collection.zip", &collection)], true);
        let found = scan(&outer, std::slice::from_ref(&known));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1, rom);
        // The file alone; and a file that only looks like it (same size and CRC, another
        // SHA-256 in the table) is refused.
        assert_eq!(scan(&rom, std::slice::from_ref(&known)).len(), 1);
        let mut liar = known;
        liar.sha256[0] ^= 1;
        assert!(scan(&outer, &[liar]).is_empty());
    }

    #[test]
    fn finds_known_programs_in_a_folder() {
        let (rom, known) = fake();
        let dir = std::env::temp_dir().join(format!("femtochess-rom-{}", std::process::id()));
        let deep = dir.join("download/roms");
        std::fs::create_dir_all(&deep).expect("folders");
        std::fs::write(dir.join("readme.txt"), b"hello").expect("write");
        std::fs::write(dir.join("damaged.zip"), [1, 2, 3]).expect("write");
        std::fs::write(deep.join("fake.zip"), zip_of(&[("a.bin", &rom)], true)).expect("write");
        let found = scan_dir(&dir, std::slice::from_ref(&known)).expect("a folder");
        std::fs::remove_dir_all(&dir).expect("clean");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1, rom);
        assert!(scan_dir(&dir, &[known]).is_err(), "no such folder");
    }

    #[test]
    fn writes_a_set_the_machines_read() {
        let (rom, known) = fake();
        let other: Vec<u8> = rom.iter().map(|b| b ^ 0x55).collect();
        let second = KnownRom {
            file: "fake2.bin",
            crc32: crc32(&other),
            sha256: Sha256::digest(&other).into(),
            ..known
        };
        let zip = set_zip(&[(&known, &rom), (&second, &other)]);
        assert_eq!(from_zip(&zip, known.crc32), Some(rom.clone()));
        assert_eq!(from_zip(&zip, second.crc32), Some(other.clone()));
        assert_eq!(scan(&zip, &[known, second]).len(), 2);
    }

    #[test]
    fn a_set_goes_on_the_card_only_whole() {
        let low = vec![0x11; 32768];
        let rows: Vec<&KnownRom> = set_files("supercon").collect();
        assert_eq!(rows.len(), 2);
        let found = vec![(rows[0], low.clone())];
        assert!(complete_sets(&found).is_empty(), "half a set");
        let high = vec![0x22; 32768];
        let found = vec![(rows[1], high.clone()), (rows[0], low.clone())];
        let sets = complete_sets(&found);
        assert_eq!(sets.len(), 1);
        assert_eq!(sets[0].0, "supercon");
        // Both files, in the machine's order whatever the order found.
        let zip = &sets[0].1;
        assert_eq!(from_zip(zip, crc32(&low)), Some(low));
        assert_eq!(from_zip(zip, crc32(&high)), Some(high));
        let names: Vec<&[u8]> = entries(zip).iter().map(|e| e.name).collect();
        assert_eq!(names, [&b"novag_8443"[..], b"novag_8442"]);
    }

    #[test]
    fn the_table_is_the_installers() {
        let json: serde_json::Value =
            serde_json::from_str(include_str!("../../../tools/installer/roms.json")).expect("json");
        let roms = json["roms"].as_array().expect("roms");
        assert_eq!(roms.len(), KNOWN.len());
        for (row, known) in roms.iter().zip(KNOWN) {
            assert_eq!(row["set"], known.set);
            assert_eq!(row["name"], known.name);
            assert_eq!(row["file"], known.file);
            assert_eq!(row["size"], known.size);
            assert_eq!(row["crc32"], format!("{:08x}", known.crc32));
            let sha: String = known.sha256.iter().map(|b| format!("{b:02x}")).collect();
            assert_eq!(row["sha256"], sha);
        }
    }
}
