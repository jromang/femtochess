use super::{HZ, Halt, Model, Square, Wide};

pub(super) const GRANDMASTER_POLL: u32 = 0x19e22;
pub(super) const MCP8_KEY: u32 = 0x50377;

const MCP8_STACK: u16 = 0xd41c;

pub(super) fn start_mcp(
    pc: &mut Wide,
    model: Model,
    poll: u32,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    use crate::cpu::i86::pc::wide::DosDate;
    // The installed launchers for 7 and 8 set the DOS date before running
    // the executable. Only the guest clock changes.
    let stack = match model {
        Model::MChess6 => 0xc90c,
        Model::MChess7 => {
            pc.date = DosDate {
                year: 2004,
                month: 2,
                day: 14,
                weekday: 6,
            };
            0xd3cc
        }
        Model::MChess8 => {
            pc.date = DosDate {
                year: 2005,
                month: 3,
                day: 2,
                weekday: 3,
            };
            MCP8_STACK
        }
        _ => return Err(Halt::Refused),
    };
    if model == Model::MChess8 {
        super::reach(pc, poll, stop)?;
    } else {
        // Versions 6 and 7 empty the keyboard buffer after the first poll
        // while drawing the title screen.
        pc.run(10 * HZ, None, stop)?;
    }
    pc.text(b"\r");
    mcp_prompt(pc, poll, stack, stop)
}

pub(in super::super) fn mcp8_depth(
    pc: &mut Wide,
    depth: u8,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    // F1 opens the menus. Select fixed depth, then disable both books.
    for scan in [0x3b, 0x4d, 0x4d, 0x50, 0x50, 0x50] {
        pc.key(scan, 0, stop)?;
    }
    pc.text(b"\r");
    match depth {
        2 => {
            // The editor needs the Backspace scan code to erase the suggested four.
            pc.key(0x0e, 8, stop)?;
            pc.text(b"2");
        }
        4 => {}
        _ => return Err(Halt::Refused),
    }
    pc.text(b"\rku");
    mcp_prompt(pc, MCP8_KEY, MCP8_STACK, stop)
}

fn mcp_prompt(pc: &mut Wide, poll: u32, stack: u16, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    let end = pc.cycles().saturating_add(12 * HZ);
    while pc.cycles() < end && pc.run(end - pc.cycles(), Some(poll), stop)? {
        // The title and modal dialogues share the BIOS keyboard wrapper.
        if pc.stack_pointer() == stack && !pc.input_pending() {
            return Ok(());
        }
    }
    Err(Halt::Refused)
}

pub(super) fn start_cm3000(pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    // CM.EXE loads its own overlays. Its keyboard handler is installed
    // during the VGA initialisation, before the first game is ready.
    pc.run(14 * HZ, None, stop)?;
    pc.key(0x1c, 13, stop)?;
    pc.run(5 * HZ, None, stop)?;
    Ok(())
}

pub(super) fn grandmaster_prompt(pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    // A modal prompt can follow the score redraw. Its keyboard loop
    // consumes the player's coordinates unless acknowledged separately.
    pc.run(HZ / 3, None, stop)?;
    if pc.run(HZ / 10, Some(GRANDMASTER_POLL), stop)? && pc.stack_pointer() == 0x94a0 {
        pc.text(b"\r");
        pc.run(2 * HZ, None, stop)?;
    }
    Ok(())
}

pub(super) fn champion_busy(
    pc: &mut Wide,
    end: u64,
    stop: &dyn Fn() -> bool,
) -> Result<bool, Halt> {
    // The opening banner polls so frequently that stopping on every poll
    // starves the BIOS timer. Pondering uses a different stack frame.
    if pc.input_pending() || pc.stack_pointer() == 0xd2a8 {
        pc.run((HZ / 10).min(end.saturating_sub(pc.cycles())), None, stop)?;
        return Ok(true);
    }
    Ok(false)
}

