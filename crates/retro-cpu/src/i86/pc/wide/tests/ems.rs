use super::{Wide, files, mz};

fn launch(body: &[u8]) -> Wide {
    Wide::load_ems(files(mz(body))).expect("a real-mode expanded memory client")
}

#[test]
fn dos_reports_the_character_device_and_interrupt_vector() {
    let mut body = vec![
        0xba, 0x80, 1, 0xb8, 0, 0x3d, 0xcd, 0x21, // open the device
        0x93, 0xb8, 0, 0x44, 0xcd, 0x21, 0x89, 0x16, 0, 3, 0xb4, 0x3e, 0xcd, 0x21, // close
        0xb8, 0x67, 0x35, 0xcd, 0x21, 0x8c, 6, 2, 3, 0xb4, 0x46, 0xcd, 0x67, 0xa3, 4, 3, 0xb4,
        0x41, 0xcd, 0x67, 0x89, 0x1e, 6, 3, 0xeb, 0xfe,
    ];
    body.resize(128, 0);
    body.extend_from_slice(b"emmxxxx0\0");
    let mut pc = launch(&body);
    assert_eq!(pc.run(2000, None, &|| false), Ok(false));
    let out = &pc.ram()[0x10300..0x10308];
    assert_eq!(out[0] & 0x80, 0x80);
    let at = usize::from(u16::from_le_bytes([out[2], out[3]])) * 16 + 10;
    assert_eq!(&pc.ram()[at..at + 8], b"EMMXXXX0");
    assert_eq!(&out[4..], &[0x40, 0, 0, 0xe0]);
}

const TWO_WINDOWS: &[u8] = &[
    0xbb, 2, 0, 0xb4, 0x43, 0xcd, 0x67, // allocate two pages
    0x31, 0xdb, 0xb8, 0, 0x44, 0xcd, 0x67, // map page zero twice
    0xb8, 1, 0x44, 0xcd, 0x67, 0x68, 0, 0xe0, 0x07, // ES = frame
];

#[test]
fn overlapping_windows_survive_eviction_and_snapshot_restore() {
    let mut body = TWO_WINDOWS.to_vec();
    body.extend_from_slice(&[
        0x26, 0xc7, 6, 0xff, 0x3f, 0x55, 0xaa, // store across window boundary
        0x43, 0xb8, 0, 0x44, 0xcd, 0x67, 0xb8, 1, 0x44, 0xcd, 0x67, // evict both copies
    ]);
    let goal = body.len() as u32;
    body.extend_from_slice(&[
        0x4b, 0xb8, 2, 0x44, 0xcd, 0x67, // restore page zero in window 2
        0x26, 0xfe, 6, 0, 0x80, // increment first byte
        0x43, 0xb8, 2, 0x44, 0xcd, 0x67, // save again
        0x4b, 0xb8, 3, 0x44, 0xcd, 0x67, 0xeb, 0xfe,
    ]);
    let mut pc = launch(&body);
    assert_eq!(pc.run(2000, Some(goal), &|| false), Ok(true));
    pc.compact();
    let snapshot = pc.clone();
    for mut resumed in [pc, snapshot] {
        assert_eq!(resumed.run(2000, None, &|| false), Ok(false));
        assert_eq!(resumed.ram()[0xe0000], 0);
        assert_eq!(resumed.ram()[0xec000], 0xab);
        assert_eq!(resumed.ram()[0xeffff], 0x55);
    }
}

#[test]
fn dos_reads_into_an_expanded_buffer_update_both_windows() {
    let mut body = TWO_WINDOWS.to_vec();
    body.extend_from_slice(&[
        0xba, 0x80, 1, 0xb8, 0, 0x3d, 0xcd, 0x21, 0x93, // open our EXE in BX
        0x06, 0x1f, 0x31, 0xd2, 0xb9, 2, 0, 0xb4, 0x3f, 0xcd, 0x21, 0xeb, 0xfe,
    ]);
    body.resize(128, 0);
    body.extend_from_slice(b"TEST.EXE\0");
    let mut pc = launch(&body);
    assert_eq!(pc.run(2000, None, &|| false), Ok(false));
    assert_eq!(&pc.ram()[0xe4000..0xe4002], b"MZ");
}

#[test]
fn invalid_requests_preserve_the_mapping_and_free_count() {
    let mut body = TWO_WINDOWS.to_vec();
    for (i, (ax, bx)) in [
        (0x4300u16, 0u16),
        (0x4300, 0xffff),
        (0x4404, 0),
        (0x4400, 2),
        (0x4c00, 0),
        (0x4500, 0),
        (0x4500, 0),
        (0x4200, 0),
    ]
    .into_iter()
    .enumerate()
    {
        body.push(0xbb);
        body.extend_from_slice(&bx.to_le_bytes());
        body.push(0xb8);
        body.extend_from_slice(&ax.to_le_bytes());
        body.extend_from_slice(&[
            0xcd,
            0x67,
            0x88,
            0x26,
            i as u8,
            3,
            0x89,
            0x1e,
            16 + 2 * i as u8,
            3,
        ]);
    }
    body.extend_from_slice(&[0x89, 0x16, 32, 3, 0xeb, 0xfe]);
    let mut pc = launch(&body);
    assert_eq!(pc.run(2000, None, &|| false), Ok(false));
    let out = &pc.ram()[0x10300..0x10322];
    assert_eq!(&out[..8], &[0x89, 0x87, 0x8b, 0x8a, 0, 0, 0x83, 0]);
    assert_eq!(&out[24..26], &[2, 0]);
    assert_eq!(&out[30..32], &out[32..34]);
}

#[test]
fn banked_640_by_400_has_a_callable_window_function() {
    let mut pc = Wide::load(files(mz(&[
        0x1e, 0x07, 0xbf, 0, 3, 0xb9, 0, 1, 0xb8, 1, 0x4f, 0xcd, 0x10, 0x31, 0xdb, 0xba, 2, 0,
        0xff, 0x1e, 12, 3, // far call WinFuncPtr
        0xa3, 0, 4, 0xeb, 0xfe,
    ])))
    .expect("real-mode VBE client");
    pc.enable_vbe().expect("a banked display");
    assert_eq!(pc.run(2000, None, &|| false), Ok(false));
    assert_eq!(&pc.ram()[0x10312..0x10316], &[0x80, 2, 0x90, 1]);
    assert_eq!(&pc.ram()[0x10400..0x10402], &[0x4f, 0]);
}

#[cfg(feature = "jit-check")]
#[test]
fn translated_stores_do_not_bypass_the_second_window() {
    use crate::rv32::host;
    host::install();
    let mut body = TWO_WINDOWS.to_vec();
    body.extend_from_slice(&[
        0x31, 0xc0, 0xb9, 0x10, 0x27, // 10000 iterations
        0x40, 0x26, 0xa3, 0, 0, 0xe2, 0xf9, 0xeb, 0xfe,
    ]);
    let mut pc = launch(&body);
    let before = host::entries().first;
    assert_eq!(pc.run(300_000, None, &|| false), Ok(false));
    assert!(host::entries().first > before);
    assert_eq!(&pc.ram()[0xe4000..0xe4002], &10000u16.to_le_bytes());
}
