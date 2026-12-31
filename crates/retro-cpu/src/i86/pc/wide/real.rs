use super::{AX, Arc, BIOS, Bus, CS, DS, File, Halt, Mode, PSP, Pc, SP, Wide, Word, addr};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MouseDriver {
    Installed,
    Absent,
}

// BIOS service offsets 00h..ffh belong to the initial interrupt vectors.
pub(super) const TIMER_RETURN: u32 = 0x100;

impl Pc {
    pub(in crate::i86::pc) fn buffer_key(&mut self, key: u16) -> Result<(), Halt> {
        let tail = self.mem.read_word(0x41c);
        if !(30..=60).contains(&tail) || !tail.is_multiple_of(2) {
            return Err(Halt::Crashed);
        }
        self.mem.write_word(0x400 + u32::from(tail), key);
        self.mem
            .write_word(0x41c, if tail == 60 { 30 } else { tail + 2 });
        Ok(())
    }
}

impl Wide {
    /// Leave the real-mode mouse driver unloaded for software that
    /// selects its input method by probing INT 33h on start-up.
    pub fn omit_mouse_driver(&mut self) {
        self.mouse_driver = MouseDriver::Absent;
    }

    /// A COM file shares its segment with the PSP and the initial stack.
    pub fn load_com(files: Arc<[File]>) -> Result<Self, Halt> {
        const ENTRY: u16 = 0x100;
        const STACK: u16 = 0xfffe;
        let body = &files.first().ok_or(Halt::Crashed)?.data;
        if body.is_empty() || body.len() > usize::from(STACK - ENTRY) {
            return Err(Halt::Crashed);
        }
        let mut pc = Pc::blank(files.clone());
        pc.mem
            .edit(addr(PSP, ENTRY) as usize, body.len())?
            .copy_from_slice(body);
        // A near RET pops offset zero and reaches INT 20h in the PSP.
        pc.mem.write_word(addr(PSP, 0), 0x20cd);
        pc.mem.write_word(addr(PSP, STACK), 0);
        pc.cpu.sregs = [PSP; 4];
        pc.cpu.ip = ENTRY;
        pc.cpu.regs[SP] = STACK;
        Self::loaded(files, Mode::Real, pc, super::super::TOP - PSP)
    }

    pub(super) fn real_timer(&mut self) -> Result<(), Halt> {
        if self.read(8 * 4 + 2, Word)? != u32::from(BIOS) {
            return self.interrupt(8);
        }
        if self.read(0x1c * 4 + 2, Word)? != u32::from(BIOS) {
            // The IBM timer ISR saves DS and AX around INT 1Ch. Sargon III
            // uses both registers in its clock handler during a search.
            self.interrupt(8)?;
            self.push(u32::from(self.seg[DS]), Word)?;
            self.push(self.r[AX], Word)?;
            self.seg[CS] = BIOS;
            self.ip = TIMER_RETURN;
            self.interrupt(0x1c)?;
        }
        Ok(())
    }
}