fn champion(pc: &Wide, sq: Square) -> Option<i8> {
    let code = *pc.ram().get(0x40a40 + usize::from(sq.flip_vertical()))?;
    // The piece codes follow the four occupied ranks, from Black's
    // back rank to White's. Both pawn ranks lie in the middle.
    let role = match code {
        0 | 24 => 4,
        1 | 25 => 2,
        2 | 26 => 3,
        3 | 27 => 5,
        4 | 28 => 6,
        8 | 16 => 1,
        _ => return None,
    };
    Some(if code < 16 { -role } else { role })
}

fn grandmaster(pc: &Wide, sq: Square) -> Option<i8> {
    let offset = 32 * usize::from(sq.rank()) + 2 * usize::from(sq.file());
    let code = *pc.ram().get(0x4dea6 + offset)? as i8;
    match code {
        0x11..=0x16 => Some(code - 16),
        9..=14 => Some(8 - code),
        _ => None,
    }
}

fn genius2(pc: &Wide, sq: Square) -> Option<i8> {
    let code = *pc.ram().get(0x12868 + usize::from(sq.flip_vertical()))?;
    // The high bit records castling rights on the original king and rooks.
    let role = match code & 63 {
        4 => 1,
        8 => 6,
        12 => 2,
        20 => 3,
        24 => 4,
        28 => 5,
        _ => return None,
    };
    Some(if code & 64 == 0 { role } else { -role })
}

pub(super) fn start_chess_player(
    pc: &mut Wide,
    poll: u32,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    use super::reach;
    reach(pc, 0x118e1, stop)?;
    pc.key(0x3b, 0, stop)?; // F1 selects the English resources.
    pc.run(10 * HZ, None, stop)?;
    reach(pc, poll, stop)?;
    pc.text(b"\r");
    pc.run(3 * HZ, None, stop)?;
    reach(pc, poll, stop)?;
    // Alt-D, Up, Enter selects the same 2D EGA board as the reference PC.
    pc.key(0x20, 0, stop)?;
    pc.run(HZ, None, stop)?;
    pc.key(0x48, 0, stop)?;
    pc.text(b"\r");
    pc.run(8 * HZ, None, stop)?;
    reach(pc, poll, stop)?;
    // Disable pondering and sliding pieces before the first move.
    for key in [0x12, 0x21] {
        pc.key(key, 0, stop)?;
        pc.run(HZ, None, stop)?;
        reach(pc, poll, stop)?;
    }
    Ok(())
}

fn chess_player(pc: &Wide, sq: Square) -> Option<i8> {
    let offset = 16 * (7 - usize::from(sq.rank())) + usize::from(sq.file());
    let code = *pc.ram().get(0x4d172 + offset)?;
    // Bit 6 records whether a piece has moved.
    let role = match code & 63 {
        1 => 1,
        2 => 6,
        3 => 2,
        4 => 3,
        5 => 4,
        6 => 5,
        _ => return None,
    };
    Some(if code & 128 == 0 { role } else { -role })
}

fn chessmaster(pc: &Wide, sq: Square, model: Model) -> Option<i8> {
    let base = match model {
        Model::Chessmaster3000 => 0x5c5a4,
        Model::Chessmaster2000 => 0x2baee,
        Model::Chessmaster => 0x5b7d2,
        _ => return None,
    };
    let offset = 16 * (7 - usize::from(sq.rank())) + usize::from(sq.file());
    let code = *pc.ram().get(base + offset)?;
    match code {
        0x10..=0x15 => Some(0x16 - code as i8),
        0x20..=0x25 => Some(code as i8 - 0x26),
        _ => None,
    }
}

// The board holds piece indices. Promotion changes the role in the piece table.
fn sargon(pc: &Wide, sq: Square, model: Model) -> Option<i8> {
    let (board, roles, shift) = match model {
        Model::Sargon3 => (0x10b80, 0x10220, 1),
        Model::Sargon4 => (0x3d360, 0x3d340, 2),
        _ => return None,
    };
    let offset = usize::from(sq.rank()) * 16 + usize::from(sq.file());
    let index = *pc.ram().get(board + offset)?;
    if index >= 32 {
        return None;
    }
    let role = match pc.ram().get(roles + usize::from(index))? >> shift {
        0 => 1,
        1 => 2,
        5 => 3,
        4 => 4,
        3 => 5,
        2 => 6,
        _ => return None,
    };
    Some(if index < 16 { role } else { -role })
}

