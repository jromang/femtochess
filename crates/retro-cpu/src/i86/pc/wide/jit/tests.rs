use super::super::{
    File, Wide,
    tests::{files, linear_image, mz, x32_image},
};
use crate::rv32::host;

mod word_stores;

fn compare(body: &[u8], rounds: usize) {
    host::install();
    let mut native = Wide::load(files(mz(body))).expect("a valid test executable");
    let mut reference = native.clone();
    reference.interpret_only();
    let before = host::entries().first;
    for n in 0..rounds {
        let cycles = 8 * 1107 + n as u64 * 3;
        let result = reference.run(cycles, None, &|| false);
        assert!(result.is_ok());
        assert_eq!(native.run(cycles, None, &|| false), result);
        assert_eq!(native.cycles(), reference.cycles());
        assert_eq!(native.stack_pointer(), reference.stack_pointer());
        assert!(native.ram() == reference.ram());
        if n == 6 {
            native.compact();
            native = native.clone();
        }
    }
    assert!(host::entries().first > before);
}

const COUNT_AND_STORE: &[u8] = &[0x40, 0xa3, 0, 3, 0xeb, 0xfa]; // INC AX, store, repeat

#[test]
fn single_step_interrupts_a_warming_page() {
    compare(super::super::tests::SINGLE_STEP, 12);
}

#[test]
fn cold_steps_stop_on_the_requested_instruction_or_clock_boundary() {
    host::install();
    let exe = mz(COUNT_AND_STORE);
    let mut pc = Wide::load(files(exe)).expect("a short loop");
    assert_eq!(pc.run(100, Some(4), &|| false), Ok(true));
    assert_eq!(pc.cycles(), 16);
    assert_eq!(pc.run(9, Some(4), &|| false), Ok(false));
    assert_eq!(pc.cycles(), 32);
    assert_eq!(&pc.ram()[0x10300..0x10302], &1u16.to_le_bytes());
    assert_eq!(pc.run(100, Some(4), &|| false), Ok(true));
    assert_eq!(pc.cycles(), 40);
    assert_eq!(&pc.ram()[0x10300..0x10302], &2u16.to_le_bytes());
}

#[test]
fn a_tight_loop_enters_native_code_during_its_first_time_slice() {
    host::install();
    let exe = mz(COUNT_AND_STORE);
    let mut pc = Wide::load(files(exe)).expect("a short loop");
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 1023, None, &|| false), Ok(false));
    assert_eq!(pc.cycles(), 8 * 1023);
    assert_eq!(&pc.ram()[0x10300..0x10302], &341u16.to_le_bytes());
    assert!(host::entries().first > before);
}

#[test]
fn short_visits_to_the_same_loop_still_need_the_normal_warm_up() {
    host::install();
    let mut pc = Wide::load(files(mz(COUNT_AND_STORE))).expect("a short loop");
    let before = host::entries().first;
    for _ in 0..8 {
        assert_eq!(pc.run(8 * 510, None, &|| false), Ok(false));
    }
    assert_eq!(host::entries().first, before);
    assert_eq!(pc.run(8 * 510, None, &|| false), Ok(false));
    assert_eq!(&pc.ram()[0x10300..0x10302], &1530u16.to_le_bytes());
    assert!(host::entries().first > before);
}

#[test]
fn a_word_move_can_wrap_before_the_modrm_byte_or_the_displacement() {
    host::install();
    for split in [1u8, 2] {
        // The guest writes the start of MOV AX,[0300h] at the end of CS.
        // The following bytes at CS:0000h supply the rest of the operand.
        let mut body = [0x8b, 0x06, 0, 3][usize::from(split)..].to_vec();
        body.extend([0x66, 0xa3, 4, 3]); // store EAX
        let entry = body.len() as u8;
        body.extend([
            0x66, 0xb8, 0, 0, 0xcd, 0xab, // EAX = ABCD0000h
            0xbd, 0x02, 0x02, 0xbb, 0x34, 0x12, // BP = 202h, BX = 1234h
            0x89, 0x5e, 0xfe, // SS:[BP-2] aliases DS:0300h
        ]);
        if split == 1 {
            body.extend([0x2e, 0xc6, 6, 0xff, 0xff, 0x8b]);
        } else {
            body.extend([0x2e, 0xc7, 6, 0xfe, 0xff, 0x8b, 6]);
        }
        body.extend([0xeb, (body.len() as u8 + 2 + split).wrapping_neg()]);
        let mut exe = mz(&body);
        exe[20] = entry;
        let mut pc = Wide::load(files(exe)).expect("an executable with a wrapping word move");
        assert_eq!(pc.run(100, Some(u32::from(entry)), &|| false), Ok(true));
        assert_eq!(&pc.ram()[0x10304..0x10308], &0xabcd1234u32.to_le_bytes());
    }
}

#[test]
fn a_warm_offset_wraps_before_adding_the_segment_base() {
    host::install();
    let exe = mz(&[
        0x66, 0xbd, 0xf0, 0xff, 0x55, 0xaa, // EBP = AA55FFF0h
        0xbe, 0x20, 2, 0xb8, 0x34, 0x12, // SI = 220h, AX = 1234h
        0x89, 0x42, 0xf0, // SS:[BP+SI-16] aliases DS:0300h
        0x83, 0x06, 0, 3, 1, // ADD word [0300h],1
        0xb8, 0xff, 0xff, 0x8e, 0xd8, // DS = FFFFh
        0x8b, 0x06, 0x10, 0, // linear 100000h is outside this RAM
    ]);
    let mut pc = Wide::load(files(exe)).expect("an executable with a high data segment");
    assert_eq!(pc.run(100, None, &|| false), Err(crate::Halt::Crashed));
    assert_eq!(pc.cycles(), 7 * super::TICKS);
    assert_eq!(&pc.ram()[0x10300..0x10302], &0x1235u16.to_le_bytes());
}

