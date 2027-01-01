//! Check the values that the DOS game sees across calls into its virtual PC.
use super::{Wide, files, mz};

fn launcher(function: u8, child: &[u8]) -> Wide {
    let mut parent = vec![
        0xbb, 0x00, 0x10, 0xb4, 0x4a, 0xcd, 0x21, // keep 64 KiB
        0xba, 0x40, 1, 0xbb, 0x50, 1, // name and parameters
        0xb8, function, 0x4b, 0xcd, 0x21, 0xa3, 0, 3, 0xeb, 0xfe,
    ];
    parent.resize(0x40, 0);
    parent.extend(b"GAME.TSK\0");
    parent.resize(0x50, 0);
    parent.extend([0, 0, 0x70, 1, 0, 0x10]);
    parent.resize(0x70, 0);
    parent.extend([1, b'X', 13]);
    let mut set = files(parent).to_vec();
    set.push(super::File {
        name: "GAME.TSK",
        data: bytes::Bytes::copy_from_slice(child),
    });
    Wide::load_com(set.into()).expect("a launcher with one mounted child")
}

#[test]
fn exec_gives_a_com_child_its_own_psp_and_command_tail() {
    let mut pc = launcher(
        0,
        &[
            0xb4, 0x62, 0xcd, 0x21, 0x89, 0x1e, 0, 3, // current PSP
            0xa1, 0x80, 0, 0xa3, 2, 3, 0xeb, 0xfe,
        ],
    );
    assert_eq!(pc.run(4000, None, &|| false), Ok(false));
    assert_eq!(&pc.ram()[0x20310..0x20314], &[1, 0x20, 1, b'X']);
}

#[test]
fn load_only_returns_mz_stack_and_entry_to_the_launcher() {
    let mut pc = launcher(1, &mz(&[0xeb, 0xfe]));
    assert_eq!(pc.run(4000, None, &|| false), Ok(false));
    assert_eq!(
        &pc.ram()[0x1015e..0x10166],
        &[0xfe, 1, 0x11, 0x20, 0, 0, 0x11, 0x20]
    );
}

#[test]
fn exec_rejects_an_oversized_com_child() {
    let mut pc = launcher(0, &vec![0; 65536]);
    assert_eq!(pc.run(4000, None, &|| false), Err(super::Halt::Crashed));
}

#[test]
fn monochrome_retrace_toggles_and_a_disconnected_printer_times_out() {
    let mut pc = Wide::load(files(mz(&[
        0xba, 0xba, 3, 0xec, 0x88, 0xc3, 0xec, 0x30, 0xd8, 0xa2, 0, 3, 0x31, 0xd2, 0xb8, b'A', 1,
        0xcd, 0x17, 0xa3, 1, 3, 0xeb, 0xfe,
    ])))
    .expect("a peripheral probe");
    assert_eq!(pc.run(4000, None, &|| false), Ok(false));
    assert_eq!(&pc.ram()[0x10300..0x10303], &[9, b'A', 1]);
}

fn overlay_read(offset: u16, size: u16, first: u32, count: u16) -> Wide {
    let mut image = vec![
        0xba, 0x40, 1, 0xb4, 0x0f, 0xcd, 0x21, // open at DS:0140
        0xc7, 0x06, 0x4e, 1, // record size
    ];
    image.extend(size.to_le_bytes());
    image.push(0xba);
    image.extend(offset.to_le_bytes());
    image.extend([0xb4, 0x1a, 0xcd, 0x21, 0xb9]); // set DTA
    image.extend(count.to_le_bytes());
    image.extend([
        0xba, 0x40, 1, 0xb4, 0x27, 0xcd, 0x21, // read
        0xa2, 0, 3, 0x89, 0x0e, 1, 3, // save status and count
    ]);
    let end = image.len() as u32;
    image.resize(0x40, 0);
    image.extend(b"\0TEST    EXE");
    image.resize(0x61, 0);
    image.extend(first.to_le_bytes());
    image.resize(0x90, 0xaa);
    image.extend(b"abcdefghijklmnopqrs");
    let mut pc = Wide::load_com(files(image)).expect("the fixture fits in one COM segment");
    assert_eq!(pc.run(4000, Some(end), &|| false), Ok(true));
    pc
}

