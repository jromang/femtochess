use super::super::tests::image;
use super::{File, Halt, Wide};
use std::sync::Arc;

mod ems;
mod instructions;
mod services;

#[test]
fn cli_defers_bios_clock_writes_until_interrupts_resume() {
    let body = [
        0xfa, 0x31, 0xc0, 0x8e, 0xd8, // CLI, DS = 0
        0xc6, 6, 0x6c, 4, 0x55, // BIOS tick byte
        0xb9, 0xff, 0xff, 0xe2, 0xfe, // loop across a timer boundary
        0xfb, 0xeb, 0xfe, // STI and wait
    ];
    let mut pc = Wide::load(files(mz(&body))).expect("a real-mode clock client");
    assert_eq!(pc.run(2 * super::TICK, Some(15), &|| false), Ok(true));
    assert_eq!(pc.ram()[0x46c], 0x55);
    assert_eq!(pc.run(2 * super::TICK, None, &|| false), Ok(false));
    assert_eq!(pc.ram()[0x46c], 3);
}

pub(super) fn files(bytes: Vec<u8>) -> Arc<[File]> {
    Arc::from([File {
        name: "TEST.EXE",
        data: bytes.into(),
    }])
}

pub(super) fn mz(body: &[u8]) -> Vec<u8> {
    let mut exe = image();
    exe.truncate(32);
    exe[6] = 0;
    exe.extend_from_slice(body);
    exe[2] = exe.len() as u8;
    exe
}

// The handler records two return IPs in the PSP segment and clears TF
// in the second interrupt frame so the final loop runs at normal speed.
pub(super) const SINGLE_STEP: &[u8] = &[
    0x1e, 0x0e, 0x1f, 0xba, 29, 0, // DS:DX = handler
    0xb8, 1, 0x25, 0xcd, 0x21, 0x1f, // install INT 1, restore DS
    0xbf, 0, 3, 0x16, 0x58, // DI = 0300h, AX = SS
    0x68, 2, 1, 0x9d, // POPF enables single stepping
    0x8e, 0xd0, 0xbc, 0, 2, // MOV SS,AX inhibits a trap until after MOV SP
    0x42, 0xeb, 0xfe, // INC DX, JMP $
    0x55, 0x89, 0xe5, 0x8b, 0x46, 2, 0xab, // save the return IP
    0x81, 0xff, 4, 3, 0x75, 5, // keep stepping until DI = 0304h
    0x81, 0x66, 6, 0xff, 0xfe, 0x5d, 0xcf, // clear TF, POP BP, IRET
];

#[test]
fn single_step_resumes_after_the_stack_pair_and_honours_the_saved_flags() {
    let mut pc = Wide::load(files(mz(SINGLE_STEP))).expect("a real-mode INT 1 handler");
    assert_eq!(pc.run(1000, Some(21), &|| false), Ok(true));
    pc.compact();
    assert_eq!(pc.run(1000, None, &|| false), Ok(false));
    assert_eq!(&pc.ram()[0x10300..0x10306], &[26, 0, 27, 0, 0, 0]);
    assert_eq!(pc.stack_pointer(), 0x200);
}

#[test]
fn dos_calendar_belongs_to_the_launched_guest() {
    let exe = mz(&[
        0xb4, 0x2a, 0xcd, 0x21, // get DOS date
        0x89, 0x0e, 0, 3, 0x89, 0x16, 2, 3, 0xa2, 4, 3, 0xeb, 0xfe,
    ]);
    let mut pc = Wide::load(files(exe)).expect("DOS calendar reader");
    let mut guest = pc.clone();
    guest.date = super::DosDate {
        year: 2024,
        month: 2,
        day: 29,
        weekday: 4,
    };
    guest.compact();
    assert_eq!(guest.run(1000, None, &|| false), Ok(false));
    assert_eq!(&guest.ram()[0x10300..0x10305], &[0xe8, 7, 29, 2, 4]);
    assert_eq!(pc.run(1000, None, &|| false), Ok(false));
    assert_eq!(&pc.ram()[0x10300..0x10305], &[0xd2, 7, 1, 2, 5]);
}

#[test]
fn dos_list_links_the_process_to_live_conventional_memory_blocks() {
    let exe = mz(&[
        0xb4, 0x52, 0xcd, 0x21, // ES:BX points two bytes past the first MCB segment
        0x26, 0x8b, 0x47, 0xfe, 0xa3, 0, 3, // segment of the process header
        0x26, 0x8b, 0x47, 0x22, 0xa3, 2, 3, // NUL ends the device list
        0x1e, 0x07, 0xbb, 0x40, 0, 0xb4, 0x4a, 0xcd, 0x21, // resize PSP
        0xbb, 2, 0, 0xb4, 0x48, 0xcd, 0x21, // allocate two paragraphs
        0x8e, 0xc0, 0xb4, 0x49, 0xcd, 0x21, // free the new block
        0xeb, 0xfe,
    ]);
    let mut pc = Wide::load(files(exe)).expect("a DOS arena reader");
    assert_eq!(pc.run(1000, Some(34), &|| false), Ok(true));
    let ram = pc.ram();
    assert_eq!(&ram[0x10300..0x10304], &[0xff, 0x0f, 0xff, 0xff]);
    assert_eq!(&ram[0xfff0..0xfff5], &[b'M', 0, 0x10, 0x40, 0]);
    assert_eq!(&ram[0x10400..0x10405], &[b'M', 0, 0x10, 2, 0]);
    assert_eq!(&ram[0x10430..0x10435], &[b'Z', 0, 0, 0xbc, 0x8f]);
    assert_eq!(pc.run(1000, Some(40), &|| false), Ok(true));
    assert_eq!(&pc.ram()[0x10400..0x10405], &[b'Z', 0, 0, 0xbf, 0x8f]);
}