#[test]
fn short_branches_observe_the_flags_and_stop_after_the_displacement() {
    host::install();
    let exe = mz(&[
        0xbc, 0, 8, 0x54, 0x5b, // PUSH SP saves the value before the decrement
        0x89, 0x1e, 0, 3, // save BX
        0xb8, 0xff, 0x80, 0x88, 0xe1, // AX = 80FFh, CL = AH
        0x2a, 0xc8, 0x80, 0xd1, 0x7e, // SUB CL,AL borrows, ADC CL,7Eh gives zero
        0x75, 2, 0x74, 1, 0xf4, // JNZ falls through, JZ skips HLT
        0x83, 0xc3, 0xff, 0xc1, 0xeb, 4, // BX = (0800h - 1) >> 4
        0x88, 0x1e, 2, 3, 0xeb, 0xfe, // save BL and loop
    ]);
    let mut pc = Wide::load(files(exe)).expect("an executable with short jumps");
    assert_eq!(pc.run(200, Some(24), &|| false), Ok(true));
    assert_eq!(pc.cycles(), 10 * super::TICKS);
    assert_eq!(&pc.ram()[0x10300..0x10302], &0x800u16.to_le_bytes());
    assert_eq!(pc.run(4 * super::TICKS, Some(34), &|| false), Ok(true));
    assert_eq!(pc.cycles(), 13 * super::TICKS);
    assert_eq!(pc.ram()[0x10302], 0x7f);
}

#[test]
fn a_new_path_obeys_the_stop_and_rejoins_the_translated_loop() {
    host::install();
    let exe = mz(&[
        0xb9, 0, 0x10, 0x40, 0xe2, 0xfd, // 4096 iterations of INC AX and LOOP
        0xbb, 0, 0, 0xb9, 0, 4, // BX = 0, CX = 1024
        0x43, 0x89, 0x1e, 0, 3, 0xe2, 0xf9, // INC BX, store, LOOP
        0xeb, 0xee, // return to INC AX with CX = 0
    ]);
    let mut pc = Wide::load(files(exe)).expect("two loops on the same page");
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 10_000, Some(17), &|| false), Ok(true));
    assert_eq!(pc.cycles(), 8 * (1 + 2 * 4096 + 4));
    let first = host::entries().first;
    assert!(first > before);
    assert_eq!(pc.run(8 * 3, Some(17), &|| false), Ok(true));
    assert_eq!(&pc.ram()[0x10300..0x10302], &2u16.to_le_bytes());

    // The second loop finishes below the rebuild threshold. Only the
    // jump back to the original loop can enter native code again.
    for _ in 0..7 {
        assert_eq!(pc.run(8 * 3 * 128, None, &|| false), Ok(false));
    }
    assert_eq!(host::entries().first, first);
    let remaining = 1 + 3 * (1022 - 7 * 128) + 1;
    assert_eq!(pc.run(8 * (remaining + 100), None, &|| false), Ok(false));
    assert_eq!(&pc.ram()[0x10300..0x10302], &1024u16.to_le_bytes());
    assert!(host::entries().first > first);
}

#[test]
fn memory_forms_select_the_default_segment_and_signed_displacement() {
    host::install();
    let mut body = vec![
        0xbb, 0, 0x10, 0xbd, 0, 0x20, // BX = 1000h, BP = 2000h
        0xbe, 0, 4, 0xbf, 0, 8, // SI = 400h, DI = 800h
    ];
    // BP selects SS, 100h bytes above DS in the test EXE.
    let bases = [
        0x11400, 0x11800, 0x12500, 0x12900, 0x10400, 0x10800, 0x12100, 0x11000,
    ];
    for mode in [0, 0x40, 0x80] {
        for rm in 0..8 {
            let m = mode | rm;
            body.extend([0xc6, m]); // MOV byte [address], immediate
            match m {
                6 => body.extend([0, 0x40]), // direct DS:4000h
                0x40..=0x47 => body.push(0xfe),
                0x80..=0x87 => body.extend([0x40, 0]),
                _ => {}
            }
            body.push(m + 1);
        }
    }
    body.extend([
        0x3e, 0xc6, 0x46, 0, 0xaa, // DS:[BP] overrides SS
        0x67, 0xc6, 0x04, 0x75, 0, 0x1a, 0, 0, 0xbb, // [ESI*2 + 1A00h]
    ]);
    let back = -(body.len() as i16 + 3);
    body.push(0xe9);
    body.extend(back.to_le_bytes());
    let mut pc = Wide::load(files(mz(&body))).expect("a loop covering the ModR/M table");
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 31 * 256, None, &|| false), Ok(false));
    assert!(host::entries().first > before);
    for (rm, base) in bases.into_iter().enumerate() {
        let direct = if rm == 6 { 0x14000 } else { base };
        assert_eq!(pc.ram()[direct], rm as u8 + 1);
        assert_eq!(pc.ram()[base - 2], rm as u8 + 0x41);
        assert_eq!(pc.ram()[base + 0x40], rm as u8 + 0x81);
    }
    assert_eq!(pc.ram()[0x12000], 0xaa);
    assert_eq!(pc.ram()[0x12200], 0xbb);
}

#[test]
fn x32_segment_changes_preserve_selectors_and_their_bases() {
    host::install();
    let exe = x32_image(&[
        0xbc, 0, 0x40, 0, 0, // ESP = 4000h
        0xb8, 0x34, 0, 0, 0, // zero-base selector
        0x1e, 0x8e, 0xd8, // PUSH DS, MOV DS,AX
        0x8c, 0x1d, 0, 0x20, 0, 0,    // store DS in conventional RAM
        0x07, // POP ES
        0x26, 0x8c, 0x05, 0, 0x20, 0, 0, // store ES in the flat image
        0x06, 0x1f, 0xeb, 0xeb, // PUSH ES, POP DS, repeat from PUSH DS
    ]);
    let mut pc = Wide::load_x32(files(exe)).expect("an X-32 loop with two selectors");
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 9002, None, &|| false), Ok(false));
    assert_eq!(&pc.ram()[0x2000..0x2002], &0x34u16.to_le_bytes());
    assert_eq!(&pc.ram()[0x102000..0x102002], &0x33u16.to_le_bytes());
    assert!(host::entries().first > before);
}

