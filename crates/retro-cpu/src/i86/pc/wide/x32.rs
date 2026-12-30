//! X-32VM profile for Rebel. The two DOS loaders precede an uncompressed
//! flat image. Conventional memory is also addressable through a zero-base
//! selector and through negative DGROUP offsets.
use super::super::word;
use super::{AX, BP, BX, Byte, CARRY, CX, DS, DX, Halt, Long, Mode, PSP, SP, Wide, Word, le};

pub(super) const CODE: u32 = 0x100000;
const DGROUP: u32 = 0x10000000;
pub(super) const NEGATIVE: u32 = DGROUP.wrapping_neg();
const PSP_SEL: u16 = 0x40;
const ENV_SEL: u16 = 0x48;
const HEAP: usize = 0x933000;
const STACK_TOP: u32 = 0xaff000;
const STACK_LIMIT: u32 = STACK_TOP - 0x1f000;

// All other selectors address the flat image, except for negative
// offsets into DGROUP. The translator uses the same fixed mappings.
pub(super) const BASES: [(u16, u32); 4] = [
    (PSP_SEL, PSP as u32 * 16),
    (ENV_SEL, (PSP - 16) as u32 * 16),
    (0x23, 0),
    (0x34, 0),
];

fn fixed_base(selector: u16) -> Option<u32> {
    BASES
        .iter()
        .find(|&&(s, _)| s == selector)
        .map(|&(_, base)| base)
}

pub(super) fn linear(selector: u16, n: u32) -> u32 {
    let base = fixed_base(selector).unwrap_or(if n >= NEGATIVE { DGROUP } else { CODE });
    base.wrapping_add(n)
}

impl Wide {
    pub(super) fn map_x32(&mut self, exe: &[u8]) -> Result<(), Halt> {
        let nested = exe.get(le::stub(exe)?.len()..).ok_or(Halt::Crashed)?;
        if !nested.starts_with(b"MZ") {
            return Err(Halt::Crashed);
        }
        let header = usize::from(word(nested, 8)?) * 16;
        let extender = usize::from(word(nested, header)?) * 16;
        let image = nested.get(header + extender..).ok_or(Halt::Crashed)?;
        if header < 28 || extender == 0 || image.len() <= 13 || image.len() > HEAP {
            return Err(Halt::Crashed);
        }
        let Mode::Flat(ext) = &mut self.mode else {
            return Err(Halt::Refused);
        };
        ext.heap = HEAP;
        let size = CODE as usize + STACK_TOP as usize;
        self.pc.mem.grow(size)?;
        self.pc.mem.ram[CODE as usize..][..image.len()].copy_from_slice(image);
        self.seg = [0x33, 0x2b, 0x3b, 0x33, PSP_SEL, ENV_SEL];
        self.r = [0; 8];
        self.r[SP] = STACK_TOP - 0x26a;
        self.r[BX] = STACK_TOP;
        // The null call trap is MOV EDX, address and JMP rel32. Later
        // runtimes prepend a three-byte frame prologue to the trap.
        self.ip = match image {
            [0xba, _, _, _, _, 0xe9, ..] => 10,
            _ => 13,
        };
        Ok(())
    }

    pub(super) fn x32_service(&mut self) -> Result<bool, Halt> {
        self.mark(CARRY, false);
        match self.r[AX] as u16 {
            // Lock pages and set selector limits. The guest has a fixed, resident arena.
            0x252b => self.r[AX] = 0,
            0x3505 => {}
            0x3504 => {
                let sel = self.r[BX] as u16;
                self.r[CX] = fixed_base(sel).unwrap_or(DGROUP);
            }
            0x350c => {
                let Mode::Flat(ext) = &mut self.mode else {
                    return Err(Halt::Refused);
                };
                let count = self.r[CX] as usize;
                if count > STACK_LIMIT as usize - ext.heap {
                    self.mark(CARRY, true);
                } else {
                    self.r[AX] = ext.heap as u32;
                    ext.heap += count;
                    self.r[DX] = STACK_LIMIT;
                }
            }
            0x350d => match self.r[BX].checked_sub(self.r[CX]) {
                Some(bottom) if bottom >= STACK_LIMIT => self.r[DX] = bottom,
                _ => self.mark(CARRY, true),
            },
            0x2511 => self.real_interrupt()?,
            _ => return Ok(false),
        }
        Ok(true)
    }

    // The real-mode interrupt block carries EAX and EDX, while EBX and ECX
    // are passed directly. Never recurse into another extender request.
    fn real_interrupt(&mut self) -> Result<(), Halt> {
        let block = self.linear(DS, self.r[DX]);
        let dx = block.checked_add(14).ok_or(Halt::Crashed)?;
        let vector = self.read(block, Byte)? as u8;
        if !matches!(vector, 0x10 | 0x16 | 0x1a | 0x33) {
            return Err(Halt::Refused);
        }
        self.r[AX] = self.read(block + 10, Long)?;
        self.r[DX] = self.read(dx, Long)?;
        if vector == 0x10 && self.r[AX] as u16 == 0x1130 {
            self.r[BP] = 0;
            self.write(block + 4, Word, 0xc000)?;
        }
        self.interrupt32(vector)?;
        self.write(dx, Long, self.r[DX])
    }
}
