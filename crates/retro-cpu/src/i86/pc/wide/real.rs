use super::super::{Memory, TOP};
use super::{
    AX, Arc, BIOS, Bus, CS, DS, File, Halt, Mode, PSP, Pc, SP, Wide, Word, addr, resident,
};

/// The launcher's DOS calendar, local to one guest and its snapshots.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct DosDate {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    /// INT 21h counts from Sunday (zero).
    pub weekday: u8,
}

impl Default for DosDate {
    fn default() -> Self {
        Self {
            year: 2002,
            month: 2,
            day: 1,
            weekday: 5,
        }
    }
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(super) enum Arena {
    Private,
    Published,
}

impl Arena {
    pub(super) fn service(&mut self, pc: &mut Pc, at: u32, flags: u16, ah: u8) -> Result<(), Halt> {
        if ah == 0x52 {
            resident::filesystem(pc, at, flags, ah)?;
            *self = Self::Published;
        } else {
            pc.service()?;
        }
        // A guest can keep the list pointer across allocation calls. Use the
        // allocator's map, never a link or length supplied by the guest.
        if matches!(self, Self::Published) {
            let mut cursor = PSP - 1;
            for (&base, &size) in &pc.blocks.0 {
                let header = base - 1;
                if cursor < header {
                    Self::header(&mut pc.mem, cursor, header, 0);
                }
                cursor = base + size;
                Self::header(&mut pc.mem, header, cursor, PSP);
            }
            if cursor < TOP {
                Self::header(&mut pc.mem, cursor, TOP, 0);
            }
        }
        Ok(())
    }

    fn header(mem: &mut Memory, segment: u16, next: u16, owner: u16) {
        let at = addr(segment, 0);
        mem.write(at, if next == TOP { b'Z' } else { b'M' });
        mem.write_word(at + 1, owner);
        mem.write_word(at + 3, next - segment - 1);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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
    /// Install expanded memory before any guest instruction can be translated.
    pub fn load_ems(files: Arc<[File]>) -> Result<Self, Halt> {
        let mut pc = Self::load(files)?;
        pc.pc.mem.install_ems()?;
        Ok(pc)
    }

    #[cfg(feature = "i386-jit")]
    pub(super) fn native_limit(&self) -> usize {
        // Native stores cannot update aliases. The interpreter handles the
        // page frame and any operand straddling its lower boundary.
        if self.pc.mem.ems.is_some() {
            super::super::ems::BASE.min(self.ram().len())
        } else {
            self.ram().len()
        }
    }

    // A replacement IRQ1 handler sees make and break codes independently.
    // Sargon needs Control to remain pressed until the C key is released.
    pub fn control_key(&mut self, sc: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.chord(0x1d, sc, stop)
    }

    pub fn alt_key(&mut self, sc: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.chord(0x38, sc, stop)
    }

    fn chord(&mut self, modifier: u8, sc: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.restore()?;
        if matches!(self.mode, Mode::Flat(_)) || self.read(38, Word)? == u32::from(BIOS) {
            return Err(Halt::Refused);
        }
        self.scan_codes(&[modifier, sc, sc | 128, modifier | 128], stop)
    }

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
        Self::loaded(files, Mode::Real(Arena::Private), pc, TOP - PSP)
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