#[test]
fn keyboard_reports_control_during_the_read_and_releases_it_afterwards() {
    let exe = mz(&[
        0xb4, 0, 0xcd, 0x16, 0xa2, 0, 3, // read key and save AL
        0xb4, 2, 0xcd, 0x16, 0xa2, 1, 3, // flags at the time of the read
        0xb4, 2, 0xcd, 0x16, 0xa2, 2, 3, 0xeb, 0xf7, // keep polling the flags
    ]);
    let mut pc = Wide::load(files(exe)).expect("a valid keyboard poller");
    assert_eq!(pc.control_text(b'C', &|| false), Ok(()));
    assert_eq!(&pc.ram()[0x10300..0x10303], &[3, 4, 4]);
    assert_eq!(pc.run(1000, None, &|| false), Ok(false));
    assert_eq!(&pc.ram()[0x10300..0x10303], &[3, 4, 0]);
}

#[test]
fn resuming_an_earlier_ply_rebuilds_ram_from_its_own_snapshot() {
    let exe = mz(&[0xff, 0x06, 0, 3, 0xeb, 0xfa]); // INC word [0300h], JMP back
    let mut pc = Wide::load(files(exe)).expect("an executable with a counter");
    let advance = |machine: &mut Wide, value| {
        assert_eq!(
            machine.run(2 * super::STEP_TICKS, None, &|| false),
            Ok(false)
        );
        assert_eq!(machine.ram()[0x10300], value);
    };
    advance(&mut pc, 1);
    pc.compact();
    let mut earlier = pc.clone();
    advance(&mut pc, 2);
    pc.compact();
    advance(&mut earlier, 2);
    advance(&mut earlier, 3);
    earlier.compact();
    advance(&mut pc, 3);
    advance(&mut earlier, 4);
}

#[test]
fn a_dos_read_preserves_the_middle_and_edges_of_a_multi_page_transfer() {
    let exe = mz(&[
        0xba, 0x18, 1, 0xb8, 0, 0x3d, 0xcd, 0x21, // open at DS:0118h
        0x89, 0xc3, 0xb9, 2, 8, 0xba, 0xff, 0x13, // handle, 2050 bytes, DS:13FFh
        0xb4, 0x3f, 0xcd, 0x21, 0xeb, 0xfe, 0, 0, b'D', b'A', b'T', 0,
    ]);
    let data: bytes::Bytes = vec![0x5a; 2050].into();
    let mut pc = Wide::load(Arc::from([
        File {
            name: "TEST.EXE",
            data: exe.into(),
        },
        File {
            name: "DAT",
            data: data.clone(),
        },
    ]))
    .expect("a DOS program and its data");
    pc.compact();
    assert_eq!(pc.run(2000, Some(20), &|| false), Ok(true));
    pc.compact();
    let mut copy = pc.clone();
    assert_eq!(pc.run(8, None, &|| false), Ok(false));
    assert_eq!(copy.run(8, None, &|| false), Ok(false));
    assert_eq!(&copy.ram()[0x113ff..0x11c01], &*data);
}

#[test]
fn a_prefix_at_the_segment_end_wraps_to_the_first_opcode() {
    let mut exe = mz(&[
        0xb8, 0x34, 0x12, 0xcd, 0xab, // MOV EAX,ABCD1234h with the preceding prefix
        0x66, 0xa3, 0, 3, // store EAX
        0x2e, 0xc6, 0x06, 0xff, 0xff, 0x66, // CS:[FFFFh] = operand-size override
        0xeb, 0xee, // JMP FFFFh
    ]);
    exe[20] = 9; // start at the store to CS
    let mut pc = Wide::load(files(exe)).expect("an executable with a wrapping code offset");
    assert_eq!(pc.run(80, Some(9), &|| false), Ok(true));
    assert_eq!(&pc.ram()[0x10300..0x10304], &0xabcd1234u32.to_le_bytes());
}

#[test]
fn the_prefix_limit_includes_the_opcode() {
    let mut body = vec![0x66; super::MAX_INSTRUCTION - 1];
    body.push(0x90);
    let mut pc = Wide::load(files(mz(&body))).expect("a prefixed NOP");
    assert_eq!(pc.run(8, None, &|| false), Ok(false));
    body.insert(0, 0x66);
    let mut pc = Wide::load(files(mz(&body))).expect("a DOS image with too many prefixes");
    assert_eq!(pc.run(8, None, &|| false), Err(Halt::Crashed));
}

