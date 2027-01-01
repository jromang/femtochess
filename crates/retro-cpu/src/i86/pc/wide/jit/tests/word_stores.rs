use super::{Wide, files, host, mz};

#[test]
fn word_carry_and_borrow_survive_zero_writeback() {
    host::install();
    let exe = mz(&[
        0xb8, 0xff, 0xff, 0xf9, // AX = FFFFh, STC
        0x15, 0, 0, 0xa3, 0, 5, // ADC AX,0 and save the wrapped sum
        0x1d, 0xff, 0xff, 0xa3, 2, 5, // SBB AX,FFFFh and save the difference
        0x9f, 0x88, 0x26, 4, 5, // save the borrow and zero flags from AH
        0x84, 0xe4, 0x9f, 0x88, 0x26, 5, 5, // TEST AH,AH and save flags
        0xeb, 0xe2,
    ]);
    let mut pc = Wide::load_word_registers(files(exe)).expect("a carry chain");
    let before = host::entries().first;
    for _ in 0..8 {
        assert_eq!(pc.run(8 * 1021, None, &|| false), Ok(false));
    }
    assert!(host::entries().first > before);
    assert_eq!(&pc.ram()[0x10500..0x10506], &[0, 0, 0, 0, 0x57, 2]);
}

#[test]
fn a_counter_beside_the_routine_stays_in_one_native_call() {
    host::install();
    let exe = mz(&[
        0x31, 0xc0, 0x40, // clear AX, then count from INC AX
        0x2e, 0xa3, 0xff, 0, // store across a physical bucket boundary in CS
        0xeb, 0xf9,
    ]);
    let mut pc = Wide::load_word_registers(files(exe)).expect("a counter in the code segment");
    assert_eq!(pc.run(8 * (1 + 3 * 2000), None, &|| false), Ok(false));
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 3 * 300, None, &|| false), Ok(false));
    assert_eq!(host::entries().first - before, 1);
    assert_eq!(&pc.ram()[0x101ff..0x10201], &2300u16.to_le_bytes());
}

#[test]
fn modifying_an_immediate_invalidates_the_surrounding_instruction() {
    host::install();
    let exe = mz(&[
        0x31, 0xdb, // clear BX
        0xb8, 1, 0, // MOV AX,1 or MOV AX,3
        0x2e, 0x80, 0x36, 3, 0, 2, // toggle the low byte of the immediate
        0x01, 0xc3, 0x89, 0x1e, 0, 5, // accumulate AX and store BX
        0xeb, 0xef,
    ]);
    let mut pc = Wide::load_word_registers(files(exe)).expect("a changing immediate");
    let before = host::entries().first;
    assert_eq!(pc.run(8 * (1 + 5 * 2000), None, &|| false), Ok(false));
    assert!(host::entries().first > before);
    assert_eq!(&pc.ram()[0x10500..0x10502], &4000u16.to_le_bytes());
}

#[test]
fn snapshots_keep_the_last_word_of_each_segment() {
    host::install();
    let exe = mz(&[
        0xb8, 0, 0x20, 0x8e, 0xd8, // DS = 2000h
        0xb8, 0, 0x70, 0x8e, 0xc0, // ES = 7000h
        0xb8, 0, 0x40, 0x8e, 0xd0, // SS = 4000h
        0xbc, 1, 0, 0x31, 0xc0, // SP = 1, AX = 0
        0x05, 1, 1, 0xa3, 0xff, 0xff, // ADD AX,0101h, store at DS:FFFFh
        0x50, 0x5a, // PUSH AX, POP DX at SS:FFFFh
        0x26, 0xa3, 0xff, 0xff, // store at ES:FFFFh
        0xbb, 0, 0x90, 0x8e, 0xdb, // visit another DS only inside the loop
        0xa3, 0, 1, 0xbb, 0, 0x20, 0x8e, 0xdb, // store and restore DS
        0xeb, 0xe5,
    ]);
    let mut pc = Wide::load_word_registers(files(exe)).expect("a counter in three segments");
    assert_eq!(pc.run(8 * (8 + 11 * 2000), None, &|| false), Ok(false));
    pc.compact();
    let mut earlier = pc.clone();
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 11, None, &|| false), Ok(false));
    assert_eq!(host::entries().first - before, 1);
    pc.compact();
    assert_eq!(earlier.run(0, None, &|| false), Ok(false));
    assert_eq!(pc.run(0, None, &|| false), Ok(false));
    for at in [0x2ffff, 0x4ffff, 0x7ffff, 0x90100] {
        assert_eq!(
            &earlier.ram()[at..at + 2],
            &2000u16.wrapping_mul(0x101).to_le_bytes()
        );
        assert_eq!(
            &pc.ram()[at..at + 2],
            &2001u16.wrapping_mul(0x101).to_le_bytes()
        );
    }
}

#[test]
fn a_short_final_segment_allows_only_complete_words() {
    host::install();
    let exe = mz(&[
        0xbb, 0, 0x20, 0xba, 0xff, 0xff, 0xb9, 0x88, 0x13, // BX, DX and loop count
        0x8e, 0xdb, 0x8e, 0xda, // alternate a full segment with FFFFh
        0xb8, 0xaa, 0x55, 0xa3, 14, 0, // last complete word
        0xe2, 0xf4, 0xa3, 15, 0, // only one byte in RAM
    ]);
    let mut pc = Wide::load_word_registers(files(exe)).expect("a short data segment");
    let before = host::entries().first;
    assert_eq!(
        pc.run(8 * 26000, None, &|| false),
        Err(crate::Halt::Crashed)
    );
    assert!(host::entries().first > before);
    assert_eq!(&pc.ram()[0xffffe..0x100000], &[0xaa, 0x55]);
}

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
