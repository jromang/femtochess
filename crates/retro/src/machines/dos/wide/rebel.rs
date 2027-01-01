use super::{HZ, Halt, Model, Wide, reach};

pub(super) struct Rebel {
    pub(super) poll: u32,
    pub(super) stack: u16,
    pub(super) board: usize,
}

// Each version also polls for keys while analysing a hypothetical move.
// Only the stack frame in the command loop owns the committed position.
pub(super) fn rebel(model: Model) -> Option<Rebel> {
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
        Model::Decade => Rebel {
            poll: 0x8af5a,
            stack: 0xed34,
            board: 0x1b1e12,
        },
        Model::Century => Rebel {
            poll: 0x94056,
            stack: 0xed4c,
            board: 0x1bd1b2,
        },
        Model::Rebel => Rebel {
            poll: 0xb0646,
            stack: 0xed44,
            board: 0x5f9c49,
        },
        _ => return None,
    })
}

pub(super) fn rebel_boot(pc: &mut Wide, model: Model, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    pc.command_tail(b" W6")?;
    let profile = rebel(model).ok_or(Halt::Refused)?;
    if model == Model::Rebel {
        pc.run(HZ * 40, None, stop)?;
    } else if model == Model::Century {
        if !pc.run(16 * HZ, Some(profile.poll), stop)? {
            return Err(Halt::Refused);
        }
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
        let seconds = match model {
            Model::Rebel => 48,
            Model::Decade | Model::Century => 52,
            _ => 42,
        };
        pc.run(HZ * seconds, None, stop)?;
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
