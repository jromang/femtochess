pub(super) mod battle;
pub(super) mod chess88;
#[cfg(feature = "board-bench")]
mod comet_bench;
#[cfg(feature = "i386-jit")]
mod comet_profile;
pub(super) mod complete;
pub(super) mod expanded;
#[cfg(feature = "i386-jit")]
mod hiarcs_profile;
mod input;
pub(super) mod keyboard;
pub(super) mod mychess;
pub(super) mod quest;
mod real;
#[cfg(feature = "i386-jit")]
mod rex_profile;
pub(super) mod wappler;
use super::{
    Arc, Chess, Color, File, FollowError, HZ, Halt, Machine, Model, Move, Piece, Position, Role,
    Square, State, Wide, board_reply,
};
pub(super) use input::{chessmaster_sides, rex_move, slow_keys, tiger_move};
pub(super) use real::mcp8_depth;
use real::real_piece_code;
// Rex returns to its main command loop after every keystroke and after its reply.
const REX_KEY: u32 = 0x53ef;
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
struct Rebel {
    poll: u32,
    stack: u16,
    board: usize,
}

// Each version also polls for keys while analysing a hypothetical move.
// Only the stack frame in the command loop owns the committed position.
fn rebel(model: Model) -> Option<Rebel> {
    Some(match model {
        Model::Rebel7 => Rebel {
            poll: 0x4eada,
            stack: 0xed58,
            board: 0x16d932,
        },
        Model::Rebel8 => Rebel {
            poll: 0x5bb5e,
            stack: 0xed58,
            board: 0x17cd1a,
        },
        Model::Rebel9 => Rebel {
            poll: 0x6f69e,
            stack: 0xed40,
            board: 0x192902,
        },
        Model::Rebel10 => Rebel {
            poll: 0x88f52,
            stack: 0xed34,
            board: 0x1afd4e,
        },
        Model::Rebel => Rebel {
            poll: 0xb0646,
            stack: 0xed44,
            board: 0x5f9c49,
        },
        _ => return None,
    })
}
pub(super) fn goal(model: Model) -> Option<u32> {
    Some(match model {
        _ if let Some(game) = keyboard::profile(model) => game.poll(),
        Model::MyChess => mychess::PROMPT,
        Model::MChess => MCHESS_KEY,
        Model::MChess4 => 0x4cccf,
        Model::MChess5 => 0x4cfbb,
        Model::MChess8 => real::MCP8_KEY,
        Model::Gideon => 0x26a7e,
        Model::Tal => 0x5d1d3,
        Model::TascBase => 0x583c5,
        Model::Tiger => TIGER_KEY,
        Model::Nimzo => NIMZO_KEY,
        Model::Zeus => ZEUS_KEY,
        Model::WChess => WCHESS_KEY,
        Model::Comet => COMET_KEY,
        Model::Kallisto => KALLISTO_POLL,
        Model::Socrates => SOCRATES_BOARD,
        Model::Fritz => FRITZ_MOUSE,
        Model::Fritz3 => 0x36f1d,
        Model::Isi => ISI_KEY,
        Model::Hiarcs3 => 0x206ec,
        Model::Hiarcs6 => 0x26105,
        Model::Hiarcs7 => 0x268cd,
        Model::Genius => 0xf808,
        Model::Genius2 => 0x10f57,
        Model::Genius3 => 0x1381e,
        Model::Genius5 => 0x23b02,
        Model::Rex => REX_KEY,
        Model::Champion => 0x2540d,
        Model::Grandmaster => real::GRANDMASTER_POLL,
        Model::ChessPlayer => 0x124db,
        Model::Quest => quest::POLL,
        Model::Wappler => wappler::POLL,
        Model::Chess88 => chess88::COLOUR,
        Model::Complete => complete::POLL,
        Model::Battle => battle::POLL,
        Model::Battle4000 => expanded::BATTLE,
        Model::Gambit => expanded::GAMBIT,
        Model::Chessmaster3000 => 0x65a0, // completion of the 128-byte board copy
        Model::Chessmaster2000 => 0x4825,
        Model::Chessmaster => 0x24f,
        Model::Sargon3 => 0x6d0e,
        Model::Sargon4 => 0xf4bb,
        Model::Sargon5 => 0x84b1,
        _ => rebel(model)?.poll,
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
pub(super) fn tasc_click(
    pc: &mut Wide,
    x: u16,
    y: u16,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    for down in [true, false] {
        pc.pointer(x, y, down);
        pc.run(HZ / 2, None, stop)?;
    }
    Ok(())
}
pub(super) fn tasc_drag(
    pc: &mut Wide,
    turn: Color,
    from: Square,
    to: Square,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    // Clicks on a destination alone can select a different legal origin.
    for (sq, down) in [(from, false), (from, true), (to, true), (to, false)] {
        // TascBase turns the board with the swap-sides button.
        let sq = if turn == Color::Black {
            sq.flip_vertical().flip_horizontal()
        } else {
            sq
        };
        pc.pointer(
            46 + 40 * u16::from(sq.file()),
            339 - 40 * u16::from(sq.rank()),
            down,
        );
        pc.run(HZ / 2, None, stop)?;
    }
    Ok(())
}
pub(super) fn click(
    pc: &mut Wide,
    model: Model,
    sq: Square,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    if model == Model::Tal {
        let x = 450 + 25 * i16::from(u8::from(sq.file()));
        let y = 209 - 25 * i16::from(u8::from(sq.rank()));
        // The DOS mouse handler reports motion separately from button changes.
        pc.mouse_event(x, y, false, stop)?;
        pc.run(HZ / 10, None, stop)?;
        for down in [true, false] {
            pc.mouse_event(x, y, down, stop)?;
            pc.run(HZ, None, stop)?;
        }
        return Ok(());
    }
    if model == Model::Fritz3 {
        let x = 44 + 40 * u16::from(sq.file());
        let y = 346 - 40 * u16::from(sq.rank());
        for down in [true, false] {
            pc.mouse_event(x as i16, y as i16, down, stop)?;
            pc.run(2 * HZ, None, stop)?;
        }
        return Ok(());
    }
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
fn rebel_boot(pc: &mut Wide, model: Model, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    pc.command_tail(b" W6")?;
    let profile = rebel(model).ok_or(Halt::Refused)?;
    if model == Model::Rebel {
        pc.run(HZ * 40, None, stop)?;
    } else {
        // Older versions make a blocking BIOS read on the title screen.
        reach(pc, profile.poll, stop)?;
    }
    pc.key(0x39, 32, stop)?;
    pc.run(HZ * 12, None, stop)?;
    pc.key(0x39, 32, stop)?;
    if model == Model::Rebel10 {
        // The large MVS book is indexed before the level menu accepts input.
        pc.run(140 * HZ, None, stop)?;
        if !pc.run(100 * HZ, Some(profile.poll), stop)? {
            return Err(Halt::Refused);
        }
    } else {
        pc.run(HZ * if model == Model::Rebel { 48 } else { 42 }, None, stop)?;
    }
    // F2 > fixed time > two seconds per move.
    for (scan, ascii, seconds) in [(0x3c, 0, 5), (0x50, 0, 4), (0x4d, 0, 5), (0x1c, 13, 8)] {
        pc.key(scan, ascii, stop)?;
        pc.run(HZ * seconds, None, stop)?;
    }
    if model != Model::Rebel {
        reach(pc, profile.poll, stop)?;
    }
    if model == Model::Rebel10 {
        // F5 > Book opening on/off. The MVS file must still be present on start-up.
        for (scan, ascii, seconds) in [(0x3f, 0, 4), (0x50, 0, 2), (0x1c, 13, 5), (1, 27, 4)] {
            pc.key(scan, ascii, stop)?;
            pc.run(HZ * seconds, None, stop)?;
        }
        reach(pc, profile.poll, stop)?;
    }
    Ok(())
}
pub(super) fn rex_level(pc: &mut Wide, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    // Alt-L, Set level, Special. The cursor starts at five plies.
    pc.key(0x26, 0, stop)?;
    pc.text(b"\r");
    for _ in 0..4 {
        pc.key(0x50, 0, stop)?;
    }
    pc.text(b"\r");
    for _ in level..5 {
        pc.key(0x48, 0, stop)?;
    }
    pc.text(b"\r");
    reach(pc, REX_KEY, stop)
}

fn load(files: Arc<[File]>, model: Model) -> Result<Box<Wide>, Halt> {
    Ok(Box::new(match model {
        Model::Socrates
        | Model::Comet
        | Model::WChess
        | Model::Nimzo
        | Model::Zeus
        | Model::Tal
        | Model::TascBase => Wide::load_le(files)?,
        Model::MChess => Wide::load_resident(files)?,
        Model::Battle4000 | Model::Gambit => Wide::load_ems(files)?,
        Model::Rebel7
        | Model::Rebel8
        | Model::Rebel9
        | Model::Rebel10
        | Model::Rebel
        | Model::Gideon => Wide::load_x32(files)?,
        Model::Sargon3 | Model::MyChess => Wide::load_com(files)?,
        #[cfg(feature = "i386-jit")]
        Model::Rex => Wide::load_word_registers(files)?,
        _ => Wide::load(files)?,
    }))
}

pub(super) fn boot(
    files: Arc<[File]>,
    model: Model,
    stop: &dyn Fn() -> bool,
) -> Result<Box<Wide>, Halt> {
    let mut pc = load(files, model)?;
    #[cfg(feature = "i386-jit")]
    match model {
        Model::Comet => pc.compilation_profile(comet_profile::PAGES),
        Model::Hiarcs7 => pc.compilation_profile(hiarcs_profile::PAGES),
        Model::Rex => pc.compilation_profile(rex_profile::PAGES),
        _ => {}
    }
    match model {
        Model::Rex => {
            pc.select_cga();
            if !pc.run(40 * HZ, Some(REX_KEY), stop)? {
                return Err(Halt::Refused);
            }
        }
        Model::Sargon5 | Model::Tal => {
            if model == Model::Tal {
                pc.enable_vbe()?;
            }
            if !pc.run(40 * HZ, goal(model), stop)? {
                return Err(Halt::Refused);
            }
        }
        Model::Rebel7 | Model::Rebel8 | Model::Rebel9 | Model::Rebel10 | Model::Rebel => {
            rebel_boot(&mut pc, model, stop)?;
        }
        Model::TascBase => {
            pc.run(32 * HZ, None, stop)?;
        }
        Model::Gideon => {
            if !pc.run(HZ * 40, goal(model), stop)? {
                return Err(Halt::Refused);
            }
        }
        Model::MChess8 => real::start_mcp8(&mut pc, stop)?,
        Model::MChess4 | Model::MChess5 => {
            pc.run(10 * HZ, None, stop)?;
            pc.text(b"\r");
            pc.run(15 * HZ, None, stop)?;
            pc.text(b"\r");
            reach(&mut pc, goal(model).ok_or(Halt::Refused)?, stop)?;
        }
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
            #[cfg(feature = "board-bench")]
            if comet_bench::enabled() {
                comet_bench::restart(&mut pc, stop)?;
            }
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
        Model::Battle => battle::start(&mut pc, stop)?,
        Model::Quest => quest::start(&mut pc, stop)?,
        Model::Battle4000 => expanded::start_battle(&mut pc, stop)?,
        _ => start_interface(&mut pc, model, stop)?,
    }
    pc.compact();
    Ok(pc)
}

fn start_interface(pc: &mut Wide, model: Model, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    let poll = goal(model).ok_or(Halt::Refused)?;
    match model {
        Model::Wappler | Model::Chess88 | Model::MyChess => reach(pc, poll, stop)?,
        _ if let Some(game) = keyboard::profile(model) => game.start(pc, stop)?,
        Model::Chessmaster3000 => real::start_cm3000(pc, stop)?,
        Model::Gambit => {
            pc.enable_vbe()?;
            reach(pc, poll, stop)?;
        }
        Model::Chessmaster2000 => {
            reach(pc, 0x4793, stop)?;
            pc.text(b"\r");
            reach(pc, poll, stop)?;
        }
        Model::Champion => {
            // Avoid opening the menu under the mouse, then select the 2D board.
            pc.pointer(320, 100, false);
            reach(pc, poll, stop)?;
            pc.alt_key(0x20, stop)?;
            pc.run(4 * HZ, None, stop)?;
            reach(pc, poll, stop)?;
        }
        Model::Grandmaster => {
            pc.enable_vbe()?;
            pc.pointer(320, 240, false);
            reach(pc, poll, stop)?;
            pc.text(b"\r");
            pc.run(3 * HZ, None, stop)?;
            reach(pc, poll, stop)?;
        }
        Model::ChessPlayer => real::start_chess_player(pc, poll, stop)?,
        Model::Complete => {
            // The top left corner opens the menus as soon as the mouse is polled.
            pc.pointer(320, 240, false);
            reach(pc, poll, stop)?;
        }
        Model::Sargon3 => {
            pc.command_tail(b" -g")?;
            reach(pc, poll, stop)?;
            pc.key(0x44, 0, stop)?; // F10 disables pondering.
            pc.run(HZ / 20, None, stop)?;
            reach(pc, poll, stop)?;
        }
        Model::Sargon4 => {
            reach(pc, poll, stop)?;
            pc.text(b"\r");
            pc.run(HZ, None, stop)?;
            reach(pc, poll, stop)?;
        }
        Model::Chessmaster => {
            // The welcome box discards keys sent during EGA initialisation.
            pc.run(12 * HZ, None, stop)?;
            pc.key(0x1c, 13, stop)?;
            pc.run(5 * HZ, None, stop)?;
            reach(pc, poll, stop)?;
        }
        Model::Fritz | Model::Fritz3 => {
            pc.command_tail(b" /X")?;
            let delay = if model == Model::Fritz3 { 6 } else { 3 };
            pc.run(delay * HZ, None, stop)?;
            pc.pointer(196, 220, true);
            pc.run(HZ / 4, None, stop)?;
            pc.pointer(196, 220, false);
            pc.run(HZ * 3 / 10, None, stop)?;
        }
        Model::Genius | Model::Genius2 | Model::Genius3 | Model::Genius5 => {
            reach(pc, poll, stop)?;
            pc.text(b"\r");
            reach(pc, poll, stop)?;
        }
        Model::Hiarcs3 | Model::Hiarcs6 | Model::Hiarcs7 => {
            pc.command_tail(b" -s")?;
            reach(pc, poll, stop)?;
            pc.run(HZ, None, stop)?;
            menu(pc, 5, 1, stop)?; // LEVEL > Instant
            pc.run(HZ, None, stop)?;
            reach(pc, poll, stop)?;
        }
        Model::Isi => {
            // Keyboard checks during screen setup discard pending keys.
            pc.run(6 * HZ, None, stop)?;
            reach(pc, poll, stop)?;
        }
        _ => return Err(Halt::Refused),
    }
    Ok(())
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
fn file_major_piece(pc: &Wide, model: Model, sq: Square) -> Option<Piece> {
    let base = match model {
        Model::TascBase => 0x1cf5a5,
        Model::Gideon => 0x14098e,
        _ => rebel(model)?.board,
    };
    let c = *pc
        .ram()
        .get(base + 10 * usize::from(sq.file()) + usize::from(sq.rank()))? as i8;
    signed_piece(match (model, c) {
        (Model::TascBase, 8..=13) => c - 7,
        (Model::TascBase, 16..=21) => 15 - c,
        (Model::TascBase, _) => return None,
        (_, 2..=7) => c - 1,
        (_, 8..=13) => 7 - c,
        _ => return None,
    })
}

fn piece(pc: &Wide, model: Model, sq: Square) -> Option<Piece> {
    if model == Model::Quest {
        return quest::piece(pc, sq);
    }
    let code = match model {
        Model::Gambit => return expanded::gambit_piece(pc, sq),
        Model::Battle4000 => return expanded::battle_piece(pc, sq),
        Model::Gideon
        | Model::Rebel7
        | Model::Rebel8
        | Model::Rebel9
        | Model::Rebel10
        | Model::Rebel
        | Model::TascBase => return file_major_piece(pc, model, sq),
        Model::MChess | Model::MChess4 | Model::MChess5 | Model::MChess8 => {
            let i = usize::from(sq);
            let base = match model {
                Model::MChess4 => 0x75b0f,
                Model::MChess5 => 0x763ff,
                // The display board stays committed while the engine ponders.
                Model::MChess8 => 0x79475,
                _ => 0x5af73,
            };
            let c = *pc.ram().get(base + i + 2 * (i / 8))? as i8;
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
// These programs start pondering before they poll for the player's next move.
// Take the reply from the display update or the entry to the predicted move.
fn pondering_reply(
    pc: &mut Wide,
    model: Model,
    position: &Chess,
    end: u64,
    stop: &dyn Fn() -> bool,
) -> Result<Move, FollowError> {
    let update = match model {
        Model::Gideon => 0x1a707,
        Model::MChess4 => 0x4366e,
        Model::Genius2 => 0xda01,
        Model::MChess5 => 0x4380c,
        Model::Fritz3 => 0x2c4d,
        _ => return Err(Halt::Refused.into()),
    };
    let mut forced = false;
    let gideon = model == Model::Gideon;
    let limit = match model {
        Model::Gideon => 8,
        _ => 5,
    };
    let force_at = pc.cycles().saturating_add(limit * HZ);
    while pc.cycles() < end {
        let reached = pc.run((end - pc.cycles()).min(2 * HZ), Some(update), stop)?;
        let ready = match model {
            Model::Gideon => !reached || matches!(pc.stack_pointer(), 0xed76 | 0xed7a),
            Model::MChess4 => reached && pc.stack_pointer() == 0xfe68,
            Model::Genius2 => reached && pc.stack_pointer() == 0xd246,
            Model::MChess5 => !reached || pc.stack_pointer() == 0xea9e,
            _ => true,
        };
        if ready
            && (!pc.input_pending() || forced && (gideon || model == Model::MChess4))
            && let Ok(m) = board_reply(position, |sq| piece(pc, model, sq))
        {
            // F2 starts another move if the engine finished before it polled.
            if forced && gideon {
                pc.cancel_key(0x3c, 0);
            } else if forced && model == Model::MChess4 {
                // A book move can finish before the program consumes Move now.
                pc.cancel_key(0, b'm');
            }
            // Let the display update finish before the next input.
            pc.run(
                if gideon || model == Model::Fritz3 {
                    6 * HZ
                } else {
                    3 * HZ
                },
                None,
                stop,
            )?;
            return Ok(m);
        }
        // Space in the display routine would start a move for the other side.
        if !forced
            && pc.cycles() >= force_at
            && pc.cycles() < end
            && !pc.input_pending()
            && !matches!(model, Model::Fritz3 | Model::Genius2)
        {
            if gideon {
                pc.key(0x3c, 0, stop)?;
            } else {
                pc.text(b"m");
            }
            forced = true;
        }
    }
    Err(FollowError::Silent)
}

// The result dialogue takes the place of the command loop on mate.
fn terminal_reply(pc: &Wide, model: Model, position: &Chess) -> Option<Move> {
    if !matches!(
        model,
        Model::Hiarcs3
            | Model::Battle4000
            | Model::Gambit
            | Model::MChess8
            | Model::Hiarcs6
            | Model::Hiarcs7
            | Model::Socrates
            | Model::Tiger
            | Model::Chessmaster
            | Model::Chessmaster3000
            | Model::Chessmaster2000
            | Model::ChessPlayer
            | Model::Champion
            | Model::Grandmaster
            | Model::Sargon3
            | Model::Sargon4
            | Model::Sargon5
            | Model::Rebel7
            | Model::Rebel8
            | Model::Rebel9
            | Model::Rebel10
    ) {
        return None;
    }
    let Ok(m) = board_reply(position, |sq| {
        if model == Model::Socrates {
            socrates(pc, 0x36a380, sq)
        } else {
            piece(pc, model, sq)
        }
    }) else {
        return None;
    };
    let mut after = position.clone();
    after.play_unchecked(m);
    after.is_game_over().then_some(m)
}

// The command loop handles book moves. With permanent brain enabled the
// other exit is the call that plays the anticipated human move on the board.
fn rebel_reply(
    pc: &mut Wide,
    model: Model,
    position: &Chess,
    end: u64,
    stop: &dyn Fn() -> bool,
) -> Result<Move, FollowError> {
    let predict = match model {
        Model::Rebel7 => 0x4a74c,
        Model::Rebel8 => 0x573a4,
        Model::Rebel9 => 0x69f2d,
        Model::Rebel10 => 0x83884,
        _ => return Err(Halt::Refused.into()),
    };
    let profile = rebel(model).ok_or(Halt::Refused)?;
    while pc.cycles() < end {
        let hit = pc.run((end - pc.cycles()).min(8 * HZ), Some(predict), stop)?;
        if pc.input_pending() || board_reply(position, |sq| piece(pc, model, sq)).is_err() {
            continue;
        }
        let ready = hit
            || (pc.stack_pointer().abs_diff(profile.stack) < 0x40
                && pc.run(
                    (end.saturating_sub(pc.cycles())).min(HZ / 8),
                    Some(profile.poll),
                    stop,
                )?
                && pc.stack_pointer() == profile.stack);
        if ready
            && !pc.input_pending()
            && let Ok(m) = board_reply(position, |sq| piece(pc, model, sq))
        {
            if hit {
                // Rebel 7 discards the next move while setting up its predicted
                // continuation, especially after an opponent has promoted.
                let delay = if model == Model::Rebel7 { 14 } else { 5 };
                pc.run(delay * HZ, None, stop)?;
            }
            return Ok(m);
        }
        if let Some(m) = terminal_reply(pc, model, position) {
            return Ok(m);
        }
    }
    Err(FollowError::Silent)
}

// Tal scrolls the move list after Black's reply. An empty half-row can
// retain old coordinates, so check the ply stored at the end of each row.
fn tal_reply(
    pc: &mut Wide,
    position: &Chess,
    end: u64,
    stop: &dyn Fn() -> bool,
) -> Result<Move, FollowError> {
    let black = position.turn() == Color::Black;
    let ply = (position.fullmoves().get() - 1)
        .checked_mul(2)
        .and_then(|v| v.checked_add(u32::from(black)))
        .filter(|&v| v < u32::from(u16::MAX))
        .ok_or(FollowError::Misread)?;
    let offset = 0x24ac1a + usize::from(black) * 21;
    while pc.cycles() < end {
        pc.run(HZ.min(end - pc.cycles()), None, stop)?;
        let row = pc.ram().get(offset..offset + 21).ok_or(Halt::Crashed)?;
        if u32::from(u16::from_le_bytes([row[19], row[20]])) != ply {
            continue;
        }
        let from = Square::from_ascii(&row[..2]).map_err(|_| FollowError::Misread)?;
        let to = Square::from_ascii(&row[2..4]).map_err(|_| FollowError::Misread)?;
        let reply = position
            .legal_moves()
            .into_iter()
            .find(|&m| {
                m.from() == Some(from)
                    && super::target(position, m) == to
                    && m.promotion().is_none_or(|role| role == Role::Queen)
            })
            .ok_or(FollowError::Misread)?;
        // Finish the board animation before handing the mouse back to the player.
        pc.run(8 * HZ, None, stop)?;
        return Ok(reply);
    }
    Err(FollowError::Silent)
}

pub(super) fn reply(
    pc: &mut Wide,
    model: Model,
    position: &Chess,
    budget: u64,
    stop: &dyn Fn() -> bool,
) -> Result<Move, FollowError> {
    let end = pc.cycles().saturating_add(budget.min(HZ * 120));
    match model {
        #[cfg(feature = "board-bench")]
        Model::Comet if comet_bench::enabled() => comet_bench::measure(pc, end, stop)?,
        Model::Battle => return battle::reply(pc, position, end, stop),
        Model::Wappler => return wappler::reply(pc, position, end, stop),
        Model::Chess88 => return chess88::reply(pc, position, end, stop),
        Model::MyChess => return mychess::reply(pc, position, end, stop),
        _ if let Some(game) = keyboard::profile(model) => {
            return game.reply(pc, position, end, stop);
        }
        Model::Battle4000 | Model::Gambit => {
            return expanded::reply(pc, model, position, end, stop);
        }
        Model::Complete => return complete::reply(pc, position, end, stop),
        Model::Tal => return tal_reply(pc, position, end, stop),
        Model::Rebel7 | Model::Rebel8 | Model::Rebel9 | Model::Rebel10 => {
            return rebel_reply(pc, model, position, end, stop);
        }
        Model::Gideon | Model::MChess4 | Model::MChess5 | Model::Fritz3 | Model::Genius2 => {
            return pondering_reply(pc, model, position, end, stop);
        }
        _ => {}
    }
    poll_reply(pc, model, position, end, stop)
}

fn poll_reply(
    pc: &mut Wide,
    model: Model,
    position: &Chess,
    end: u64,
    stop: &dyn Fn() -> bool,
) -> Result<Move, FollowError> {
    let goal = goal(model).ok_or(Halt::Refused)?;
    let mut forced = false;
    let slice = if model == Model::Fritz { 20 } else { 5 } * HZ;
    while pc.cycles() < end {
        let left = end.saturating_sub(pc.cycles());
        if !pc.run(left.min(slice), Some(goal), stop)? {
            if (matches!(model, Model::Kallisto | Model::Sargon5)
                || matches!(model, Model::MChess | Model::Chessmaster2000) && !pc.input_pending())
                && let Ok(m) = board_reply(position, |sq| piece(pc, model, sq))
            {
                if model == Model::Sargon5 {
                    // The display copy is final while the analysis window is active.
                    pc.run(50 * HZ, Some(goal), stop)?;
                }
                return Ok(m);
            }
            if let Some(m) = terminal_reply(pc, model, position) {
                return Ok(m);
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
        if rebel(model)
            .is_some_and(|profile| pc.input_pending() || pc.stack_pointer() != profile.stack)
            || (model == Model::Isi && pc.stack_pointer() != 0x2ece)
            || (model == Model::Chessmaster2000 && pc.input_pending())
            || (model == Model::Champion && real::champion_busy(pc, end, stop)?)
            || (model == Model::Grandmaster && (pc.input_pending() || pc.stack_pointer() != 0x9600))
            || (model == Model::ChessPlayer && (pc.input_pending() || pc.stack_pointer() != 0x7ac4))
            || (model == Model::Quest && pc.input_pending())
            || (model == Model::Sargon3 && (pc.input_pending() || pc.stack_pointer() != 0xc55f))
            || (model == Model::Sargon4 && pc.stack_pointer() != 0xc594)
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
        if model == Model::Comet && (pc.input_pending() || pc.stack_pointer() != 0x4b80) {
            continue;
        }
        if matches!(
            model,
            Model::Genius
                | Model::WChess
                | Model::Nimzo
                | Model::Zeus
                | Model::Genius3
                | Model::Genius5
                | Model::Socrates
                | Model::Kallisto
                | Model::MChess
                | Model::MChess8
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