#[test]
fn address_and_operand_overrides_survive_a_snapshot() {
    let exe = mz(&[
        0x66, 0xbb, 0x00, 0x03, 0, 0, // EBX = 0x300
        0x66, 0xb9, 3, 0, 0, 0, // ECX = 3
        0x66, 0xb8, 0xff, 0xff, 0xff, 0x7f, 0x66, 0x40, // INC EAX
        0x67, 0x66, 0x89, 0x44, 0x8b, 4, // DS:[EBX + ECX*4 + 4]
        0xb4, 8, 0xcd, 0x21, 0xa2, 0x14, 0x03, 0xeb, 0xfe,
    ]);
    let mut pc = Wide::load(files(exe)).expect("well-formed test EXE");
    assert_eq!(pc.run(2000, Some(26), &|| false), Ok(true));
    pc.compact();
    for key in b"ed" {
        let mut branch = pc.clone();
        branch.text(&[*key]);
        assert_eq!(branch.run(2000, Some(33), &|| false), Ok(true));
        assert_eq!(&branch.ram()[0x10310..0x10315], &[0, 0, 0, 128, *key]);
    }
}

#[test]
fn a_truncated_store_does_not_change_the_tail_of_ram() {
    let exe = mz(&[
        0xb8, 0xff, 0xff, 0x8e, 0xc0, // ES = last paragraph in the real-mode window
        0x66, 0xb8, 1, 2, 3, 4, // EAX = 04030201h
        0x26, 0x66, 0xa3, 13, 0, // three bytes remain at ES:000Dh
    ]);
    let mut pc = Wide::load(files(exe)).expect("an executable with a truncated store");
    let tail = pc.ram().len() - 3;
    let original = pc.ram()[tail..].to_vec();
    assert_eq!(pc.run(100, None, &|| false), Err(Halt::Crashed));
    assert_eq!(&pc.ram()[tail..], original);
}

#[test]
fn bad_effective_address_stops_the_guest() {
    let mut pc = Wide::load(files(mz(&[0x67, 0x66, 0xa1, 0xfc, 0xff, 0xff, 0x7f])))
        .expect("valid image with an invalid guest read");
    assert_eq!(pc.run(500, None, &|| false), Err(Halt::Crashed));
}

#[test]
fn overlay_relocations_use_the_requested_fixup_segment() {
    let mut exe = mz(&[
        0xba, 0x10, 0x01, 0xbb, 0x1a, 0x01, 0xb8, 3, 0x4b, 0xcd, 0x21, 0xeb, 0xfe,
    ]);
    exe.resize(48, 0);
    exe.extend_from_slice(b"PART.EXE\0\0\0\x30\x34\x12");
    exe[2] = exe.len() as u8;
    let mut pc = Wide::load(Arc::from([
        File {
            name: "TEST.EXE",
            data: exe.into(),
        },
        File {
            name: "PART.EXE",
            data: image().into(),
        },
    ]))
    .expect("valid overlay pair");
    assert_eq!(pc.run(2000, Some(11), &|| false), Ok(true));
    assert_eq!(&pc.ram()[0x30000..0x30003], &[0xb8, 0x34, 0x12]);
}

#[test]
fn resident_handler_is_visible_to_the_second_program() {
    let helper = mz(&[
        0x0e, 0x1f, // DS = CS
        0xba, 0x11, 0x00, 0xb8, 0x60, 0x25, 0xcd, 0x21, // hook INT 60h
        0xba, 0x40, 0, 0xb4, 0x31, 0xcd, 0x21, // keep 64 paragraphs
        0xb0, 0x56, 0xcf, // handler
    ]);
    let second = mz(&[0xcd, 0x60, 0xa2, 0, 2, 0xeb, 0xfe]);
    let mut pc = Wide::load_resident(Arc::from([
        File {
            name: "TSR.EXE",
            data: helper.into(),
        },
        File {
            name: "MAIN.EXE",
            data: second.into(),
        },
    ]))
    .expect("TSR and main image");
    // The new PSP follows the resident block and its allocation header.
    assert_eq!(pc.run(2000, Some(0x415), &|| false), Ok(true));
    assert_eq!(pc.ram()[0x10610], 0x56);
}

pub(super) fn x32_image(body: &[u8]) -> Vec<u8> {
    let mut exe = mz(&[0xeb, 0xfe]);
    let mut nested = mz(&[1, 0]);
    nested.resize(32 + 16 + 13, 0);
    exe.extend_from_slice(&nested);
    exe.extend_from_slice(body);
    exe
}

#[test]
fn wrapped_mz_segment_must_still_enter_the_loaded_image() {
    let mut exe = mz(&[0x0e, 0x58, 0xa3, 0, 3, 0xeb, 0xfe]); // save CS
    exe[22..24].copy_from_slice(&0xfff0_u16.to_le_bytes());
    for ip in [0xff_u16, 0x107] {
        exe[20..22].copy_from_slice(&ip.to_le_bytes());
        assert!(matches!(Wide::load(files(exe.clone())), Err(Halt::Crashed)));
    }
    exe[20..22].copy_from_slice(&0x100_u16.to_le_bytes());
    let mut pc = Wide::load(files(exe)).expect("PSP:0100 aliases the first code byte");
    assert_eq!(pc.run(1000, Some(5), &|| false), Ok(true));
    assert_eq!(&pc.ram()[0x10300..0x10302], &0x1000_u16.to_le_bytes());
}