#[test]
fn dos_returns_the_original_segment_and_offset_of_the_transfer_area() {
    let exe = vec![
        0xba, 0x34, 0x12, 0xb4, 0x1a, 0xcd, 0x21, // DTA at DS:1234
        0xb4, 0x2f, 0xcd, 0x21, // read back ES:BX
        0x8c, 0x06, 0, 3, 0x89, 0x1e, 2, 3, // save segment and offset
    ];
    let end = exe.len() as u32;
    let mut pc = Wide::load_com(files(exe)).expect("the fixture fits in one COM segment");
    assert_eq!(pc.run(4000, Some(end), &|| false), Ok(true));
    assert_eq!(&pc.ram()[0x10300..0x10304], &[0, 0x10, 0x34, 0x12]);
}

#[test]
fn overlay_read_counts_records_and_pads_the_last_one() {
    let pc = overlay_read(0x180, 16, 9, 3);
    assert_eq!(&pc.ram()[0x10180..0x10193], b"abcdefghijklmnopqrs");
    assert_eq!(&pc.ram()[0x10193..0x101a0], &[0; 13]);
    assert_eq!(&pc.ram()[0x10300..0x10303], &[3, 2, 0]);
    assert_eq!(&pc.ram()[0x10160..0x10165], &[11, 11, 0, 0, 0]);
}

#[test]
fn overlay_read_keeps_large_record_numbers_to_three_bytes() {
    let pc = overlay_read(0x200, 64, 0xab00_0001, 1);
    assert_eq!(&pc.ram()[0x10201..0x1020c], b"TEST    EXE");
    assert_eq!(&pc.ram()[0x10300..0x10303], &[0, 1, 0]);
    assert_eq!(&pc.ram()[0x10160..0x10165], &[2, 2, 0, 0, 0xab]);
}

#[test]
fn overlay_read_stops_before_a_segment_wrap() {
    let pc = overlay_read(0xfff0, 16, 9, 2);
    assert_eq!(&pc.ram()[0x10300..0x10303], &[2, 0, 0]);
    assert_eq!(&pc.ram()[0x10161..0x10165], &[9, 0, 0, 0]);
}

#[test]
fn overlay_read_beyond_the_end_keeps_the_random_record() {
    let pc = overlay_read(0x200, 16, 0xffff_ffff, 1);
    assert_eq!(&pc.ram()[0x10300..0x10303], &[1, 0, 0]);
    assert_eq!(&pc.ram()[0x10161..0x10165], &[0xff; 4]);
}

fn resident(body: &[u8]) -> Wide {
    let mut program = body.to_vec();
    program.extend_from_slice(&[0xeb, 0xfe]);
    let mut pc = Wide::load_resident(files(mz(&program))).expect("a resident executable");
    assert_eq!(pc.run(4000, Some(body.len() as u32), &|| false), Ok(true));
    pc
}

#[test]
fn dos_console_read_with_echo_waits_and_consumes_one_byte() {
    let exe = mz(&[
        0xb4, 1, 0xcd, 0x21, 0xa2, 0, 6, // read and store the colour
        0xb4, 1, 0xcd, 0x21, 0xa2, 1, 6, // read and store the level
        0xeb, 0xfe,
    ]);
    let mut pc = Wide::load(files(exe)).expect("a real-mode executable");
    let run = |pc: &mut Wide| pc.run(8_000, Some(14), &|| false);
    assert_eq!(run(&mut pc), Ok(false));
    pc.text(b"W");
    assert_eq!(run(&mut pc), Ok(false));
    pc.text(b"1");
    assert_eq!(run(&mut pc), Ok(true));
    assert_eq!(&pc.ram()[0x10600..0x10602], b"W1");
    assert!(!pc.input_pending());
}

