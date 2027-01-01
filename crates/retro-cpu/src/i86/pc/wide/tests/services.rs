//! Check the values that the DOS game sees across calls into its virtual PC.
use super::{Wide, files, mz};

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