#[test]
fn a_seek_beyond_eof_is_reversible_and_reads_no_data() {
    let mut exe = mz(&[
        0xba, 0x40, 1, 0xb8, 0, 0x3d, 0xcd, 0x21, // open at DS:0140
        0x93, 0x31, 0xc9, 0xba, 2, 0, 0xb8, 2, 0x42, 0xcd, 0x21, // end + 2
        0xb9, 1, 0, 0xba, 0, 3, 0xb4, 0x3f, 0xcd, 0x21, 0xa3, 2, 3, 0xb9, 0xff, 0xff, 0xba, 0xfd,
        0xff, 0xb8, 1, 0x42, 0xcd, 0x21, // current - 3
        0xb9, 1, 0, 0xba, 1, 3, 0xb4, 0x3f, 0xcd, 0x21, 0xeb, 0xfe,
    ]);
    exe.resize(32 + 64, 0);
    exe.extend_from_slice(b"A.BIN\0");
    exe[2] = exe.len() as u8;
    let mut set = files(exe).to_vec();
    set.push(File {
        name: "A.BIN",
        data: bytes::Bytes::from_static(&[1, 2, 3]),
    });
    let mut pc = Wide::load(set.into()).expect("a real-mode file reader");
    assert_eq!(pc.run(4000, None, &|| false), Ok(false));
    assert_eq!(&pc.ram()[0x10300..0x10304], &[0, 3, 0, 0]);
}

#[test]
fn unclaimed_irq_vectors_preserve_the_callers_registers() {
    let exe = mz(&[
        0xb8, 0, 0x4f, 0xcd, 0x0a, 0xcd, 0x0d, 0xa3, 0, 4, 0xeb, 0xfe,
    ]);
    let mut pc = Wide::load(files(exe)).expect("a real-mode interrupt probe");
    assert_eq!(pc.run(4000, None, &|| false), Ok(false));
    assert_eq!(&pc.ram()[0x10400..0x10402], &[0, 0x4f]);
}

#[test]
fn dos_star_dot_star_includes_extensionless_names() {
    let exe = mz(&[
        0xc7, 6, 0, 3, b'*', b'.', 0xc7, 6, 2, 3, b'*', 0, 0xba, 0, 3, 0xb4, 0x4e, 0xcd, 0x21,
        0xb4, 0x4f, 0xcd, 0x21, 0xeb, 0xfe,
    ]);
    let mut set = files(exe).to_vec();
    set.push(File {
        name: "BOOK",
        data: bytes::Bytes::new(),
    });
    let mut pc = Wide::load(set.into()).expect("a real-mode directory search");
    assert_eq!(pc.run(4000, None, &|| false), Ok(false));
    assert_eq!(&pc.ram()[0x1009e..0x100a3], b"BOOK\0");
}

#[test]
fn dos_enumerates_only_mounted_files_with_the_requested_extension() {
    let exe = mz(&[
        0xc7, 6, 0, 3, b'*', b'.', 0xc7, 6, 2, 3, b'b', b'k', 0xba, 0, 3, 0xb4, 0x4e, 0xcd,
        0x21, // FindFirst *.bk
        0xa0, 0x9e, 0, 0xa2, 0, 4, // first letter from the PSP's DTA
        0xb4, 0x4f, 0xcd, 0x21, // FindNext
        0xa0, 0x9e, 0, 0xa2, 1, 4, 0xb4, 0x4f, 0xcd, 0x21, 0xa3, 2, 4, 0xeb, 0xfe,
    ]);
    let mut set = files(exe).to_vec();
    for name in ["A.BK", "B.BIN", "C.BK"] {
        set.push(File {
            name,
            data: bytes::Bytes::from_static(&[0]),
        });
    }
    let mut pc = Wide::load(set.into()).expect("a real-mode directory search");
    assert_eq!(pc.run(4000, None, &|| false), Ok(false));
    assert_eq!(&pc.ram()[0x10400..0x10404], &[b'A', b'C', 18, 0]);
    assert_eq!(&pc.ram()[0x1009e..0x100a3], b"C.BK\0");
}

#[test]
fn real_mode_vesa_reports_its_mode_and_rejects_an_unknown_mode() {
    let exe = mz(&[
        0xbf, 0, 3, 0xb8, 0, 0x4f, 0xcd, 0x10, // VBE information at ES:0300
        0xa3, 0, 4, 0xbb, 1, 1, 0xb8, 2, 0x4f, 0xcd, 0x10, 0xa3, 2, 4, 0xbb, 2, 1, 0xb8, 2, 0x4f,
        0xcd, 0x10, 0xa3, 4, 4, 0xeb, 0xfe,
    ]);
    let mut pc = Wide::load(files(exe)).expect("a real-mode VESA client");
    pc.enable_vbe().expect("a real-mode video adapter");
    assert_eq!(pc.run(4000, None, &|| false), Ok(false));
    assert_eq!(&pc.ram()[0x10300..0x10304], b"VESA");
    assert_eq!(&pc.ram()[0xc0000..0xc0006], &[1, 1, 0, 1, 0xff, 0xff]);
    assert_eq!(&pc.ram()[0x10400..0x10406], &[0x4f, 0, 0x4f, 0, 0x4f, 1]);
}

#[test]
fn real_mode_coprocessor_probe_leaves_the_test_word_untouched() {
    let exe = mz(&[
        0xc7, 6, 0, 3, 0x55, 0xaa, // MOV word [0300h], AA55h
        0xdb, 0xe3, // FNINIT
        0xd9, 0x3e, 0, 3, // FNSTCW [0300h]
        0xeb, 0xfe,
    ]);
    let mut pc = Wide::load(files(exe)).expect("a real-mode coprocessor probe");
    assert_eq!(pc.run(1000, Some(12), &|| false), Ok(true));
    assert_eq!(&pc.ram()[0x10300..0x10302], &[0x55, 0xaa]);
}