#[test]
fn the_volume_parameters_match_the_sector_read_and_only_drive_c_is_present() {
    let pc = resident(&[
        0xba, 0, 3, 0xbb, 3, 0, 0xb9, 0x60, 8, 0xb8, 0x0d, 0x44, 0xcd, 0x21, // drive C
        0xbb, 0, 4, 0xb9, 1, 0, 0x31, 0xd2, 0xb0, 2, 0xcd, 0x25, // sector zero
        0x0f, 0x92, 0x06, 0, 6, 0x9d, // save carry then discard the extra flags word
        0xb0, 1, 0xcd, 0x25, 0x0f, 0x92, 0x06, 1, 6, 0x9d, // drive B
        0xbb, 2, 0, 0xb9, 0x60, 8, 0xb8, 0x0d, 0x44, 0xcd, 0x21, 0xa3, 2, 6,
    ]);
    let ram = pc.ram();
    assert_eq!(&ram[0x10307..0x10320], &ram[0x1040b..0x10424]);
    assert_eq!(&ram[0x1040b..0x1040e], &[0, 2, 4]);
    assert_eq!(&ram[0x105fe..0x10604], &[0x55, 0xaa, 0, 1, 15, 0]);
}

#[test]
fn directory_search_and_attributes_agree_on_the_mounted_file() {
    let mut code = vec![
        0xba, 0x80, 1, 0xb4, 0x11, 0xcd, 0x21, 0xa2, 0, 3, // FCB search
        0xc6, 0x06, 0x88, 1, b'Z', 0xb4, 0x11, 0xcd, 0x21, 0xa2, 1, 3, // missing
        0xba, 0xa0, 1, 0xb8, 0, 0x43, 0xcd, 0x21, 0x89, 0x0e, 2, 3, // attributes
        0x89, 0xd6, 0xbf, 0x10, 3, 0xb4, 0x60, 0xcd, 0x21, // path
        0xba, 0xa1, 1, 0xb8, 0, 0x43, 0xcd, 0x21, 0xa3, 4, 3, // missing
        0xb8, 0, 0x57, 0xcd, 0x21, 0x89, 0x16, 6, 3, // file date
        0xb4, 0x52, 0xcd, 0x21, 0x89, 0x1e, 8, 3, // list of lists
        0xeb, 0xfe,
    ];
    let end = code.len() - 2;
    code.resize(0x88, 0);
    code.extend_from_slice(b"test    exe");
    code.resize(0xa0, 0);
    code.extend_from_slice(b"TEST.EXE\0");
    let exe = mz(&code);
    let len = exe.len();
    let mut pc = Wide::load_resident(files(exe)).expect("a program and an FCB");
    assert_eq!(pc.run(4000, Some(end as u32), &|| false), Ok(true));
    let ram = pc.ram();
    assert_eq!(&ram[0x10300..0x10306], &[0, 0xff, 32, 0, 2, 0]);
    assert_eq!(&ram[0x10310..0x10319], b"TEST.EXE\0");
    assert_eq!(&ram[0x100a0..0x100a2], &ram[0x10306..0x10308]);
    assert_eq!(&ram[0x100a4..0x100a8], &(len as u32).to_le_bytes());
    assert_eq!(&ram[0x10308..0x1030a], &[0x20, 0]);
    assert_eq!(&ram[0x74c..0x754], b"NUL     ");
}

#[test]
fn mouse_coordinates_and_button_state_survive_a_guest_poll() {
    let code = [
        0xbf, 0, 3, 0x31, 0xc0, 0xcd, 0x33, 0xab, 0x93, 0xab, // presence and buttons
        0xb8, 3, 0, 0xcd, 0x33, 0x93, 0xab, 0x91, 0xab, 0x92, 0xab, // state
        0xb8, 4, 0, 0xb9, 8, 0, 0xba, 12, 0, 0xcd, 0x33, // position the pointer
        0xb8, 3, 0, 0xcd, 0x33, 0x91, 0xab, 0x92, 0xab, 0xb8, 12, 0, 0xb9, 7, 0, 0xba, 64, 0, 0xcd,
        0x33, // install event handler
        0xb8, 20, 0, 0x31, 0xc9, 0xcd, 0x33, 0x91, 0xab, 0x92, 0xab, // exchange
        0xeb, 0xfe,
    ];
    let mut pc = Wide::load(files(mz(&code))).expect("a mouse poller");
    pc.pointer(301, 179, true);
    assert_eq!(
        pc.run(4000, Some((code.len() - 2) as u32), &|| false),
        Ok(true)
    );
    let expected = [0xffff_u16, 2, 1, 301, 179, 8, 12, 7, 64].map(u16::to_le_bytes);
    assert_eq!(&pc.ram()[0x10300..0x10312], expected.as_flattened());
}
