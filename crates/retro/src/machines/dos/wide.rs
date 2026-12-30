use super::{
    Arc, Chess, Color, File, FollowError, HZ, Halt, Machine, Model, Move, Piece, Position, Role,
    Square, State, Wide, board_reply,
};
// DOS direct console input in Genius. The search polls here too.
const GENIUS_KEY: u32 = 0xf808;
const HIARCS_KEY: u32 = 0x268cd;
const ISI_KEY: u32 = 0x34106;
const FRITZ_MOUSE: u32 = 0x6d74;
const SOCRATES_KEY: u32 = 0x1f8ef;
// After copying the position, before playing the predicted opponent move.
const SOCRATES_BOARD: u32 = 0x98ad;
const KALLISTO_POLL: u32 = 0x24579;
const COMET_KEY: u32 = 0x34b88;
const WCHESS_KEY: u32 = 0x1662a;
const NIMZO_KEY: u32 = 0x809af;
const ZEUS_KEY: u32 = 0x4bc6c;
const TIGER_KEY: u32 = 0x3a3e8;
const MCHESS_KEY: u32 = 0x36419;
const REBEL_KEY: u32 = 0xb0646;
pub(super) fn goal(model: Model) -> Option<u32> {
    Some(match model {
        Model::MChess => MCHESS_KEY,
        Model::Rebel => REBEL_KEY,
        Model::Tiger => TIGER_KEY,
        Model::Nimzo => NIMZO_KEY,
        Model::Zeus => ZEUS_KEY,
        Model::WChess => WCHESS_KEY,
        Model::Comet => COMET_KEY,
        Model::Kallisto => KALLISTO_POLL,
        Model::Socrates => SOCRATES_BOARD,
        Model::Fritz => FRITZ_MOUSE,
        Model::Isi => ISI_KEY,
        Model::Hiarcs7 => HIARCS_KEY,
        Model::Genius => GENIUS_KEY,
        _ => return None,
    })
}
pub(super) fn nimzo_go(pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    // The cursor starts in the centre of the screen. Click Ziehe!
    for down in [false, true] {
        pc.mouse_event(114, 90, down, stop)?;
        pc.run(HZ * 3 / 5, None, stop)?;
    }
    pc.mouse_event(114, 90, false, stop)
}
pub(super) fn command(pc: &mut Wide, keys: &[u8], stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    for &b in keys {
        let scan = b"\0\x1b1234567890-=\x08\tqwertyuiop[]\r\0asdfghjkl;'\x60\0\\zxcvbnm"
            .iter()
            .position(|v| *v == b)
            .ok_or(Halt::Refused)?;
        pc.key(scan as u8, b, stop)?;
    }
    Ok(())
}
pub(super) fn click(pc: &mut Wide, sq: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    let x = 36 + 40 * u16::from(sq.file());
    let y = 340 - 40 * u16::from(sq.rank());
    pc.pointer(x, y, true);
    reach(pc, 0x6e6a, stop)?;
    pc.pointer(x, y, false);
    reach(pc, 0x6e83, stop)
}
fn reach(pc: &mut Wide, goal: u32, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    if pc.run(HZ * 12, Some(goal), stop)? {
        Ok(())
    } else {
        Err(Halt::Refused)
    }
}
fn menu(pc: &mut Wide, right: u8, down: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    pc.key(0x38, 0, stop)?;
    pc.run(HZ / 2, None, stop)?;
    for _ in 0..right {
        pc.key(0x4d, 0, stop)?;
    }
    for _ in 0..down {
        pc.key(0x50, 0, stop)?;
    }
    pc.key(0x1c, 13, stop)
}
pub(super) fn swap(pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    // GAME > Swap Sides leaves the clock paused. Start it with GAME > Play.
    menu(pc, 4, 2, stop)?;
    pc.run(HZ, None, stop)?;
    menu(pc, 4, 1, stop)
}
impl Machine {
    pub(super) fn wide(&mut self) -> Result<&mut Wide, Halt> {
        if let State::Wide(pc) = &mut self.state {
            Ok(pc)
        } else {
            Err(Halt::Refused)
        }
    }
}
fn rebel_boot(pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    pc.command_tail(b" W6")?;
    pc.run(HZ * 40, None, stop)?;
    pc.key(0x39, 32, stop)?;
    pc.run(HZ * 12, None, stop)?;
    pc.key(0x39, 32, stop)?;
    pc.run(HZ * 48, None, stop)?;
    // F2 > fixed time > two seconds per move.
    for (scan, ascii, seconds) in [(0x3c, 0, 5), (0x50, 0, 4), (0x4d, 0, 5), (0x1c, 13, 8)] {
        pc.key(scan, ascii, stop)?;
        pc.run(HZ * seconds, None, stop)?;
    }
    Ok(())
}
pub(super) fn rebel_move(pc: &mut Wide, keys: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    // Rebel flushes the type-ahead buffer after each character.
    for key in keys.bytes() {
        command(pc, &[key], stop)?;
        pc.run(HZ / 2, None, stop)?;
    }
    Ok(())
}
pub(super) fn boot(
    files: Arc<[File]>,
    model: Model,
    stop: &dyn Fn() -> bool,
) -> Result<Box<Wide>, Halt> {
    let mut pc = Box::new(match model {
        Model::Socrates | Model::Comet | Model::WChess | Model::Nimzo | Model::Zeus => {
            Wide::load_le(files)?
        }
        Model::MChess => Wide::load_resident(files)?,
        Model::Rebel => Wide::load_x32(files)?,
        _ => Wide::load(files)?,
    });
    match model {
        Model::Rebel => rebel_boot(&mut pc, stop)?,
        Model::MChess => {
            pc.run(15 * HZ, None, stop)?;
            pc.text(b"1");
            pc.run(4 * HZ, None, stop)?;
        }
        Model::Tiger => {
            pc.run(HZ * 18, None, stop)?;
            pc.key(0x1c, 13, stop)?;
            pc.run(HZ * 47 / 2, None, stop)?;
            reach(&mut pc, TIGER_KEY, stop)?;
        }
        Model::Nimzo => {
            pc.run(HZ * 73 / 2, None, stop)?;
            reach(&mut pc, NIMZO_KEY, stop)?;
        }
        Model::Zeus => {
            pc.run(HZ * 15, None, stop)?;
            pc.text(b"\r");
            pc.run(HZ * 45, None, stop)?;
            reach(&mut pc, ZEUS_KEY, stop)?;
        }
        Model::WChess => {
            pc.command_tail(b" -h1048576")?;
            pc.run(HZ * 11, None, stop)?;
            pc.text(b"\r");
            reach(&mut pc, WCHESS_KEY, stop)?;
        }
        Model::Comet => {
            if !pc.run(65 * HZ, Some(COMET_KEY), stop)? {
                return Err(Halt::Refused);
            }
            pc.key(0x19, 0, stop)?; // Alt-P disables pondering.
            pc.run(HZ * 9 / 2, None, stop)?;
            command(&mut pc, b"depth\r2\r", stop)?;
            pc.run(HZ * 17 / 2, None, stop)?;
            reach(&mut pc, COMET_KEY, stop)?;
        }
        Model::Kallisto => {
            pc.command_tail(b" N")?;
            pc.run(6 * HZ, None, stop)?;
            reach(&mut pc, 0x19f6b, stop)?;
        }
        Model::Socrates => {
            pc.run(6 * HZ, None, stop)?;
            reach(&mut pc, SOCRATES_KEY, stop)?;
        }
        Model::Fritz => {
            pc.command_tail(b" /X")?;
            pc.run(3 * HZ, None, stop)?;
            pc.pointer(196, 220, true);
            pc.run(HZ / 4, None, stop)?;
            pc.pointer(196, 220, false);
            pc.run(HZ * 3 / 10, None, stop)?;
        }
        Model::Genius => {
            reach(&mut pc, GENIUS_KEY, stop)?;
            pc.text(b"\r");
            reach(&mut pc, GENIUS_KEY, stop)?;
        }
        Model::Hiarcs7 => {
            pc.command_tail(b" -s")?;
            reach(&mut pc, HIARCS_KEY, stop)?;
            pc.run(HZ, None, stop)?;
            menu(&mut pc, 5, 1, stop)?; // LEVEL > Instant
            pc.run(HZ, None, stop)?;
            reach(&mut pc, HIARCS_KEY, stop)?;
        }
        Model::Isi => {
            // Keyboard checks during screen setup discard pending keys.
            pc.run(6 * HZ, None, stop)?;
            reach(&mut pc, ISI_KEY, stop)?;
        }
        _ => return Err(Halt::Refused),
    }
    pc.compact();
    Ok(pc)
}
fn socrates(pc: &Wide, base: usize, sq: Square) -> Option<Piece> {
    let c = *pc
        .ram()
        .get(base + 4 * usize::from(sq) + 32 * usize::from(sq.rank()))?;
    let role = match c & 7 {
        1 => Role::Pawn,
        2 => Role::Knight,
        3 => Role::Bishop,
        4 => Role::Rook,
        5 => Role::Queen,
        6 => Role::King,
        _ => return None,
    };
    Some(role.of(match c >> 3 {
        2 => Color::White,
        1 => Color::Black,
        _ => return None,
    }))
}
fn piece(pc: &Wide, model: Model, sq: Square) -> Option<Piece> {
    let code = match model {
        Model::Rebel => {
            let c = *pc
                .ram()
                .get(0x5f9c49 + 10 * usize::from(sq.file()) + usize::from(sq.rank()))?
                as i8;
            match c {
                2..=7 => c - 1,
                8..=13 => 7 - c,
                _ => return None,
            }
        }
        Model::MChess => {
            let i = usize::from(sq);
            let c = *pc.ram().get(0x5af73 + i + 2 * (i / 8))? as i8;
            match c {
                1..=6 => c,
                8..=13 => 7 - c,
                _ => return None,
            }
        }
        Model::Tiger => {
            let c = *pc
                .ram()
                .get(0x3dfeb + 16 * usize::from(sq.file()) + usize::from(sq.rank()))?;
            let role = (c >> 2).trailing_zeros() as i8 + 1;
            match c & 3 {
                1 => role,
                2 => -role,
                _ => return None,
            }
        }
        Model::Nimzo => {
            let c = *pc.ram().get(0x208db8 + 8 * usize::from(sq))?;
            let role = match c & 63 {
                1 => 6,
                2 => 5,
                4 => 4,
                8 => 3,
                16 => 2,
                32 => 1,
                _ => return None,
            };
            if c & 128 == 0 { role } else { -role }
        }
        Model::Zeus => {
            let at = 0x1c3e60 + 2 * usize::from(sq);
            let c = *pc.ram().get(at)?;
            if c == 16 {
                return None;
            }
            let role = match *pc.ram().get(at + 1)? {
                0 => 1,
                1 if c & 0xfe == 102 => 2,
                1 => 3,
                2 => 4,
                4 => 5,
                5 => 6,
                _ => return None,
            };
            if c & 1 == 0 { role } else { -role }
        }
        Model::WChess => {
            let i = usize::from(sq.flip_vertical());
            let c = *pc.ram().get(0x1358a0 + i + 8 * (i / 8))?;
            let role = (c & 15) as i8 + 1;
            match c >> 4 {
                1 => role,
                2 => -role,
                _ => return None,
            }
        }
        Model::Comet => {
            let i = 2 * usize::from(sq);
            let c = *pc.ram().get(0x15f1b4 + i)? as i8;
            match *pc.ram().get(0x16f234 + i)? {
                0 => c,
                1 => c.wrapping_neg(),
                _ => return None,
            }
        }
        Model::Socrates => return socrates(pc, 0x369f80, sq),
        _ => real_piece_code(pc, model, sq)?,
    };
    signed_piece(code)
}
fn real_piece_code(pc: &Wide, model: Model, sq: Square) -> Option<i8> {
    Some(match model {
        Model::Kallisto => {
            let c = *pc.ram().get(0x44460 + 2 * usize::from(sq))? as i8;
            match c {
                1..=6 => 7 - c,
                7..=12 => c - 13,
                _ => return None,
            }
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
        Model::Genius => *pc.ram().get(0x180ec + usize::from(sq.flip_vertical()))? as i8,
        Model::Hiarcs7 => {
            let at = 0x534df + 16 * usize::from(sq);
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
fn signed_piece(code: i8) -> Option<Piece> {
    let role = match code.unsigned_abs() {
        1 => Role::Pawn,
        2 => Role::Knight,
        3 => Role::Bishop,
        4 => Role::Rook,
        5 => Role::Queen,
        6 => Role::King,
        _ => return None,
    };
    Some(role.of(Color::from_white(code > 0)))
}
pub(super) fn reply(
    pc: &mut Wide,
    model: Model,
    position: &Chess,
    budget: u64,
    stop: &dyn Fn() -> bool,
) -> Result<Move, FollowError> {
    let end = pc.cycles().saturating_add(budget.min(HZ * 120));
    let goal = goal(model).ok_or(Halt::Refused)?;
    let mut forced = false;
    while pc.cycles() < end {
        let left = end.saturating_sub(pc.cycles());
        if !pc.run(
            left.min(if model == Model::Fritz {
                20 * HZ
            } else {
                5 * HZ
            }),
            Some(goal),
            stop,
        )? {
            if (model == Model::Kallisto || model == Model::MChess && !pc.input_pending())
                && let Ok(m) = board_reply(position, |sq| piece(pc, model, sq))
            {
                return Ok(m);
            }
            if matches!(model, Model::Hiarcs7 | Model::Socrates | Model::Tiger) {
                // The result dialogue takes the place of the command loop on mate.
                if let Ok(m) = board_reply(position, |sq| {
                    if model == Model::Socrates {
                        socrates(pc, 0x36a380, sq)
                    } else {
                        piece(pc, model, sq)
                    }
                }) {
                    let mut after = position.clone();
                    after.play_unchecked(m);
                    if after.is_game_over() {
                        return Ok(m);
                    }
                }
            }
            if model == Model::Socrates && !forced && pc.cycles() < end {
                pc.key(0x32, 0, stop)?; // Alt-M, move now.
                forced = true;
            }
            if model == Model::Fritz && !forced && pc.cycles() < end {
                pc.key(0x39, 32, stop)?;
                forced = true;
            }
            continue;
        }
        if (model == Model::Rebel && (pc.input_pending() || pc.stack_pointer() != 0xed44))
            || (model == Model::Isi && pc.stack_pointer() != 0x2ece)
        {
            continue;
        }
        if model == Model::Tiger
            && (!matches!(pc.stack_pointer(), 0xfd6a | 0xfd30) || pc.input_pending())
        {
            if !pc.input_pending()
                && let Ok(m) = board_reply(position, |sq| piece(pc, model, sq))
            {
                let mut after = position.clone();
                after.play_unchecked(m);
                if after.is_game_over() {
                    return Ok(m);
                }
                // A forced mate opens a separate announcement before the next prompt.
                if after.is_check() {
                    pc.run(8 * HZ, None, stop)?;
                    pc.key(0x1c, 13, stop)?;
                    continue;
                }
            }
            continue;
        }
        if matches!(model, Model::WChess | Model::Nimzo | Model::Zeus) && pc.input_pending() {
            continue;
        }
        if model == Model::Comet && (pc.input_pending() || pc.stack_pointer() != 0x4b80) {
            continue;
        }
        if matches!(
            model,
            Model::Genius | Model::Socrates | Model::Kallisto | Model::MChess
        ) && pc.input_pending()
        {
            continue;
        }
        if let Ok(m) = board_reply(position, |sq| piece(pc, model, sq)) {
            return Ok(m);
        }
        if model == Model::Socrates {
            continue;
        }
        pc.run((HZ / 50).min(end.saturating_sub(pc.cycles())), None, stop)?;
    }
    Err(FollowError::Silent)
}