#[test]
fn alt_key_chained_to_the_bios_reaches_the_ring_once() {
    let exe = mz(&[
        0x0e, 0x1f, // DS = CS
        0xba, 12, 0, 0xb8, 9, 0x25, 0xcd, 0x21, // hook IRQ 1
        0xeb, 0xfe, 0x9c, 0x9a, 9, 0, 0, 0xf0, 0xcf, // PUSHF, call BIOS, IRET
    ]);
    let mut pc = Wide::load(files(exe)).expect("a chained keyboard handler");
    assert_eq!(pc.run(1000, Some(10), &|| false), Ok(true));
    assert_eq!(pc.alt_key(0x1f, &|| false), Ok(()));
    assert_eq!(pc.ram()[0x417] & 8, 0);
    assert_eq!(&pc.ram()[0x41c..0x420], &[32, 0, 0, 0x1f]);
    assert!(!pc.input_pending());
}

#[test]
fn a_dos_game_can_probe_com1_and_choose_keyboard_input() {
    let exe = mz(&[
        0x31, 0xd2, 0xb8, 0x43, 0, 0xcd, 0x14, // initialise COM1
        0xa3, 0, 3, 0x31, 0xc0, 0xcd, 0x33, // reset the mouse
        0xa3, 2, 3, 0x89, 0x1e, 4, 3, 0xeb, 0xfe,
    ]);
    let mut standard = Wide::load(files(exe)).expect("a DOS device probe");
    let mut keyboard = standard.clone();
    keyboard.omit_mouse_driver();
    for pc in [&mut standard, &mut keyboard] {
        assert_eq!(pc.run(1024, Some(21), &|| false), Ok(true));
        assert_eq!(&pc.ram()[0x10300..0x10302], &0x6000u16.to_le_bytes());
    }
    assert_eq!(&standard.ram()[0x10302..0x10306], &[255, 255, 2, 0]);
    assert_eq!(&keyboard.ram()[0x10302..0x10306], &[0; 4]);
}

#[test]
fn halt_waits_for_a_timer_interrupt_across_a_snapshot() {
    let exe = mz(&[
        0x0e, 0x1f, // DS = CS
        0xba, 0x14, 0, 0xb8, 0x1c, 0x25, 0xcd, 0x21, // hook INT 1Ch
        0xfb, 0xf4, // STI, HLT
        0x26, 0xfe, 0x06, 0, 3, // increment ES:300h after the callback
        0xeb, 0xfe, 0x90, 0x26, 0xc6, 6, 0, 3, 41, 0xcf, // callback sets ES:300h and returns
    ]);
    let mut pc = Wide::load(files(exe)).expect("a real-mode clock wait");
    assert_eq!(pc.run(8192, Some(17), &|| false), Ok(false));
    pc.compact();
    assert_eq!(pc.run(super::TICK - 8192, Some(17), &|| false), Ok(false));
    assert_eq!(pc.ram()[0x10300], 0);
    assert_eq!(pc.run(8192, Some(17), &|| false), Ok(true));
    assert_eq!(pc.ram()[0x10300], 42);
}

#[test]
fn halt_with_interrupts_masked_cannot_resume_on_a_timer_tick() {
    let mut pc = Wide::load(files(mz(&[0xfa, 0xf4, 0xeb, 0xfe]))).expect("a masked HLT");
    assert_eq!(pc.run(super::TICK * 2, None, &|| false), Err(Halt::Refused));
}

#[test]
fn timer_callback_can_use_ax_and_ds_as_scratch_registers() {
    let mut body = vec![
        0x0e, 0x1f, // DS = CS
        0xba, 0x20, 0, 0xb8, 0x1c, 0x25, 0xcd, 0x21, // hook INT 1Ch
        0xb8, 0x34, 0x12, // AX = 1234h
        0x26, 0x80, 0x3e, 0, 3, 0, 0x74, 0xf8, // wait for ES:300h
        0x26, 0xa3, 1, 3, // save AX
        0x26, 0x8c, 0x1e, 3, 3, // save DS
        0xeb, 0xfe,
    ];
    body.resize(0x20, 0);
    body.extend_from_slice(&[
        0x26, 0xc6, 6, 0, 3, 1, // ES:300h = 1
        0x31, 0xc0, 0x8e, 0xd8, 0xcf, // zero AX and DS, then IRET
    ]);
    let mut pc = Wide::load(files(mz(&body))).expect("a timer callback");
    assert_eq!(pc.run(2 * super::TICK, Some(30), &|| false), Ok(true));
    assert_eq!(&pc.ram()[0x10300..0x10305], &[1, 0x34, 0x12, 0x10, 0x10]);
}