#[test]
fn accumulator_products_keep_both_halves_and_the_carry_flag() {
    compare(
        &[
            0x66, 0xbb, 0xfd, 0xff, 0xff, 0xff, // MOV EBX,-3
            0x66, 0xb8, 0x81, 0, 0, 0x80, // MOV EAX,80000081h
            0xf6, 0xe3, // MUL BL
            0x83, 0xd1, 0, // ADC CX,0
            0xa3, 0, 3, // store AX
            0xf7, 0xeb, // IMUL BX
            0x89, 0x16, 2, 3, // store DX
            0x66, 0xf7, 0xe3, // MUL EBX
            0x66, 0x89, 0x16, 4, 3, // store EDX
            0x66, 0xf7, 0xeb, // IMUL EBX
            0x66, 0xa3, 8, 3, // store EAX
            0xeb, 0xdb, // back to MOV EAX
        ],
        18,
    );
}

#[test]
fn division_preserves_the_sign_of_the_remainder_and_partial_registers() {
    compare(
        &[
            0x66, 0xbb, 7, 0, 0, 0, // MOV EBX,7
            0xb8, 0x85, 0xff, 0xf6, 0xfb, // AX = -123, IDIV BL
            0xa3, 0, 3, // store AL and AH
            0xb8, 0x2e, 0xfb, 0x99, 0xf7, 0xfb, // AX = -1234, CWD, IDIV BX
            0x89, 0x16, 2, 3, // store DX
            0x66, 0xb8, 0x9c, 0xff, 0xff, 0xff, // EAX = -100
            0x66, 0x99, 0x66, 0xf7, 0xfb, // CDQ, IDIV EBX
            0x66, 0xa3, 4, 3, // store EAX
            0x66, 0x31, 0xd2, 0x66, 0xf7, 0xf3, // XOR EDX,EDX, DIV EBX
            0xeb, 0xd7, // back to MOV AX
        ],
        18,
    );
}

#[test]
fn a_divide_fault_in_a_warm_loop_reaches_the_interpreter() {
    host::install();
    for dividend in [0, 256u16] {
        let [lo, hi] = dividend.to_le_bytes();
        let exe = mz(&[
            0xbb,
            0xff,
            0x00, // MOV BX,255
            0xb9,
            0x00,
            0x08, // MOV CX,2048
            0xb8,
            lo,
            hi,
            0xf6,
            0xf3, // MOV AX,dividend, DIV BL
            0xe2,
            0xf9, // LOOP back to MOV AX
            0xb3,
            u8::from(dividend != 0),
            0xeb,
            0xf5, // zero divisor or quotient overflow
        ]);
        let mut pc = Wide::load(files(exe)).expect("a loop ending in a divide fault");
        let before = host::entries().first;
        assert_eq!(pc.run(8 * 9000, None, &|| false), Err(crate::Halt::Crashed));
        assert!(host::entries().first > before);
    }
}

#[test]
fn double_shifts_use_the_other_operand_and_preserve_flags_for_zero_counts() {
    compare(
        &[
            0x66, 0xb8, 0x91, 0x22, 0x33, 0x44, // MOV EAX,44332291h
            0x66, 0xbb, 0x88, 0x77, 0x66, 0x55, // MOV EBX,55667788h
            0x0f, 0xa4, 0xd8, 16, // SHLD AX,BX,16
            0x0f, 0xac, 0xc3, 7, // SHRD BX,AX,7
            0x66, 0x0f, 0xa5, 0xd8, // SHLD EAX,EBX,CL
            0x66, 0x0f, 0xad, 0xc3, // SHRD EBX,EAX,CL
            0x9f, 0x66, 0xa3, 0, 3, // LAHF, store EAX
            0x41, 0xeb, 0xe8, // INC CX, repeat from SHLD AX
        ],
        18,
    );
}

#[test]
fn a_saved_sign_and_zero_survive_a_native_exit() {
    host::install();
    let exe = mz(&[
        0xb4, 0xd7, 0x9e, // SAHF with SF, ZF, AF, PF and CF
        0xb4, 0, 0x9f, // clear AH, LAHF
        0x88, 0x26, 0, 3, // store AH
        0xeb, 0xf6, // back to SAHF
    ]);
    let mut pc = Wide::load(files(exe)).expect("a flag round trip");
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 5002, None, &|| false), Ok(false));
    assert_eq!(pc.run(8 * 3, None, &|| false), Ok(false));
    assert_eq!(pc.ram()[0x10300], 0xd7);
    assert!(host::entries().first > before);
}

#[test]
fn empty_bit_scans_preserve_the_destination_and_sign() {
    compare(
        &[
            0xbb, 0x34, 0x12, // MOV BX,1234h
            0x31, 0xc0, // XOR AX,AX
            0x0f, 0xbc, 0xd8, // BSF BX,AX
            0x75, 1, 0x41, // count zero sources
            0x89, 0x1e, 0, 3, // store BX
            0x83, 0xf8, 1, // CMP AX,1 sets SF
            0x0f, 0xbd, 0xd8, // BSR BX,AX
            0x79, 1, 0x42, // count preserved signs
            0xeb, 0xe9, // back to XOR AX,AX
        ],
        18,
    );
}

#[test]
fn unit_steps_preserve_carry_across_signed_overflow() {
    compare(
        &[
            0x66, 0xb8, 0xff, 0xff, 0xff, 0x7f, // MOV EAX,7fffffffh
            0xf9, // STC
            0x66, 0x40, // INC EAX
            0x70, 1, 0x43, // skip INC BX on overflow
            0x72, 1, 0x41, // skip INC CX on carry
            0x66, 0x48, // DEC EAX
            0x71, 1, 0x42, // count overflows in DX
            0x40, 0x48, // INC AX, DEC AX
            0xfe, 0xc4, 0xfe, 0xcc, // INC AH, DEC AH
            0x66, 0xa3, 0, 3, // MOV [300h],EAX
            0xeb, 0xe6, // JMP back to STC
        ],
        16,
    );
}

