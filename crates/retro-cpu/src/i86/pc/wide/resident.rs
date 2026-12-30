//! DOS resident programs and the read-only, virtual FAT16 volume.
use super::super::{TOP, word};
use super::{
    AX, BX, Bus, CARRY, CS, CX, DI, DS, DX, ES, Halt, INTERRUPT, PSP, Pc, SI, SP, Wide, Word, addr,
};

// All files on the virtual disk have the same timestamp as its directory.
const DATE: u16 = (2002 - 1980) * 512 + 2 * 32 + 1;
const TIME: u16 = 0;
const BPB: [u8; 25] = [
    0, 2, 4, 1, 0, 2, 0, 2, 0xb1, 0xff, 0xf8, 64, 0, 63, 0, 16, 0, 63, 0, 0, 0, 0, 0, 0, 0,
];

fn buffer(pc: &mut Pc, start: u32, len: usize) -> Result<&mut [u8], Halt> {
    pc.mem
        .ram
        .get_mut(start as usize..)
        .and_then(|b| b.get_mut(..len))
        .ok_or(Halt::Crashed)
}

impl Wide {
    // INT 25h uses a far return and leaves the original flags on the caller's stack.
    pub(super) fn absolute_read(&mut self, flags: u16) -> Result<(), Halt> {
        let c = &self.pc.cpu;
        self.flags = flags | CARRY;
        if c.regs[AX] as u8 == 2 && c.regs[DX] == 0 && c.regs[CX] == 1 {
            let start = addr(c.sregs[DS], c.regs[BX]);
            let sector = buffer(&mut self.pc, start, 512)?;
            sector.fill(0);
            sector[3..11].copy_from_slice(b"FEMTODOS");
            sector[11..36].copy_from_slice(&BPB);
            sector[36] = 0x80;
            sector[38] = 0x29;
            sector[43..62].copy_from_slice(b"FEMTOCHESS FAT16   ");
            sector[510..].copy_from_slice(&[0x55, 0xaa]);
            self.flags &= !CARRY;
        }
        self.ip = self.pop(Word)?;
        self.seg[CS] = self.pop(Word)? as u16;
        Ok(())
    }

    // The second executable in a resident pair runs with its own PSP, but
    // retains the interrupt vectors and memory requested by the first program.
    pub(super) fn stay_resident(&mut self) -> Result<(), Halt> {
        let pc = &mut self.pc;
        let keep = pc.cpu.regs[DX];
        if self.psp != PSP || !(16..TOP - PSP - 17).contains(&keep) {
            return Err(Halt::Refused);
        }
        let psp = PSP + keep + 1;
        let load = psp + 16;
        let exe = &pc.files.get(1).ok_or(Halt::Refused)?.data;
        let a = addr(psp, 0);
        let start = addr(PSP, 0) as usize;
        pc.mem.ram.copy_within(start..start + 256, a as usize);
        let block = start as u32 - 16;
        pc.mem.write(block, b'M');
        pc.mem.write_word(block + 1, PSP);
        pc.mem.write_word(block + 3, keep);
        pc.mem.write(a - 16, b'Z');
        pc.mem.write_word(a - 15, psp);
        pc.mem.write_word(a - 13, TOP - psp);
        pc.mem.write_word(a + 2, TOP);
        pc.mem.image(exe, load, load)?;
        pc.blocks.0.insert(PSP, keep);
        pc.blocks.0.insert(psp, TOP - psp);
        self.psp = psp;
        self.seg = [
            psp,
            load.wrapping_add(word(exe, 22)?),
            load.wrapping_add(word(exe, 14)?),
            psp,
            0,
            0,
        ];
        self.ip = word(exe, 20)?.into();
        self.r = [0; 8];
        self.r[SP] = word(exe, 16)?.into();
        self.flags = INTERRUPT | 2;
        Ok(())
    }
}

pub(super) fn disk_parameters(pc: &mut Pc, at: u32, flags: u16) -> Result<(), Halt> {
    let c = &mut pc.cpu;
    if c.regs[AX] == 0x440f {
        c.set_al(0);
    } else if c.regs[CX] == 0x860 && c.regs[BX] as u8 == 3 {
        let a = addr(c.sregs[DS], c.regs[DX]);
        let b = buffer(pc, a, 32)?;
        b[1..7].copy_from_slice(&[5, 1, 0, 65, 0, 0]);
        b[7..].copy_from_slice(&BPB);
    } else {
        c.regs[AX] = 15;
        pc.mem.write_word(at, flags | CARRY);
        return Ok(());
    }
    pc.mem.write_word(at, flags & !CARRY);
    Ok(())
}

fn find_first(pc: &mut Pc, a: u32) -> Result<(), Halt> {
    let mut fcb = [0; 19];
    fcb.copy_from_slice(buffer(pc, a, 19)?);
    let Some(file) = pc.files.iter().find(|file| {
        let Some((name, ext)) = file.name.split_once('.') else {
            return false;
        };
        name.as_bytes()
            .eq_ignore_ascii_case(fcb[8..16].trim_ascii_end())
            && ext
                .as_bytes()
                .eq_ignore_ascii_case(fcb[16..].trim_ascii_end())
    }) else {
        pc.cpu.set_al(0xff);
        return Ok(());
    };
    let size = file.data.len() as u32;
    let b = buffer(pc, pc.transfer_area as u32, 40)?;
    b.fill(0);
    b[..19].copy_from_slice(&fcb);
    b[7] = 3;
    b[19] = 32;
    b[30..32].copy_from_slice(&TIME.to_le_bytes());
    b[32..34].copy_from_slice(&DATE.to_le_bytes());
    b[36..].copy_from_slice(&size.to_le_bytes());
    pc.cpu.set_al(0);
    Ok(())
}

pub(super) fn filesystem(pc: &mut Pc, at: u32, flags: u16, ah: u8) -> Result<(), Halt> {
    let c = &mut pc.cpu;
    let a = addr(c.sregs[DS], c.regs[DX]);
    match ah {
        0x11 => return find_first(pc, a),
        0x43 => {
            let path = pc.mem.ram.get(a as usize..).ok_or(Halt::Crashed)?;
            let len = path
                .iter()
                .take(128)
                .position(|x| *x == 0)
                .ok_or(Halt::Crashed)?;
            if !pc.files.iter().any(|file| file.matches(&path[..len])) {
                c.regs[AX] = 2;
                pc.mem.write_word(at, flags | CARRY);
                return Ok(());
            }
            c.regs[CX] = 32;
        }
        0x52 => {
            // List of lists, headed by the NUL character device.
            c.sregs[ES] = 0x70;
            c.regs[BX] = 0x20;
            pc.mem.write_word(0x71e, PSP - 1);
            pc.mem.write_word(0x742, 0xffff);
            pc.mem.write_word(0x746, 0x8004);
            pc.mem.ram[0x74c..0x754].copy_from_slice(b"NUL     ");
        }
        0x57 => {
            c.regs[CX] = TIME;
            c.regs[DX] = DATE;
        }
        0x60 => {
            let src = addr(c.sregs[DS], c.regs[SI]) as usize;
            let dst = addr(c.sregs[ES], c.regs[DI]);
            let path = pc.mem.ram.get(src..).ok_or(Halt::Crashed)?;
            let len = path
                .iter()
                .take(128)
                .position(|x| *x == 0)
                .ok_or(Halt::Crashed)?
                + 1;
            buffer(pc, dst, len)?;
            pc.mem.ram.copy_within(src..src + len, dst as usize);
        }
        _ => return Err(Halt::Refused),
    }
    pc.mem.write_word(at, flags & !CARRY);
    Ok(())
}