#[test]
fn com_starts_after_its_psp_with_a_near_return_to_dos() {
    let exe = vec![
        0x8c, 0x06, 0x00, 3, // save ES
        0x8c, 0x0e, 0x02, 3, // CS
        0x8c, 0x16, 0x04, 3, // SS
        0x8c, 0x1e, 0x06, 3, // DS
        0x89, 0x26, 0x08, 3, // SP
        0x58, 0xa3, 0x0a, 3, // return address
        0xeb, 0xfe,
    ];
    let mut pc = Wide::load_com(files(exe)).expect("a flat program");
    assert_eq!(pc.run(1000, Some(24), &|| false), Ok(true));
    assert_eq!(
        &pc.ram()[0x10300..0x1030c],
        &[0, 16, 0, 16, 0, 16, 0, 16, 0xfe, 0xff, 0, 0]
    );
    assert_eq!(&pc.ram()[0x10000..0x10002], &[0xcd, 0x20]);
}

#[test]
fn com_must_fit_below_the_stack_and_an_invalid_mz_is_not_a_com() {
    for len in [0, 0xfeff, 0xffff] {
        assert!(matches!(
            Wide::load_com(files(vec![0; len])),
            Err(Halt::Crashed)
        ));
    }
    assert!(Wide::load_com(files(vec![0; 0xfefe])).is_ok());
    assert!(matches!(
        Wide::load(files(vec![0x90; 32])),
        Err(Halt::Crashed)
    ));
}

#[test]
fn timer_zero_advances_between_reads_without_a_bios_tick() {
    let exe = mz(&[
        0xe4, 0x40, 0xa2, 0x00, 3, // low byte
        0xe4, 0x40, 0xa2, 0x01, 3, // high byte
        0xe4, 0x40, 0xa2, 0x02, 3, // next low byte
        0xeb, 0xfe,
    ]);
    let mut pc = Wide::load(files(exe)).expect("a timer reader");
    assert_eq!(pc.run(1000, Some(15), &|| false), Ok(true));
    assert_ne!(pc.ram()[0x10300], pc.ram()[0x10302]);
}

#[test]
fn x32_starts_after_a_short_null_call_trap() {
    let mut exe = x32_image(&[]);
    exe.truncate(exe.len() - 13);
    exe.extend_from_slice(&[
        0xba, 0, 0, 0, 0, 0xe9, 0, 0, 0, 0, // MOV EDX, address and JMP
        0xc6, 0x05, 0, 0x10, 0, 0, 0x42, // MOV byte [1000h], 42h
        0xeb, 0xfe,
    ]);
    let mut pc = Wide::load_x32(files(exe)).expect("a short X-32VM startup sequence");
    assert_eq!(pc.run(1000, Some(17), &|| false), Ok(true));
    assert_eq!(pc.ram()[0x101000], 0x42);
}

#[test]
fn x32_reports_a_bad_read_handle_to_the_caller() {
    let exe = x32_image(&[
        0xbb, 6, 0, 0, 0, // unallocated handle
        0xb9, 1, 0, 0, 0, 0xba, 0, 0x10, 0, 0, 0xb4, 0x3f, 0xcd, 0x21, 0x72, 1,
        0xf4, // stop on unexpected success
        0xa2, 0, 0x10, 0, 0, 0xeb, 0xfe,
    ]);
    let mut pc = Wide::load_x32(files(exe)).expect("an X-32VM DOS read");
    assert_eq!(pc.run(1000, Some(40), &|| false), Ok(true));
    assert_eq!(pc.ram()[0x101000], 6);
}

#[test]
fn x32_learning_files_survive_interleaved_writes_and_close() {
    let mut body = Vec::new();
    for (offset, register) in [(0x100u16, 0xc6), (0x110, 0xc7)] {
        body.push(0xba);
        body.extend_from_slice(&u32::from(offset).to_le_bytes());
        body.extend_from_slice(&[0xb4, 0x3c, 0xcd, 0x21, 0x89, register]); // save handle in ESI / EDI
    }
    for (offset, register) in [(0x100u16, 0xf3), (0x110, 0xfb)] {
        body.extend_from_slice(&[0x89, register, 0xba]);
        body.extend_from_slice(&u32::from(offset).to_le_bytes());
        body.extend_from_slice(&[
            0xb9, 1, 0, 0, 0, 0xb4, 0x40, 0xcd, 0x21, // write first byte of filename
            0xb4, 0x3e, 0xcd, 0x21, // close
        ]);
    }
    for (name, destination) in [(0x110u32, 0x1000u32), (0x100, 0x1001)] {
        body.push(0xba);
        body.extend_from_slice(&name.to_le_bytes());
        body.extend_from_slice(&[0xb8, 0, 0x3d, 0, 0, 0xcd, 0x21, 0x89, 0xc3, 0xba]);
        body.extend_from_slice(&destination.to_le_bytes());
        body.extend_from_slice(&[0xb4, 0x3f, 0xcd, 0x21]); // CX still holds one byte
    }
    let end = 13 + body.len() as u32;
    body.extend_from_slice(&[0xeb, 0xfe]);
    body.resize(0x100 - 13, 0);
    body.extend_from_slice(b"wbook.lrn      \0bbook.lrn      \0");
    let mut pc = Wide::load_x32(files(x32_image(&body))).expect("a two-file DOS programme");
    assert_eq!(pc.run(2000, Some(end), &|| false), Ok(true));
    assert_eq!(&pc.ram()[0x101000..0x101002], b"bw");
}