#[test]
fn transfers_preserve_the_other_lanes_and_the_address_source() {
    compare(
        &[
            0x66, 0xba, 0x12, 0x80, 0x34, 0x56, // MOV EDX,56348012h
            0xbb, 0x03, 0x08, // MOV BX,0803h
            0x88, 0xf0, // MOV AL,DH
            0x88, 0xc4, // MOV AH,AL
            0x84, 0xe4, // TEST AH,AH
            0x79, 1, 0x41, // count negative values in CX
            0x30, 0xe4, // XOR AH,AH
            0x83, 0xf8, 0, // CMP AX,0
            0x88, 0xc2, // MOV DL,AL
            0x66, 0x89, 0x17, // MOV [BX],EDX
            0x66, 0x8b, 0x1f, // MOV EBX,[BX]
            0xeb, 0xe5, // JMP back to MOV BX
        ],
        16,
    );
}

#[test]
fn unaligned_string_operands_resume_at_their_own_continuations() {
    compare(
        &[
            0xbe, 0x01, 4, // SI = 0401h
            0xbf, 0x03, 6, // DI = 0603h
            0x66, 0xff, 0x04, // INC DWORD PTR [SI]
            0xb9, 17, 0, // CX = 17
            0xf3, 0x66, 0xa5, // REP MOVSD
            0xeb, 0xef, // repeat with a different value
        ],
        16,
    );
}

#[test]
fn aligned_and_unaligned_dwords_match_the_interpreter() {
    compare(
        &[
            0xbb, 0x00, 0x08, // MOV BX,0800h
            0x66, 0x40, // INC EAX
            0x66, 0x89, 0x07, // MOV [BX],EAX
            0x66, 0x8b, 0x17, // MOV EDX,[BX]
            0x66, 0x89, 0x57, 0x05, // MOV [BX+5],EDX
            0x66, 0x8b, 0x47, 0x05, // MOV EAX,[BX+5]
            0xeb, 0xee, // JMP back to INC
        ],
        16,
    );
}

#[test]
fn arithmetic_branches_and_saved_flags_match_the_interpreter() {
    compare(
        &[
            0x66, 0x05, 0x01, 0x01, 0x01, 0x01, // ADD EAX,01010101
            0x66, 0x35, 0xfe, 0x01, 0x42, 0x20, // XOR EAX,204201fe
            0x66, 0xa3, 0, 3, // MOV [300],EAX
            0x40, 0x9c, 0x5b, 0x89, 0x1e, 4, 3, // INC AX, PUSHF, POP BX, MOV [304],BX
            0x3c, 0x80, 0x7c, 1, 0x41, 0x89, 0x0e, 6, 3, 0xeb, 0xde,
        ],
        16,
    );
}

#[test]
fn a_busy_loop_can_stop_at_an_odd_address_and_resume() {
    host::install();
    let mut pc = Wide::load(files(mz(&[0x40, 0xa3, 0, 3, 0xeb, 0xfa]))).expect("a loop");
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 6000, None, &|| false), Ok(false));
    assert!(host::entries().first > before);
    assert_eq!(pc.run(8 * 500, Some(1), &|| false), Ok(true));
    assert_eq!(pc.cycles(), 8 * 6001);
    assert_eq!(pc.run(8 * 500, Some(4), &|| false), Ok(true));
    assert_eq!(pc.cycles(), 8 * 6002);
    assert_eq!(&pc.ram()[0x10300..0x10302], &2001u16.to_le_bytes());
}

#[test]
fn writing_a_warm_loop_changes_the_next_execution() {
    host::install();
    let exe = mz(&[
        0xb9, 0x88, 0x13, // MOV CX,5000
        0x40, 0xe2, 0xfd, // INC AX, LOOP
        0xa3, 0, 3, 0x2e, 0xc6, 6, 3, 0, 0x48, // CS:[3] = DEC AX
        0xb9, 0xe8, 3, 0xeb, 0xef, // repeat 1000 times
    ]);
    let mut pc = Wide::load(files(exe)).expect("a self-modifying loop");
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 12006, None, &|| false), Ok(false));
    assert!(host::entries().first > before);
    assert_eq!(&pc.ram()[0x10300..0x10302], &4000u16.to_le_bytes());
}

fn flat_loop(body: &[u8]) -> Wide {
    let mut exe = linear_image();
    exe.truncate(512 + 10);
    exe.extend_from_slice(body);
    let last = (exe.len() - 512) as u32;
    exe[64 + 44..64 + 48].copy_from_slice(&last.to_le_bytes());
    Wide::load_le(files(exe)).expect("an LE executable with a relocated store and a loop")
}

#[test]
fn near_jumps_chain_across_a_dpmi_allocation() {
    host::install();
    // Warm up a register jump to 110014h, then use it to enter a
    // second page for the first time after growing the guest bank.
    let mut body = vec![
        0xb9, 0x10, 0x27, 0, 0, // MOV ECX,10000
        0xba, 0x14, 0, 0x11, 0, // MOV EDX,110014h
        0x49, 0x74, 2, 0xff, 0xe2, // DEC ECX / JZ allocate / JMP EDX
        0x31, 0xdb, 0xb9, 0, 0x10, 0, 0, // request 4 KiB
        0xb8, 1, 5, 0, 0, 0xcd, 0x31, // DPMI 0501h
        0x31, 0xc9, 0xba, 0, 2, 0x11, 0, 0xff, 0xe2, // enter 110200h
    ];
    body.resize(0x200 - 10, 0x90);
    body.extend([
        0xff, 5, 0x10, 0x10, 0x11, 0, // INC DWORD [111010h]
        0xe9, 9, 0xfe, 0xff, 0xff, // JMP 110014h
    ]);
    let mut pc = flat_loop(&body);
    let initial = pc.ram().len();
    assert_eq!(pc.run(8 * (30_009 + 60_000), None, &|| false), Ok(false));
    assert_eq!(pc.ram().len(), initial + 4096);
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 10_000, None, &|| false), Ok(false));
    assert!((1..=16).contains(&(host::entries().first - before)));
    assert_eq!(&pc.ram()[0x111010..0x111014], &14_000u32.to_le_bytes());
}

