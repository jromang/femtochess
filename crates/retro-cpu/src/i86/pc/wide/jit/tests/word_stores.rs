use super::{Wide, files, host, mz};

#[test]
fn word_stores_follow_data_segment_changes_across_flag_updates() {
    host::install();
    let exe = mz(&[
        0xbb, 0, 3, // BX = 300h
        0xb8, 0, 0x20, 0x8e, 0xd8, // DS = 2000h
        0xb8, 0, 0x80, 0x85, 0xc0, 0x9f, // TEST 8000h, LAHF
        0x88, 0x27, // [BX] = AH
        0xb8, 0, 0x21, 0x8e, 0xd8, // DS = 2100h
        0xb8, 0, 1, 0x85, 0xc0, 0x9f, // TEST 100h, LAHF
        0x88, 0x26, 0, 3, // [300h] = AH
        0xeb, 0xe2, // repeat from the first DS change
    ]);
    let mut pc = Wide::load_word_registers(files(exe)).expect("a loop changing DS");
    let before = host::entries().first;
    for _ in 0..8 {
        assert_eq!(pc.run(8 * 1021, None, &|| false), Ok(false));
    }
    assert!(host::entries().first > before);
    assert_eq!(pc.ram()[0x20300], 0x86);
    assert_eq!(pc.ram()[0x21300], 0x06);
}

#[test]
fn restored_sign_and_zero_can_both_be_set_in_word_mode() {
    host::install();
    let exe = mz(&[
        0xb4, 0xc0, 0x9e, // SAHF with SF and ZF set and PF clear
        0x9f, 0x88, 0x26, 0, 5, // save the flags from LAHF
        0x31, 0xc0, 0xeb, 0xf4, // XOR AX,AX and repeat
    ]);
    let mut pc = Wide::load_word_registers(files(exe)).expect("a loop restoring flags");
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 12000, None, &|| false), Ok(false));
    assert!(host::entries().first > before);
    assert_eq!(pc.ram()[0x10500], 0xc2);
}

#[test]
fn a_word_written_above_the_code_survives_two_snapshot_restores() {
    host::install();
    let exe = mz(&[
        0x05, 1, 1, // ADD AX,0101h
        0xa3, 0xff, 0x7f, // write across a snapshot boundary
        0xeb, 0xf8,
    ]);
    let mut pc = Wide::load_word_registers(files(exe)).expect("a word counter");
    let count = |pc: &Wide| u16::from_le_bytes([pc.ram()[0x17fff], pc.ram()[0x18000]]);
    assert_eq!(pc.run(8 * 3 * 2000, None, &|| false), Ok(false));
    let initial = count(&pc);
    pc.compact();
    let mut earlier = pc.clone();
    for step in 1..=2 {
        let before = host::entries().first;
        assert_eq!(pc.run(8 * 3, None, &|| false), Ok(false));
        assert!(host::entries().first > before);
        pc.compact();
        assert_eq!(earlier.run(0, None, &|| false), Ok(false));
        assert_eq!(count(&earlier), initial);
        earlier.compact();
        assert_eq!(pc.run(0, None, &|| false), Ok(false));
        assert_eq!(count(&pc), initial.wrapping_add(step * 0x0101));
        pc.compact();
    }
}
