//! Small guest programs leave their results in a buffer in DOS memory.
use super::{Halt, Wide, files, mz, x32_image};

fn run(body: &[u8]) -> Result<Wide, Halt> {
    let mut bytes = body.to_vec();
    bytes.extend_from_slice(&[0xeb, 0xfe]);
    let mut pc = Wide::load(files(mz(&bytes)))?;
    assert!(pc.run(8000, Some(body.len() as u32), &|| false)?);
    Ok(pc)
}

fn words(body: &[u8], expected: &[u16]) {
    // STOSW appends the answer without changing the arithmetic flags.
    let mut code = vec![0xbf, 0, 3];
    code.extend_from_slice(body);
    let pc = run(&code).expect("a finite 16-bit guest");
    let bytes = &pc.ram()[0x10300..][..2 * expected.len()];
    let got: Vec<_> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .copied()
        .map(u16::from_le_bytes)
        .collect();
    assert_eq!(got, expected, "{body:02x?}");
}

#[test]
fn rotations_shifts_and_carry_use_the_operand_width() {
    for (op, value) in [
        (0xc0, 3),
        (0xc8, 0xc000),
        (0xd0, 2),
        (0xd8, 0x4000),
        (0xe0, 2),
        (0xe8, 0x4000),
        (0xf8, 0xc000),
    ] {
        words(
            &[
                0xb8, 1, 0x80, 0xf8, 0xd1, op, 0xab, // 8001h, one bit with carry clear
                0x0f, 0x92, 0xc0, 0x0f, 0xb6, 0xc0, 0xab, // SETC, MOVZX
                0xb8, 1, 0x80, 0xb1, 32, 0xd3, op, 0xab, // CL masked to zero
            ],
            &[value, 1, 0x8001],
        );
    }
    words(
        &[
            0xba, 0x34, 0x12, 0xb8, 0xcd, 0xab, 0x0f, 0xa4, 0xd0, 4, 0xab, // SHLD
            0xb1, 4, 0x0f, 0xad, 0xd0, 0xab, // SHRD from DX
        ],
        &[0xbcd1, 0x4bcd],
    );
}

#[test]
fn bit_indices_wrap_in_registers_and_cross_word_boundaries_in_memory() {
    words(
        &[
            0x31, 0xc0, 0x0f, 0xba, 0xe8, 31, // BTS AX,31
            0x0f, 0xba, 0xf8, 3, 0xab, // BTC AX,3
            0x0f, 0xbc, 0xd8, 0x93, 0xab, 0x93, // BSF
            0x0f, 0xbd, 0xd8, 0x93, 0xab, 0x93, // BSR
            0xb9, 0xff, 0xff, 0x0f, 0xb3, 0x0e, 2, 3, // BTR [302h],CX, bit -1
            0x19, 0xc0, 0xab, // capture carry
            0xb9, 0x10, 0, 0x0f, 0xab, 0x0e, 2, 3, // BTS [302h],CX, bit 16
            0x0f, 0xa3, 0x0e, 2, 3, 0x19, 0xc0, 0xab,
        ],
        &[8, 3, 15, 0xffff, 0xffff],
    );
}

#[test]
fn multiplication_and_division_keep_the_high_half_and_signed_remainder() {
    words(
        &[
            0xb8, 0xff, 0xff, 0xbb, 3, 0, 0xf7, 0xe3, 0xab, 0x92, 0xab, 0x92, // MUL BX
            0xf7, 0xf3, 0xab, 0x92, 0xab, // DIV BX
            0xb0, 0xf9, 0x98, 0x99, 0xf7, 0xfb, 0xab, 0x92, 0xab, // -7 / 3
            0xb0, 0xfe, 0xf6, 0xeb, 0xab, 0xf6, 0xfb, 0xab, // byte IMUL / IDIV
            0xb0, 0xff, 0xf6, 0xe3, 0xab, 0xf6, 0xf3, 0xab, 0x6b, 0xc3, 0xfe, 0xab, 0x0f, 0xaf,
            0xc3, 0xab, // signed immediate, register
        ],
        &[
            0xfffd, 2, 0xffff, 0, 0xfffe, 0xffff, 0xfffa, 0xfe, 765, 255, 0xfffa, 0xffee,
        ],
    );
    for body in [
        &[0x31, 0xdb, 0xf7, 0xf3][..],                        // zero divisor
        &[0xb8, 0, 1, 0xb3, 1, 0xf6, 0xf3],                   // 256 does not fit in AL
        &[0xb8, 0, 0x80, 0x99, 0xbb, 0xff, 0xff, 0xf7, 0xfb], // signed overflow
    ] {
        assert!(matches!(run(body), Err(Halt::Crashed)));
    }
}