#[test]
fn aliased_dword_operands_keep_the_carry_until_writeback() {
    host::install();
    let mut pc = flat_loop(&[
        0xb8, 0, 0, 0, 0xc0, // MOV EAX,C0000000h
        0x01, 0xc0, 0x40, // ADD EAX,EAX then INC with carry set
        0x11, 0xc0, 0x48, // ADC EAX,EAX produces 3 and carry, DEC leaves 2
        0x83, 0xd0, 5, // ADC EAX,5 produces 8
        0x01, 0x05, 0x10, 0x10, 0x11, 0, // ADD [111010h],EAX
        0xeb, 0xea,
    ]);
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 80_001, None, &|| false), Ok(false));
    assert!(host::entries().first > before);
    assert_eq!(&pc.ram()[0x111010..0x111014], &80_000_u32.to_le_bytes());
}

#[test]
fn a_flat_clock_poll_observes_the_next_hundredth_inside_one_run() {
    host::install();
    let mut pc = flat_loop(&[
        0xb4, 0x2c, // MOV AH,2Ch
        0xf9, 0xcd, 0x21, 0x72, 8, // STC, read time, trap if CF remains set
        0x89, 0x15, 0, 0x10, 0x11, 0, // store EDX in the data object
        0xeb, 0xf3, 0xeb, 0xfe,
    ]);
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 10_007, None, &|| false), Ok(false));
    assert!(host::entries().first > before);
    assert_eq!(&pc.ram()[0x111000..0x111004], &1u32.to_le_bytes());
}

#[test]
fn an_empty_keyboard_poll_yields_when_a_key_arrives() {
    host::install();
    let mut pc = flat_loop(&[
        0xb4, 1, 0xcd, 0x16, 0x74, 0xfa, // poll until a key is available
        0xa2, 0, 0x10, 0x11, 0, 0xeb, 0xfe, // store AL and wait
    ]);
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 6000, None, &|| false), Ok(false));
    assert!(host::entries().first > before);
    pc.text(b"e");
    assert_eq!(pc.run(8 * 12, Some(21), &|| false), Ok(true));
    assert_eq!(pc.ram()[0x111000], b'e');
    assert!(pc.input_pending());
}

#[test]
fn a_flat_loop_can_temporarily_switch_to_a_nonzero_data_base() {
    host::install();
    let mut pc = flat_loop(&[
        0x1e, 0x6a, 0x31, 0x1f, // preserve DS and select the DOS area
        0xff, 5, 0, 4, 0, 0,    // INC dword [0400h]
        0x1f, // restore flat DS
        0xa1, 0, 4, 2, 0, // read back the counter through the flat selector
        0xa3, 0x10, 0x10, 0x11, 0, // copy into the data object
        0xeb, 0xe9,
    ]);
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 80_001, None, &|| false), Ok(false));
    assert!(host::entries().first > before);
    for at in [0x20400, 0x111010] {
        assert_eq!(&pc.ram()[at..at + 4], &10_000_u32.to_le_bytes());
    }
}

#[test]
fn a_flat_copy_uses_the_selected_segment_and_restores_the_selector() {
    host::install();
    let mut pc = flat_loop(&[
        0x06, 0x6a, 0x31, 0x07, // save ES and select conventional DOS memory
        0xbe, 0, 0x10, 0x11, 0, 0xbf, 1, 4, 0, 0, // relocated source and odd destination
        0xb9, 1, 0, 0, 0, 0xf3, 0xa5, 0xf3, 0xa5, // copy once, then with ECX zero
        0x07, 0x8c, 0xc0, 0xa3, 0x10, 0x10, 0x11, 0, // restore ES and save its selector
        0xeb, 0xdf,
    ]);
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 8400, None, &|| false), Ok(false));
    assert!(host::entries().first > before);
    assert_eq!(&pc.ram()[0x20401..0x20405], &[0x12, 0x34, 0x56, 0x78]);
    assert_eq!(&pc.ram()[0x111010..0x111014], &0x24u32.to_le_bytes());
}

#[test]
fn an_indirect_loop_preserves_flags_and_obeys_the_stop_address() {
    host::install();
    let exe = mz(&[
        0xbc, 0, 8, 0xbe, 12, 0, // SP = 800h, SI = subroutine
        0xff, 0xd6, 0x41, 0xeb, 0xfb, 0x90, // CALL SI, INC CX, repeat
        0xc8, 4, 0, 0, // ENTER 4,0
        0x9f, 0x30, 0xd2, 0x9e, // LAHF, XOR DL,DL, SAHF
        0xc9, 0xc3, // LEAVE, RET
    ]);
    let mut pc = Wide::load(files(exe)).expect("an indirect call to a local subroutine");
    assert_eq!(pc.run(8 * 6002, None, &|| false), Ok(false));
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 100, Some(8), &|| false), Ok(true));
    assert_eq!(pc.stack_pointer(), 0x800);
    assert_eq!(host::entries().first - before, 1);
}

#[test]
fn siblings_preserve_both_pages_of_an_unaligned_native_store() {
    host::install();
    let exe = mz(&[
        0x66, 0x05, 1, 1, 1, 1, // ADD EAX,01010101h
        0x66, 0xa3, 0xff, 0x17, // store across a snapshot boundary
        0xeb, 0xf4,
    ]);
    let mut pc = Wide::load(files(exe)).expect("a loop with a four-byte store");
    let counter = |pc: &Wide| {
        let bytes = pc.ram()[0x117ff..0x11803]
            .try_into()
            .expect("a four-byte counter");
        u32::from_le_bytes(bytes)
    };
    assert_eq!(pc.run(8 * 3 * 2000, None, &|| false), Ok(false));
    let old = counter(&pc);
    pc.compact();
    let mut earlier = pc.clone();
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 3, None, &|| false), Ok(false));
    assert!(host::entries().first > before);
    let new = old.wrapping_add(0x0101_0101);
    assert_eq!(counter(&pc), new);
    pc.compact();

    // Alternate the siblings so neither can reclaim its own parked RAM.
    // The earlier one saves again without touching the counter.
    assert_eq!(earlier.run(8, None, &|| false), Ok(false));
    earlier.compact();
    assert_eq!(pc.run(8, None, &|| false), Ok(false));
    assert_eq!(counter(&pc), new);
    assert_eq!(earlier.run(0, None, &|| false), Ok(false));
    assert_eq!(counter(&earlier), old);
}