#[test]
fn protected_mode_attributes_only_see_mounted_files() {
    let exe = x32_image(&[
        0xba, 39, 0, 0, 0, // EDX points to the name after the loop
        0xb8, 0, 0x43, 0, 0, 0xcd, 0x21, 0x89, 0x0d, 0, 0x10, 0,
        0, // save the file attributes
        0x42, 0xcd, 0x21, // skip the first letter and try again
        0x72, 1, 0xf4, 0xeb, 0xfe, b'T', b'E', b'S', b'T', b'.', b'E', b'X', b'E', 0,
    ]);
    let mut pc = Wide::load_x32(files(exe)).expect("an attribute query");
    assert_eq!(pc.run(1000, Some(37), &|| false), Ok(true));
    assert_eq!(pc.ram()[0x101000], 0x20);
}

#[test]
fn x32_spills_and_restores_an_extended_float() {
    let exe = x32_image(&[
        0xd9, 0xe8, // FLD1
        0xdb, 0x3d, 0, 0x10, 0, 0, // FSTP tbyte [1000h]
        0xdb, 0x2d, 0, 0x10, 0, 0, // FLD tbyte [1000h]
        0xdd, 0x1d, 0, 0x20, 0, 0, // FSTP qword [2000h]
        0xeb, 0xfe,
    ]);
    let mut pc = Wide::load_x32(files(exe)).expect("nested DOS executable");
    assert_eq!(pc.run(1000, Some(33), &|| false), Ok(true));
    assert_eq!(&pc.ram()[0x101007..0x10100a], &[0x80, 0xff, 0x3f]);
    assert_eq!(&pc.ram()[0x102000..0x102008], &1f64.to_le_bytes());
    let arena = pc.ram().as_ptr();
    pc.compact();
    for _ in 0..3 {
        let mut branch = pc.clone();
        assert_eq!(branch.run(1000, Some(33), &|| false), Ok(true));
        assert_eq!(branch.ram().as_ptr(), arena);
        assert_eq!(&branch.ram()[0x102000..0x102008], &1f64.to_le_bytes());
        branch.compact();
    }
}

pub(super) fn linear_image() -> Vec<u8> {
    let mut exe = mz(&[0xeb, 0xfe]);
    exe.resize(512, 0);
    exe[60] = 64;
    let h = &mut exe[64..];
    h[..2].copy_from_slice(b"LE");
    // One code page and a zero-filled data object, one internal fixup.
    for (offset, n) in [
        (20, 1u32),
        (24, 1),
        (32, 2),
        (36, 4096),
        (40, 4096),
        (44, 12),
        (64, 160),
        (68, 2),
        (72, 208),
        (104, 212),
        (108, 220),
        (128, 512),
        (160, 4096),
        (164, 65536),
        (172, 1),
        (176, 1),
        (184, 4096),
        (188, 65536 + 4096),
        (196, 2),
        (216, 7),
    ] {
        h[offset..offset + 4].copy_from_slice(&n.to_le_bytes());
    }
    h[210] = 1;
    h[220..227].copy_from_slice(&[7, 0, 2, 0, 2, 0, 0]);
    exe.extend_from_slice(&[0xc7, 5, 0, 0, 0, 0, 0x12, 0x34, 0x56, 0x78, 0xeb, 0xfe]);
    exe
}

// A 32-bit code object, two small objects addressed by far pointers and
// a flat data object with the stack. Only the code has initialised bytes.
fn four_objects(code: &[u8], relocations: &[u8]) -> Vec<u8> {
    let mut exe = linear_image();
    exe.truncate(512);
    let h = &mut exe[64..];
    h[184..].fill(0);
    for (offset, value) in [
        (32, 4),
        (44, code.len()),
        (68, 4),
        (72, 256),
        (104, 260),
        (108, 268),
        (184, 64),
        (188, 0xd0000),
        (196, 2),
        (208, 65536),
        (212, 0xe0000),
        (220, 2),
        (232, 4096),
        (236, 0xf0000),
        (244, 2),
        (264, relocations.len()),
    ] {
        h[offset..offset + 4].copy_from_slice(&(value as u32).to_le_bytes());
    }
    h[258] = 1;
    h[268..268 + relocations.len()].copy_from_slice(relocations);
    exe.extend_from_slice(code);
    exe
}

#[test]
fn far_fixups_write_through_the_16_bit_alias() {
    let code = [
        0x66, 0xb8, 0, 0, 0x8e, 0xc0, // load ES from the selector fixup
        0x26, 0x67, 0xc6, 0x06, 0, 0, 0x5a, // byte ptr es:[disp16]
        0xeb, 0xfe,
    ];
    let mut records = [0x12, 0, 2, 0, 3, 5, 0, 10, 0, 3, 0x23, 1];
    let mut pc = Wide::load_le(files(four_objects(&code, &records))).expect("a four-object LE");
    assert_eq!(pc.run(1000, Some(13), &|| false), Ok(true));
    assert_eq!(pc.ram()[0x1e0123], 0x5a);
    for index in [0, 5] {
        records[4] = index;
        assert!(matches!(
            Wide::load_le(files(four_objects(&code, &records))),
            Err(Halt::Crashed)
        ));
    }
    records[4] = 3;
    records[2..4].copy_from_slice(&4095u16.to_le_bytes());
    assert!(matches!(
        Wide::load_le(files(four_objects(&code, &records))),
        Err(Halt::Crashed)
    ));
}