#[test]
fn packed_and_unpacked_decimal_adjustments() {
    words(
        &[
            0xb8, 0x49, 0, 0x04, 0x52, 0x27, 0xab, // 49 + 52
            0x9f, 0x80, 0xe4, 1, 0xab, 0x9e, // save the decimal carry
            0xb8, 0x21, 0, 0x2c, 0x13, 0x2f, 0xab, // 21 - 13
            0xb0, 42, 0xd4, 10, 0xab, // AAM
        ],
        &[1, 0x101, 8, 0x402],
    );
}

#[test]
fn nested_enter_copies_the_enclosing_frames_before_allocating_locals() {
    words(
        &[
            0xbc, 0, 8, 0x89, 0xe5, // SP = BP = 0800h
            0x68, 0x34, 0x12, 0x68, 0x78, 0x56, // two enclosing frame pointers
            0xc8, 4, 0, 0x23, // ENTER 4,3 with the high bits set
            0x89, 0xe0, 0xab, 0x89, 0xe8, 0xab, // SP, BP
            0x8b, 0x46, 0xfe, 0xab, // first parent
            0x8b, 0x46, 0xfc, 0xab, // second parent
            0x8b, 0x46, 0xfa, 0xab, // link to this frame
            0xc9, 0x89, 0xe0, 0xab, 0x89, 0xe8, 0xab, // caller's SP, BP
        ],
        &[0x7f0, 0x7fa, 0x1234, 0x5678, 0x7fa, 0x7fc, 0x800],
    );
}

#[test]
fn stack_frames_and_register_saves_preserve_the_callers_data() {
    words(
        &[
            0xbd, 0x34, 0x12, 0xc8, 0x10, 0, 0, // ENTER
            0xb8, 0xef, 0xbe, 0x60, 0x31, 0xc0, 0x61, 0xab, // PUSHA / POPA
            0xc9, 0x95, 0xab, // LEAVE
            0x6a, 0xff, 0x58, 0xab, 0x68, 0x12, 0x34, 0x58, 0xab, 0x1e, 0x0f, 0xa1, 0x0f, 0xa0,
            0x0f, 0xa9, 0x0f, 0xa8, 0x58, 0xab, // DS via FS and GS
            0xf9, 0x9c, 0xf8, 0x9d, 0x19, 0xc0, 0xab,
        ],
        &[0xbeef, 0x1234, 0xffff, 0x3412, 0x1000, 0xffff],
    );
}

#[test]
fn palette_string_output_advances_only_the_source() {
    words(
        &[
            0xba, 0xc9, 3, 0xbe, 0, 3, 0xb9, 3, 0, 0xf3, 0x6e, 0x96, 0xab, 0x91, 0xab,
        ],
        &[0x303, 0],
    );
}

#[test]
fn repeat_string_operations_stop_at_the_first_difference() {
    words(
        &[
            0xb8, 0x34, 0x12, 0xb9, 3, 0, 0xf3, 0xab, // fill
            0xbe, 0, 3, 0xb9, 3, 0, 0xf3, 0xa5, // copy
            0xc6, 0x06, 8, 3, 0x55, // change the middle word
            0xbf, 6, 3, 0xbe, 0, 3, 0xb9, 3, 0, 0xf3, 0xa7, // REPE CMPSW
            0xbf, 12, 3, 0x91, 0xab, 0x96, 0xab, 0xb0, 0x55, 0xb9, 6, 0, 0xbf, 11, 3, 0xfd, 0xf2,
            0xae, 0xfc, // backwards SCASB
            0x89, 0xf8, 0xbf, 16, 3, 0xab, 0x91, 0xab, 0xbe, 8, 3, 0xad, 0xab, 0xbb, 0, 3, 0x31,
            0xc0, 0xd7, 0xab, // LODSW, XLAT
        ],
        &[
            0x1234, 0x1234, 0x1234, 0x1234, 0x1255, 0x1234, 1, 0x304, 0x307, 2, 0x1255, 0x34,
        ],
    );
}