fn rex(pc: &Wide, sq: Square) -> Option<i8> {
    let code = *pc
        .ram()
        .get(0x3e450 + 32 * (7 - usize::from(sq.rank())) + 2 * usize::from(sq.file()))?;
    let role = match code & 0x0f {
        1 => 1,
        2 => 2,
        3 => 6,
        4 => 3,
        8 => 4,
        12 => 5,
        _ => return None,
    };
    Some(if code & 0x20 != 0 { role } else { -role })
}

pub(super) fn real_piece_code(pc: &Wide, model: Model, sq: Square) -> Option<i8> {
    Some(match model {
        Model::Genius2 => return genius2(pc, sq),
        Model::Rex => return rex(pc, sq),
        Model::Champion => return champion(pc, sq),
        Model::Grandmaster => return grandmaster(pc, sq),
        Model::ChessPlayer => return chess_player(pc, sq),
        Model::Chessmaster | Model::Chessmaster2000 | Model::Chessmaster3000 => {
            return chessmaster(pc, sq, model);
        }
        Model::Sargon3 | Model::Sargon4 => return sargon(pc, sq, model),
        Model::Sargon5 => {
            let c = *pc.ram().get(0x24506 + usize::from(sq.flip_vertical()))?;
            let role = [1, 4, 3, 2, 6, 5][usize::from(c % 6)];
            match c {
                0..=5 => role,
                6..=11 => -role,
                _ => return None,
            }
        }
        Model::Kallisto => {
            let c = *pc.ram().get(0x44460 + 2 * usize::from(sq))? as i8;
            match c {
                1..=6 => 7 - c,
                7..=12 => c - 13,
                _ => return None,
            }
        }
        Model::Fritz3 => {
            let c = *pc
                .ram()
                .get(0x47de8 + 8 * usize::from(sq.file()) + usize::from(sq.rank()))?;
            let role = match c & 7 {
                1 => 6,
                2 => 5,
                3 => 2,
                4 => 3,
                5 => 4,
                6 => 1,
                _ => return None,
            };
            if c & 8 == 0 { role } else { -role }
        }
        Model::Fritz => {
            let c = *pc.ram().get(0x63840 + usize::from(sq))?;
            // Rooks and kings have separate codes after losing castling rights.
            let role = match c & 15 {
                0 => 1,
                2 => 2,
                4 => 3,
                6 | 8 => 4,
                10 => 5,
                12 | 14 => 6,
                _ => return None,
            };
            match c & 0x30 {
                0x10 => role,
                0x20 => -role,
                _ => return None,
            }
        }
        Model::Trainer | Model::Genius | Model::Genius3 | Model::Genius4 | Model::Genius5 => {
            let base = match model {
                Model::Trainer => 0x17f12,
                Model::Genius3 => 0x19d53,
                Model::Genius4 => 0x19c23,
                Model::Genius5 => 0x19e6c,
                _ => 0x180ec,
            };
            *pc.ram().get(base + usize::from(sq.flip_vertical()))? as i8
        }
        model if model.wide_hiarcs() => {
            let base = match model {
                Model::Hiarcs2 => 0x4054d,
                Model::Hiarcs3 => 0x4d44d,
                Model::Hiarcs4 => 0x4c875,
                Model::Hiarcs6 => 0x54b6b,
                _ => 0x534df,
            };
            let at = base + 16 * usize::from(sq);
            let c = *pc.ram().get(at)? as i8;
            if *pc.ram().get(at + 1)? == 0 {
                c
            } else {
                c.wrapping_neg()
            }
        }
        Model::Isi => {
            let c = *pc.ram().get(0x76ec0 + usize::from(sq))?;
            let role = (c / 2) as i8;
            if c & 1 == 0 { role } else { -role }
        }
        _ => return None,
    })
}
