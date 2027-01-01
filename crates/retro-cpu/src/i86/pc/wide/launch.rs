//! DOS EXEC for launchers that stay in memory to handle guest interrupts.
//! Only the foreground game runs. Exiting it ends the emulation session.
use super::super::{TOP, fcb::TransferArea, find, word};
use super::{AX, BX, Bus, CARRY, CS, DS, DX, ES, Halt, INTERRUPT, SP, SS, Wide, addr, le};

struct Entry {
    code: u16,
    ip: u16,
    stack: u16,
    sp: u16,
}

impl Wide {
    fn launch_error(&mut self, at: u32, flags: u16, error: u16) -> Result<(), Halt> {
        self.r[AX] = u32::from(error);
        self.pc.mem.write_word(at, flags | CARRY);
        self.return_from_bios()
    }

    pub(super) fn launch(&mut self, at: u32, flags: u16) -> Result<(), Halt> {
        let c = &self.pc.cpu;
        let load_only = c.regs[AX] == 0x4b01;
        let name = find::path(self.ram(), addr(c.sregs[DS], c.regs[DX]) as usize)?;
        let Some(file) = self.pc.files.iter().find(|f| f.matches(name)) else {
            return self.launch_error(at, flags, 2);
        };
        let data = file.data.clone();
        let args = addr(c.sregs[ES], c.regs[BX]) as usize;
        let params = self.ram().get(args..).ok_or(Halt::Crashed)?;
        let tail = addr(word(params, 4)?, word(params, 2)?) as usize;
        let count = usize::from(*self.ram().get(tail).ok_or(Halt::Crashed)?);
        if count > 126 {
            return self.launch_error(at, flags, 10);
        }
        let command = self
            .ram()
            .get(tail..tail + count + 1)
            .ok_or(Halt::Crashed)?
            .to_vec();
        let env = match word(params, 0)? {
            0 => self.pc.mem.read_word(addr(self.psp, 0x2c)),
            segment => segment,
        };
        // A COM program starts with the largest conventional block and
        // releases its unused paragraphs before invoking the next task.
        let Err(size) = self.pc.blocks.reserve(None, u16::MAX) else {
            return Err(Halt::Crashed);
        };
        if size < 0x1000 {
            return self.launch_error(at, flags, 8);
        }
        let base = self
            .pc
            .blocks
            .reserve(None, size)
            .map_err(|_| Halt::Crashed)?;
        let image = self.child_image(base, size, &data)?;
        let psp = addr(base, 0) as usize;
        let mem = &mut self.pc.mem;
        mem.edit(psp, 256)?.fill(0);
        mem.write_word(addr(base, 0), 0x20cd);
        mem.write_word(addr(base, 2), base + size);
        mem.write_word(addr(base, 0x16), self.psp);
        mem.write_word(addr(base, 0x2c), env);
        mem.edit(psp + 128, count + 1)?.copy_from_slice(&command);
        mem.write((psp + 129 + count) as u32, 13);
        mem.written(psp, usize::from(size) * 16);
        self.pc.transfer_area = TransferArea::real(base, 0x80);
        self.psp = base;
        if load_only {
            // EXEC 4B01 leaves the launcher in control with the child's
            // initial AX on the new stack and both far pointers in ES:BX.
            let sp = image.sp.wrapping_sub(2);
            mem.write_word(addr(image.stack, sp), 0);
            let pointers = mem.edit(args + 14, 8)?.as_chunks_mut::<2>().0;
            for (slot, word) in pointers
                .iter_mut()
                .zip([sp, image.stack, image.ip, image.code])
            {
                slot.copy_from_slice(&word.to_le_bytes());
            }
            mem.written(args + 14, 8);
            mem.write_word(at, flags & !CARRY);
            return self.return_from_bios();
        }
        self.seg = [base; 6];
        self.seg[CS] = image.code;
        self.seg[SS] = image.stack;
        self.r = [0; 8];
        self.r[SP] = u32::from(image.sp);
        self.ip = u32::from(image.ip);
        self.flags = INTERRUPT | 2;
        Ok(())
    }

    fn child_image(&mut self, base: u16, size: u16, data: &[u8]) -> Result<Entry, Halt> {
        let load = base + 16;
        let mem = &mut self.pc.mem;
        if !data.starts_with(b"MZ") {
            if data.is_empty() || data.len() > 0xfefe {
                return Err(Halt::Crashed);
            }
            mem.edit(addr(load, 0) as usize, data.len())?
                .copy_from_slice(data);
            mem.write_word(addr(base, 0xfffe), 0);
            return Ok(Entry {
                code: base,
                ip: 0x100,
                stack: base,
                sp: 0xfffe,
            });
        }
        let exe = le::stub(data)?;
        let header = usize::from(word(exe, 8)?) * 16;
        let body = exe.get(header..).ok_or(Halt::Crashed)?;
        let code = load.wrapping_add(word(exe, 22)?);
        let ip = word(exe, 20)?;
        let offset = addr(code, ip)
            .checked_sub(addr(load, 0))
            .ok_or(Halt::Crashed)?;
        if offset as usize >= body.len()
            || base + size > TOP
            || body.len().div_ceil(16) + usize::from(word(exe, 10)?) > usize::from(size - 16)
        {
            return Err(Halt::Crashed);
        }
        mem.image(exe, load, load)?;
        Ok(Entry {
            code,
            ip,
            stack: load.wrapping_add(word(exe, 14)?),
            sp: word(exe, 16)?,
        })
    }
}