fn protected(body: &[u8]) -> Wide {
    let mut bytes = body.to_vec();
    bytes.extend_from_slice(&[0xeb, 0xfe]);
    let mut pc = Wide::load_x32(files(x32_image(&bytes))).expect("a protected mode executable");
    assert_eq!(
        pc.run(8000, Some(13 + body.len() as u32), &|| false),
        Ok(true)
    );
    pc
}

#[test]
fn processor_identification_matches_the_available_clock_and_coprocessor() {
    let pc = protected(&[
        0xbf, 0, 0x10, 0, 0, 0x31, 0xc0, 0x0f, 0xa2, // vendor
        0x93, 0xab, 0x92, 0xab, 0x91, 0xab, 0xb8, 1, 0, 0, 0, 0x0f, 0xa2, 0xab, 0x92, 0xab, 0x0f,
        0x31, 0xab, 0x0f, 0x31, 0xab,
    ]);
    let result = &pc.ram()[0x101000..];
    assert_eq!(&result[..12], b"GenuineIntel");
    let read =
        |index| u32::from_le_bytes(result[index..index + 4].try_into().expect("a double word"));
    assert_eq!(read(12), 0x520);
    assert_eq!(read(16) & 0x11, 0x11);
    assert!(read(24) > read(20));
}

#[test]
fn the_coprocessor_obeys_all_four_rounding_modes_for_both_signs() {
    for (mode, positive, negative) in [(0, 2, -2), (1, 2, -3), (2, 3, -2), (3, 2, -2)] {
        let pc = protected(&[
            0xdb,
            0xe3, // FNINIT
            0xbb,
            0,
            0x10,
            0,
            0, // scratch area
            0x66,
            0xc7,
            3,
            0x7f,
            3 | (mode << 2),
            0xd9,
            0x2b, // FLDCW
            0xd9,
            0x7b,
            2, // FNSTCW
            0xc7,
            0x43,
            4,
            0,
            0,
            0x20,
            0x40, // 2.5f
            0xd9,
            0x43,
            4,
            0xdb,
            0x53,
            8, // FLD, FIST without popping
            0xd9,
            0xe0,
            0xd9,
            0xfc,
            0xdf,
            0x5b,
            12, // FCHS, FRNDINT, FISTP
        ]);
        let out = &pc.ram()[0x101000..];
        assert_eq!(&out[..2], &out[2..4]);
        assert_eq!(&out[8..12], &i32::to_le_bytes(positive));
        assert_eq!(&out[12..14], &i16::to_le_bytes(negative));
    }
}

#[test]
fn floating_point_arithmetic_and_comparison_preserve_the_next_stack_entry() {
    let pc = protected(&[
        0xbb, 0, 0x10, 0, 0, 0xc7, 3, 9, 0, 0, 0, // integer 9
        0xdb, 3, 0xd9, 0xfa, 0xd9, 0xc0, // load, root, duplicate
        0xde, 0xc9, 0xd9, 0xfa, // square and take the root again
        0xd9, 0xe8, 0xde, 0xc1, // add 1
        0xdd, 0x53, 8, 0xd9, 0x53, 16, // store 4 as double and single
        0xd9, 0xe0, 0xd9, 0xe4, 0xdd, 0x7b, 20, // negative, test, store status
        0xd9, 0xe1, 0xdc, 0x63, 8, // ABS, subtract saved 4
        0xd9, 0xe4, 0xdf, 0xe0, 0x66, 0x89, 0x43, 22, // compare with zero
        0xd9, 0xe8, 0xd9, 0xc9, 0xde, 0xd9, // compare zero with one, pop twice
        0xdd, 0x7b, 24,
    ]);
    let out = &pc.ram()[0x101000..];
    assert_eq!(&out[8..16], &4_f64.to_le_bytes());
    assert_eq!(&out[16..20], &4_f32.to_le_bytes());
    assert_eq!(&out[20..26], &[0, 1, 0, 0x40, 0, 1]);
}