#[test]
fn dpmi_reuses_a_freed_block_below_another_allocation() {
    let mut code = Vec::new();
    let allocate = [
        0x31, 0xdb, 0xb9, 0, 0x10, 0, 0, 0xb8, 1, 5, 0, 0, 0xcd, 0x31,
    ];
    code.extend_from_slice(&allocate);
    code.extend_from_slice(&[0x56, 0x57]); // save handle in SI:DI
    code.extend_from_slice(&allocate);
    code.extend_from_slice(&[0x5f, 0x5e, 0xb8, 2, 5, 0, 0, 0xcd, 0x31]);
    code.extend_from_slice(&allocate);
    code.extend_from_slice(&[0x89, 0x0d, 0, 0, 0x1f, 0]); // store low half of address
    let mut pc = Wide::load_le(files(four_objects(&code, &[]))).expect("a DPMI memory probe");
    assert_eq!(pc.run(2000, Some(code.len() as u32), &|| false), Ok(true));
    assert_eq!(&pc.ram()[0x1f0000..0x1f0004], &0x1000u32.to_le_bytes());
    assert_eq!(pc.ram().len(), 0x1f3000);
}

#[test]
fn vbe_reports_only_the_advertised_packed_pixel_mode() {
    for (vbe, mode, status) in [(false, 1, 0x14f_u16), (true, 1, 0x4f), (true, 2, 0x14f)] {
        let code = [
            0x1e, 0x07, // push ds, pop es
            0xbf, 0, 0, 0x1f, 0, // edi = real-mode register frame
            0x66, 0xc7, 0x47, 34, 0, 0x20, // real-mode buffer 2000:0000
            0x66, 0xc7, 0x47, 24, mode, 1, // video mode in CX
            0x66, 0xc7, 0x47, 28, 1, 0x4f, 0xbb, 0x10, 0, 0, 0, 0xb8, 0, 3, 0, 0, 0xcd, 0x31,
        ];
        let mut pc = Wide::load_le(files(four_objects(&code, &[]))).expect("a DPMI video query");
        if vbe {
            pc.enable_vbe().expect("a protected-mode adapter");
        }
        assert_eq!(pc.run(2000, Some(code.len() as u32), &|| false), Ok(true));
        assert_eq!(&pc.ram()[0x1f001c..0x1f001e], &status.to_le_bytes());
        if status == 0x4f {
            assert_eq!(&pc.ram()[0x20012..0x20016], &[0x80, 2, 0xe0, 1]);
        }
    }
}

#[test]
fn virtua_requires_a_complete_application_state() {
    let exe = mz(&[0xeb, 0xfe]);
    assert!(matches!(
        Wide::load_virtua(files(exe.clone())),
        Err(Halt::Refused)
    ));
    let truncated = Arc::from([
        File {
            name: "VCHESS.XXX",
            data: exe.into(),
        },
        File {
            name: "VCHESS.RAM",
            data: vec![0; 4096].into(),
        },
    ]);
    assert!(matches!(Wide::load_virtua(truncated), Err(Halt::Refused)));
}

#[test]
fn x87_sine_clears_the_condition_code_set_by_examine() {
    let code = [
        0xd9, 0xe8, 0xd9, 0xe0, 0xd9, 0xe5, // examine -1
        0xdf, 0xe0, 0x66, 0xa3, 0, 0, 0x1f, 0, 0xd9, 0xfe, 0xdf, 0xe0, 0x66, 0xa3, 2, 0, 0x1f, 0,
    ];
    let mut pc = Wide::load_le(files(four_objects(&code, &[]))).expect("an x87 calculation");
    assert_eq!(pc.run(2000, Some(code.len() as u32), &|| false), Ok(true));
    assert_eq!(pc.ram()[0x1f0001] & 0x47, 6);
    assert_eq!(pc.ram()[0x1f0003] & 4, 0);
}

#[test]
fn x87_transcendentals_preserve_the_stack() {
    let code = [
        0xd9, 0xee, 0xd9, 0xfe, 0xd9, 0xff, 0xd9, 0xfa, // sqrt(cos(sin(0)))
        0xd9, 0xed, 0xd9, 0xe8, 0xd9, 0xf1, // ln(2) * log2(1)
        0xde, 0xc1, 0xdd, 0x1d, 0, 0, 0x1f, 0,
    ];
    let mut pc = Wide::load_le(files(four_objects(&code, &[]))).expect("an x87 calculation");
    assert_eq!(pc.run(2000, Some(code.len() as u32), &|| false), Ok(true));
    assert_eq!(&pc.ram()[0x1f0000..0x1f0008], &1f64.to_le_bytes());
}

#[test]
fn linear_executable_writes_through_relocated_data_pointer() {
    let mut pc = Wide::load_le(files(linear_image())).expect("two LE objects");
    assert_eq!(pc.run(2000, Some(10), &|| false), Ok(true));
    assert_eq!(&pc.ram()[0x111000..0x111004], &[0x12, 0x34, 0x56, 0x78]);
}

#[test]
fn rejects_truncated_pages_and_bad_fixups() {
    let mut short = linear_image();
    short.pop();
    assert!(matches!(Wide::load_le(files(short)), Err(Halt::Crashed)));
    let mut broken = linear_image();
    broken[64 + 224] = 3;
    assert!(matches!(Wide::load_le(files(broken)), Err(Halt::Crashed)));
    assert!(Wide::load_x32(files(image())).is_err());
}