#[test]
fn dos_file_read_replaces_code_during_a_single_run() {
    host::install();
    let mut exe = linear_image();
    // Keep the relocated store at the start of the LE code object.
    exe.truncate(512 + 10);
    exe.extend_from_slice(&[
        0xba, 0x80, 0, 0x11, 0, 0xb8, 0, 0x3d, 0, 0, 0xcd, 0x21, // open PATCH.BIN
        0x89, 0xc3, 0xb9, 0x88, 0x13, 0, 0, // EBX = handle, ECX = 5000
        0x46, 0xe2, 0xfd, // INC ESI / LOOP at offset 29
        0x89, 0x35, 0, 0x10, 0x11, 0, // store ESI
        0x85, 0xff, 0x75, 25, 0x47, // finish after the second pass
        0xba, 29, 0, 0x11, 0, 0xb9, 1, 0, 0, 0, // EDX = loop, ECX = 1
        0xb8, 0, 0x3f, 0, 0, 0xcd, 0x21, // DOS read directly onto INC
        0xb9, 0xe8, 3, 0, 0, 0xeb, 0xda, // repeat 1000 times
        0xeb, 0xfe,
    ]);
    exe.resize(512 + 128, 0);
    exe.extend_from_slice(b"PATCH.BIN\0");
    let last = (exe.len() - 512) as u32;
    exe[64 + 44..64 + 48].copy_from_slice(&last.to_le_bytes());
    let mut pc = Wide::load_le(std::sync::Arc::from([
        File {
            name: "TEST.EXE",
            data: exe.into(),
        },
        File {
            name: "PATCH.BIN",
            data: vec![0x4e].into(),
        }, // DEC ESI
    ]))
    .expect("an LE executable and one byte of replacement code");
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 13000, Some(67), &|| false), Ok(true));
    assert!(host::entries().first > before);
    assert_eq!(&pc.ram()[0x111000..0x111004], &4000u32.to_le_bytes());
}

#[test]
fn a_store_to_the_next_page_changes_a_translated_loop_displacement() {
    host::install();
    let exe = mz(&[
        0xbc, 0, 8, // SP = 800h
        0x2e, 0xc7, 0x06, 0xff, 1, 0xe2, 0xfe, // LOOP to itself at CS:1ffh
        0x2e, 0xc6, 0x06, 1, 2, 0xc3, // RET at CS:201h
        0xb9, 0x88, 0x13, // CX = 5000
        0xe8, 0xe9, 1, // CALL 1ffh
        0x2e, 0xc6, 0x06, 0, 2, 0, // target the RET by replacing only the displacement
        0xb9, 10, 0, 0xe8, 0xdd, 1, // CX = 10, CALL 1ffh
        0x89, 0x0e, 0, 3, 0xeb, 0xfe, // store CX and spin
    ]);
    let mut pc = Wide::load(files(exe)).expect("a loop spanning two pages");
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 5100, None, &|| false), Ok(false));
    assert!(host::entries().first > before);
    assert_eq!(&pc.ram()[0x10300..0x10302], &9u16.to_le_bytes());
}

#[test]
fn a_rewritten_loop_still_stops_at_the_requested_instruction() {
    host::install();
    let exe = mz(&[
        0x31, 0xc0, 0xb9, 0xff, 0xff, // AX = 0, CX = 65535
        0x40, // INC AX or DEC AX
        0x2e, 0x80, 0x36, 5, 0, 8, // toggle the opcode at CS:5
        0xe2, 0xf7, // LOOP to offset 5
        0xa3, 0, 3, 0xeb, 0xfe, // save AX and spin
    ]);
    let mut pc = Wide::load(files(exe)).expect("a self-modifying real-mode loop");
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 150_000, None, &|| false), Ok(false));
    assert!(host::entries().first > before);
    assert_eq!(pc.run(8 * 4, Some(5), &|| false), Ok(true));
    assert_eq!(pc.run(8 * 50_000, Some(17), &|| false), Ok(true));
    assert_eq!(&pc.ram()[0x10300..0x10302], &1u16.to_le_bytes());
}

#[test]
fn overlapping_code_segments_validate_their_own_translated_bytes() {
    host::install();
    let mut body = vec![
        0xbc, 0, 8, 0xb9, 0x88, 0x13, // SP = 800h, CX = 5000
        0x9a, 0x30, 0, 0x11, 0x10, // CALL 1011:0030 aliases 1010:0040
        0xe2, 0xf9, 0xa3, 0, 5, // LOOP to CALL, store AX
        0x2e, 0xc6, 0x06, 0x40, 0, 0x48, // CS:[40h] = DEC AX
        0xb9, 0xe8, 3, 0xeb, 0xeb, // repeat 1000 times
    ];
    body.resize(0x40, 0x90);
    body.extend_from_slice(&[0x40, 0xcb]); // INC AX, RETF
    let mut pc = Wide::load(files(mz(&body))).expect("a far call inside the caller's page");
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 24008, None, &|| false), Ok(false));
    assert!(host::entries().first > before);
    assert_eq!(&pc.ram()[0x10500..0x10502], &4000u16.to_le_bytes());
}

#[test]
fn a_store_only_callee_keeps_the_callers_registers_and_flags() {
    compare(
        &[
            0xbc, 0, 8, 0xb9, 0x34, 0x12, // SP = 800h, CX = 1234h
            0x2e, 0xc7, 0x06, 0, 2, 0xa3, 0, // MOV [400h],AX at CS:200h
            0x2e, 0xc7, 0x06, 2, 2, 4, 0xc3, // final address byte, RET
            0x40, 0xf9, // INC AX, STC
            0xe8, 0xe7, 1, // CALL 200h
            0x11, 0xca, // ADC DX,CX
            0x89, 0x16, 2, 4, // store DX
            0xeb, 0xf3, // repeat from INC
        ],
        24,
    );
}

