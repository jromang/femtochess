use super::{HZ, Halt, Machine, Model, REX_KEY, Wide, command, reach, real};

impl Machine {
    pub(in super::super) fn enter_coordinates(&mut self, keys: &str) -> Result<(), Halt> {
        let pc = self.wide()?;
        pc.text(keys.as_bytes());
        pc.text(b"\r");
        Ok(())
    }
}

pub(in super::super) fn tasc_click(
    pc: &mut Wide,
    x: u16,
    y: u16,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    timed_click(pc, x, y, HZ / 2, stop)
}

pub(super) fn timed_click(
    pc: &mut Wide,
    x: u16,
    y: u16,
    interval: u64,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    for down in [true, false] {
        pc.pointer(x, y, down);
        pc.run(interval, None, stop)?;
    }
    Ok(())
}

pub(in super::super) fn chessmaster_sides(
    pc: &mut Wide,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    // F2 opens the game menu. Changing sides leaves it over the board.
    pc.key(0x3c, 0, stop)?;
    for _ in 0..8 {
        pc.key(0x50, 0, stop)?;
    }
    pc.text(b"\r");
    pc.key(1, 27, stop)
}

pub(in super::super) fn rex_move(
    pc: &mut Wide,
    keys: &str,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    for key in keys.bytes() {
        pc.text(&[key]);
        reach(pc, REX_KEY, stop)?;
    }
    pc.text(b"\r");
    Ok(())
}

pub(in super::super) fn tiger_move(
    pc: &mut Wide,
    keys: &str,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    pc.run(8 * HZ, None, stop)?;
    command(pc, keys.as_bytes(), stop)?;
    pc.run(HZ * 3, None, stop)?;
    pc.key(0x1c, 13, stop)
}

pub(in super::super) fn slow_keys(
    pc: &mut Wide,
    keys: &str,
    model: Model,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    if model == Model::Chessmaster3000 {
        // The display copy precedes the redraw and the keyboard reset.
        pc.run(2 * HZ, None, stop)?;
        return command(pc, keys.as_bytes(), stop);
    }
    if model == Model::Grandmaster {
        real::grandmaster_prompt(pc, stop)?;
    }
    // Grandmaster Chess and Rebel discard type-ahead while redrawing.
    for key in keys.bytes() {
        if model == Model::Grandmaster {
            pc.text(&[key]);
        } else {
            command(pc, &[key], stop)?;
        }
        if matches!(
            model,
            Model::Grandmaster
                | Model::Advantage
                | Model::Rebel7
                | Model::Rebel8
                | Model::Rebel9
                | Model::Rebel10
                | Model::Century
                | Model::Decade
        ) {
            for _ in 0..120 {
                if !pc.input_pending() {
                    break;
                }
                pc.run(HZ / 10, None, stop)?;
            }
            if pc.input_pending() {
                return Err(Halt::Refused);
            }
        }
        pc.run(
            if matches!(model, Model::Rebel7 | Model::Rebel8) {
                2 * HZ
            } else {
                HZ / 2
            },
            None,
            stop,
        )?;
    }
    Ok(())
}
