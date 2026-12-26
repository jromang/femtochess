use super::*;

const LAYOUT: Layout = Layout {
    header: Header::Jump,
    stride: 2,
    pc: Some(Reg::RA),
    scratch: Reg::new(8),
    dispatch: 0,
    exit: 1,
};

/// The first of 33 places of the guest is at the end, the last one at an instruction, and the
/// others are where the code goes to an entry through the table.
fn first() -> Code {
    let mut code = Code::with_capacity(33, 4).expect("room");
    code.ret();
    code.ret();
    code.li(Reg::new(5), 1);
    // Not the start of a jump: nothing may move it or go to it.
    code.push(Inst::Auipc {
        rd: Reg::new(5),
        value: crate::Upper::ZERO,
    });
    for index in 1..32 {
        code.set_entry(index, Some(0));
    }
    code.set_entry(0, Some(1));
    code.set_entry(32, Some(2));
    code
}

#[test]
fn only_the_selected_entries_change_and_the_others_stay_in_the_first_translation() {
    let code = first();
    let cold = [0x4800_0000; 33];
    // The entry at the end of the text goes on into what cannot be moved.
    assert_eq!(
        LAYOUT.second(&code, &cold, &[64], 4).map(|hot| hot.words),
        Err(Error::Destination(3))
    );
    assert!(LAYOUT.second(&code, &cold, &[0], 0).is_err());
    assert_eq!(
        LAYOUT.second(&code, &cold, &[128], 4).map(|hot| hot.words),
        Err(Error::NothingSelected)
    );
    let hot = LAYOUT.second(&code, &cold, &[0], 4).expect("a copy");
    assert_eq!(hot.labels().count(), 31);
    let size = u32::try_from(size_of_val(hot.words())).expect("small");
    assert!(hot.labels().all(|(_, offset)| offset < size));

    let mut entry = LAYOUT.entry(&code, &cold).expect("a prologue");
    let table = entry.table.clone();
    hot.install(&mut entry, 0x4800_0000, Some(0x4000_0000))
        .expect("installed");
    let address = |index: usize| {
        let entry = entry.words()[table.start + index];
        entry.wrapping_add(0x4800_0004)
    };
    for (index, offset) in hot.labels() {
        assert_eq!(address(index), 0x4000_0000 + offset);
    }
    assert_eq!((address(0), address(32)), (cold[0], cold[32]));
}

#[test]
fn a_translation_without_memory_of_its_own_ends_the_image() {
    let (code, cold) = (first(), [0x4800_0000; 33]);
    let hot = LAYOUT.second(&code, &cold, &[0], 4).expect("a copy");
    let mut entry = LAYOUT.entry(&code, &cold).expect("a prologue");
    let before = entry.words().len();
    hot.install(&mut entry, 0x4900_0000, None).expect("room");
    assert_eq!(&entry.words()[before..], hot.words());
}