#[test]
fn clock_exits_resume_at_each_offset_of_a_long_translated_block() {
    host::install();
    let mut body = vec![0xb8, 0, 0]; // MOV AX,0
    body.extend([0x40; 156]); // INC AX, enough to span several sets of guards
    body.extend([0xa3, 0, 0x0a, 0xe9, 0x5e, 0xff]); // store, jump back 162 bytes
    let mut pc = Wide::load(files(mz(&body))).expect("a loop with a long straight path");
    let rounds = 40;
    let steps = 158;
    assert_eq!(pc.run(8 * (1 + rounds * steps), None, &|| false), Ok(false));
    let before = host::entries().first;
    for split in 1..steps {
        assert_eq!(pc.run(8 * split, None, &|| false), Ok(false));
        assert_eq!(pc.run(8 * (steps - split), None, &|| false), Ok(false));
        let expected = ((rounds + split) * 156) as u16;
        assert_eq!(&pc.ram()[0x10a00..0x10a02], &expected.to_le_bytes());
    }
    assert!(host::entries().first - before >= 2 * (steps - 1));
}

#[test]
fn video_output_keeps_the_interrupt_frame_and_both_clock_steps() {
    host::install();
    let exe = mz(&[
        0xbc, 0, 0x10, // SP = 1000h
        0xb8, 0x7f, 0x02, 0xfd, 0x04, 1, // AH = 2, STD, ADD AL,1
        0xcd, 0x10, 0xeb, 0xf6, // INT 10h, repeat from MOV AX
    ]);
    let mut pc = Wide::load(files(exe)).expect("a loop calling the video BIOS");
    assert_eq!(pc.run(8 * (1 + 6 * 2000), None, &|| false), Ok(false));
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 6 * 1000, None, &|| false), Ok(false));
    assert!((1..=16).contains(&(host::entries().first - before)));
    assert_eq!(pc.stack_pointer(), 0x1000);
    // IP, CS and FLAGS, including direction, interrupt enable and overflow.
    assert_eq!(
        &pc.ram()[0x110fa..0x11100],
        &[11, 0, 0x10, 0x10, 0x92, 0x0e]
    );
    assert_eq!(pc.run(8 * 4, None, &|| false), Ok(false));
    assert_eq!(pc.stack_pointer(), 0xffa);
    assert_eq!(pc.run(8, Some(11), &|| false), Ok(true));
    assert_eq!(pc.stack_pointer(), 0x1000);
}

#[test]
fn a_replaced_video_vector_runs_the_guest_handler() {
    host::install();
    let exe = mz(&[
        0xbc, 0, 0x10, 0xb9, 0xb8, 0x0b, // SP = 1000h, CX = 3000
        0xb4, 9, 0xcd, 0x10, 0xe2, 0xfa, // print, loop
        0x31, 0xc0, 0x8e, 0xc0, // ES = 0
        0x26, 0xc7, 6, 0x40, 0, 0x20, 0, // INT 10h offset = 20h
        0x26, 0x8c, 0x0e, 0x42, 0, // segment = CS
        0xeb, 0xe8, 0x90, 0x90, // use the same call site
        0x43, 0xcf, // INC BX, IRET
    ]);
    let mut pc = Wide::load(files(exe)).expect("a replaceable video interrupt vector");
    assert_eq!(pc.run(8 * 13000, Some(0x20), &|| false), Ok(true));
    assert_eq!(pc.stack_pointer(), 0xffa);
}

#[test]
fn near_calls_share_the_native_frame_until_a_budget_or_stop() {
    for sp in [0x1000u16, 0x901] {
        near_calls(sp);
    }
}

fn near_calls(sp: u16) {
    host::install();
    // At 0901h the return address straddles a physical page.
    let [lo, hi] = sp.to_le_bytes();
    let exe = mz(&[
        0xbc, lo, hi, 0xb8, 0, 0, // set SP, clear AX
        0x2e, 0xc7, 6, 0, 2, 0x40, 0xc3, // INC AX / RET at CS:200h
        0xe8, 0xf0, 1, 0xa3, 0, 0x0a, 0xeb, 0xf8, // call, store, repeat
    ]);
    let mut pc = Wide::load(files(exe)).expect("a near call to the next page");
    assert_eq!(pc.run(8 * (3 + 5000 * 5), None, &|| false), Ok(false));
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 2000 * 5, None, &|| false), Ok(false));
    // Each budget spans hundreds of calls. The first pair of entries
    // can still require validation after the change of run.
    assert!((1..=16).contains(&(host::entries().first - before)));
    assert_eq!(&pc.ram()[0x10a00..0x10a02], &7000u16.to_le_bytes());
    let start = pc.cycles();
    assert_eq!(pc.run(8000, Some(0x201), &|| false), Ok(true));
    assert_eq!(pc.cycles() - start, 16);
    assert_eq!(pc.run(16, None, &|| false), Ok(false));
    assert_eq!(&pc.ram()[0x10a00..0x10a02], &7001u16.to_le_bytes());
}

#[test]
fn word_registers_preserve_the_upper_halves_for_386_overrides() {
    host::install();
    let exe = mz(&[
        0x66, 0xb8, 0xff, 0xff, 0x34, 0x12, // MOV EAX,1234FFFFh
        0x66, 0xbb, 0, 0, 1, 0, // MOV EBX,10000h
        0xb9, 0x10, 0x27, 0x40, 0xe2, 0xfd, // INC AX ten thousand times
        0x66, 0xa3, 0, 3, // MOV [300h],EAX
        0x67, 0x89, 3, // MOV [EBX],AX
        0xeb, 0xfe,
    ]);
    let mut pc = Wide::load_word_registers(files(exe)).expect("an MZ with 386 overrides");
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 21_000, Some(25), &|| false), Ok(true));
    assert!(host::entries().first > before);
    assert_eq!(&pc.ram()[0x10300..0x10304], &0x1234_270fu32.to_le_bytes());
    assert_eq!(&pc.ram()[0x20000..0x20002], &9999u16.to_le_bytes());
}

#[test]
fn conditional_bytes_and_loops_stay_in_one_native_frame() {
    host::install();
    let mut body = vec![
        0xfe, 0xc3, 0x80, 0xfb, 0x7f, // INC BL, CMP BL,7Fh
        0x0f, 0x95, 0xc4, // SETNE AH
    ];
    for cc in 0..16 {
        // All sixteen SETcc variants use the same flags and store a byte.
        // Keep the output beyond the code page's instruction spill.
        body.extend([0x0f, 0x90 | cc, 0x06, cc, 5]);
    }
    body.extend([
        0xb9, 3, 0, 0xe0, 0xfe, // LOOPNE, with and without ZF
        0xb9, 3, 0, 0xe1, 0xfe, // LOOPE, with and without ZF
        0x89, 0x0e, 0x20, 5, // store the remaining count
    ]);
    body.extend([0xeb, (body.len() as u8 + 2).wrapping_neg()]);
    let mut pc = Wide::load(files(mz(&body))).expect("a loop containing conditional stores");
    // Wide::run compares the registers, flags and memory with the interpreter.
    assert_eq!(pc.run(8 * 12_000, None, &|| false), Ok(false));
    let before = host::entries().first;
    assert_eq!(pc.run(8 * 10_000, None, &|| false), Ok(false));
    assert!((1..=16).contains(&(host::entries().first - before)));
}

#[test]
fn a_native_store_can_replace_a_cached_callee_on_another_page() {
    host::install();
    let exe = mz(&[
        0xbc, 0, 8, 0xbb, 0x40, 0xc3, // SP = 800h, BX = INC AX / RET
        0xb9, 0x88, 0x13, // CX = 5000
        0x2e, 0x89, 0x1e, 0, 2, // CS:[200h] = BX
        0xe8, 0xef, 1, 0xe2, 0xf6, // CALL 200h, LOOP to the store
        0xa3, 0, 5, 0xb3, 0x48, // [500h] = AX, replace INC by DEC
        0xb9, 0xe8, 3, 0xeb, 0xec, // repeat 1000 times
    ]);
    for load in [Wide::load, Wide::load_word_registers] {
        let mut pc = load(files(exe.clone())).expect("a loop with a writable subroutine");
        let before = host::entries().first;
        assert_eq!(pc.run(8 * 30008, None, &|| false), Ok(false));
        assert!(host::entries().first > before);
        assert_eq!(&pc.ram()[0x10500..0x10502], &4000u16.to_le_bytes());
    }
}

#[test]
fn repeated_copies_resume_at_the_exact_clock_boundary() {
    compare(
        &[
            0xb9, 0x00, 0x40, // MOV CX,4000h
            0xbf, 0x00, 0x08, // MOV DI,0800h
            0xb8, 0x20, 0x19, // MOV AX,1920h
            0xf3, 0xab, // REP STOSW
            0xeb, 0xf3,
        ],
        20,
    );
}

#[test]
fn carry_chains_multiply_and_shift_in_a_changed_segment() {
    compare(
        &[
            0xbb, 0x40, 0x10, 0x8e, 0xc3, // MOV BX,1040h / MOV ES,BX
            0xb9, 0x03, 0, // MOV CX,3
            0xf9, 0x15, 0xff, 0xff, // STC / ADC AX,FFFFh
            0x1d, 0, 0, // SBB AX,0
            0x6b, 0xc0, 0xfb, // IMUL AX,AX,-5
            0x26, 0x89, 0x06, 0xff, 1, // store across a physical page boundary
            0xd3, 0xf8, // SAR AX,CL
            0x41, 0xeb, 0xe4,
        ],
        15,
    );
}

#[test]
fn rotate_counts_and_bit_indices_cross_lane_boundaries() {
    compare(
        &[
            0x41, 0x40, // INC CX, INC AX
            0xd2, 0xc0, 0xd3, 0xc8, // ROL AL,CL / ROR AX,CL
            0xd1, 0xd0, 0xd0, 0xd8, // RCL AX,1 / RCR AL,1
            0x0f, 0xab, 0xc8, // BTS AX,CX
            0x0f, 0xbc, 0xd0, 0x0f, 0xbd, 0xd8, // BSF DX,AX / BSR BX,AX
            0x0f, 0xb3, 0xd0, // BTR AX,DX
            0xba, 0xff, 0xff, // DX = -1
            0x0f, 0xbb, 0x16, 3, 4, // BTC word [403h],DX
            0xa3, 5, 4, 0xeb, 0xdd,
        ],
        19,
    );
}

#[test]
fn far_and_indirect_calls_restore_segments_and_stack() {
    compare(
        &[
            0xbc, 0, 8, 0xbb, 15, 0, // SP = 800h, BX = subroutine
            0xff, 0xd3, // CALL BX
            0x9a, 0x26, 1, 0xff, 0x0f, // CALL 0fff:126h (offset 22)
            0xeb, 0xf7, // back to CALL BX
            0x1e, 0x0e, 0x1f, 0x99, 0x1f, 0x40,
            0xc3, // change DS, CWD, restore DS, INC AX, RET
            0x06, 0xfd, 0xc4, 0x3e, 1, 4, // PUSH ES, STD, LES DI,[401h]
            0xfc, 0x07, 0xa3, 5, 4, 0xcb, // CLD, POP ES, save AX, RETF
        ],
        36,
    );
}

#[test]
fn unaligned_memory_and_partial_registers_match() {
    compare(
        &[
            0x41, 0x88, 0xcd, 0x80, 0xf5, 0xa5, 0x89, 0x0e, 1, 3, 0x8b, 0x1e, 1, 3, 0x88, 0x3e, 4,
            3, 0xeb, 0xec,
        ],
        12,
    );
}
