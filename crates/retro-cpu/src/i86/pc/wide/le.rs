//! DOS/4GW executables with two or four uncompressed objects. The loader supplies
//! the PSP, memory and DOS services directly. It does not execute the extender.
use super::super::{HZ, word};
use super::{
    AX, BX, Byte, CARRY, CX, DI, DS, DX, ES, Halt, Mode, PSP, SI, SP, TICK, Wide, Word, float::Fpu,
};

pub(super) const CODE: u32 = 0x110000;
const PAGE: usize = 4096;
const MAX_RAM: usize = 6 * 1024 * 1024;
const PSP_SEL: u16 = 0x24;
const ENV_SEL: u16 = 0x2c;
const DOS_SEL: u16 = 0x31;
const DOS_SEG: u32 = 0x2000;
const TIMER_RETURN: u32 = 0xf0200;
const PACKED_VGA: u32 = 0x101;
const PACKED_400: u32 = 0x100;
pub(super) const VBE_WINDOW: u32 = 0x101;
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct Extender {
    format: Format,
    pub(super) fpu: Fpu,
    pub(super) heap: usize,
    blocks: std::collections::BTreeMap<usize, usize>,
    pub(super) learning: super::x32::Learning,
    timer: Option<u32>,
}
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub(super) enum Adapter {
    #[default]
    Vga,
    Vbe,
}
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
enum Format {
    #[default]
    Le,
    LeWithAlias,
    X32,
    Virtua,
}
impl Extender {
    pub(super) fn virtua() -> Self {
        Self {
            format: Format::Virtua,
            timer: Some(0x306fd),
            ..Self::default()
        }
    }
    pub(super) fn is_virtua(&self) -> bool {
        matches!(self.format, Format::Virtua)
    }
    pub(super) fn x32() -> Self {
        Self {
            format: Format::X32,
            ..Self::default()
        }
    }
    pub(super) fn is_x32(&self) -> bool {
        matches!(self.format, Format::X32 | Format::Virtua)
    }
    pub(super) fn bases(&self) -> &'static [(u16, u32)] {
        match self.format {
            Format::LeWithAlias => &BASES,
            Format::Le | Format::X32 | Format::Virtua => &BASES[1..],
        }
    }
    pub(super) fn base(&self, selector: u16) -> u32 {
        self.bases()
            .iter()
            .find(|&&(s, _)| s == selector)
            .map_or(0, |&(_, base)| base)
    }
}
#[derive(Clone, Debug, Copy, serde::Serialize, serde::Deserialize)]
pub(super) struct Callback {
    pub(super) cs: u16,
    pub(super) ip: u32,
    pub(super) mask: u16,
}
// Watcom uses a 16-bit alias for the third object's far pointers.
const ALIAS: (u16, u32) = (0x4b, 0x1e0000);
pub(super) const BASES: [(u16, u32); 4] = [
    ALIAS,
    (PSP_SEL, PSP as u32 * 16),
    (ENV_SEL, (PSP - 16) as u32 * 16),
    (DOS_SEL, DOS_SEG * 16),
];

pub(super) fn stub(exe: &[u8]) -> Result<&[u8], Halt> {
    let pages = usize::from(word(exe, 4)?);
    let last = usize::from(word(exe, 2)?);
    if pages == 0 || last >= 512 {
        return Err(Halt::Crashed);
    }
    exe.get(..pages * 512 - (512 - last) % 512)
        .ok_or(Halt::Crashed)
}
fn number(b: &[u8], at: usize) -> Result<usize, Halt> {
    let bytes = b
        .get(at..)
        .and_then(|b| b.first_chunk())
        .ok_or(Halt::Crashed)?;
    Ok(u32::from_le_bytes(*bytes) as usize)
}
fn sub(bytes: &[u8], offset: usize) -> Result<&[u8], Halt> {
    bytes.get(offset..).ok_or(Halt::Crashed)
}
struct Object {
    base: usize,
    size: usize,
    first: usize,
    pages: usize,
}
impl Object {
    fn parse(entry: &[u8]) -> Result<Self, Halt> {
        let size = number(entry, 0)?;
        let base = number(entry, 4)?
            .checked_add(0x100000)
            .ok_or(Halt::Crashed)?;
        let first = number(entry, 12)?.checked_sub(1).ok_or(Halt::Crashed)?;
        let pages = number(entry, 16)?;
        if !(CODE as usize..MAX_RAM).contains(&base)
            || size > MAX_RAM - base
            || pages > size.div_ceil(PAGE)
            || first > MAX_RAM / PAGE
        {
            return Err(Halt::Crashed);
        }
        Ok(Self {
            base,
            size,
            first,
            pages,
        })
    }
}
struct Image<'a> {
    objects: &'a [Object],
    pages: &'a [u8],
    map: &'a [u8],
    offsets: &'a [u8],
    fixups: &'a [u8],
    last: usize,
}
impl Image<'_> {
    fn load(&self, ram: &mut [u8]) -> Result<(), Halt> {
        let total: usize = self.objects.iter().map(|o| o.pages).sum();
        for object in self.objects {
            for i in 0..object.pages {
                let p = object.first + i;
                let entry = number(self.map, 4 * p)?;
                // LE page indices are big endian 24-bit values followed by a flags byte.
                if (entry as u32).swap_bytes() != ((p as u32 + 1) << 8) {
                    return Err(Halt::Refused);
                }
                let bytes = if p + 1 == total { self.last } else { PAGE };
                let dst = object.base + i * PAGE;
                let data = sub(self.pages, p * PAGE)?
                    .get(..bytes)
                    .ok_or(Halt::Crashed)?;
                ram.get_mut(dst..dst + bytes)
                    .ok_or(Halt::Crashed)?
                    .copy_from_slice(data);
            }
        }
        for object in self.objects {
            for i in 0..object.pages {
                let p = object.first + i;
                let start = number(self.offsets, 4 * p)?;
                let end = number(self.offsets, 4 * p + 4)?;
                let mut records = self.fixups.get(start..end).ok_or(Halt::Crashed)?;
                while !records.is_empty() {
                    let [kind, flags, lo, hi, index, ..] = *records else {
                        return Err(Halt::Refused);
                    };
                    let index = usize::from(index.checked_sub(1).ok_or(Halt::Crashed)?);
                    let target = self.objects.get(index).ok_or(Halt::Crashed)?;
                    let delta = i16::from_le_bytes([lo, hi]);
                    let at = (i * PAGE)
                        .checked_add_signed(delta.into())
                        .ok_or(Halt::Crashed)?;
                    let data = ram
                        .get_mut(object.base..object.base + object.size)
                        .ok_or(Halt::Crashed)?;
                    let slot = data.get_mut(at..).ok_or(Halt::Crashed)?;
                    let bytes = match (kind, flags) {
                        (7, 0 | 16) => {
                            let offset = if flags == 0 {
                                u32::from(word(records, 5)?)
                            } else {
                                number(records, 5)? as u32
                            };
                            let value = (target.base as u32)
                                .checked_add(offset)
                                .ok_or(Halt::Crashed)?;
                            slot.get_mut(..4)
                                .ok_or(Halt::Crashed)?
                                .copy_from_slice(&value.to_le_bytes());
                            if flags == 0 { 7 } else { 9 }
                        }
                        (2 | 0x12 | 5, 0) => {
                            let value = match (kind, index) {
                                (2, 0) => 0x1b,
                                (2, i) if i + 1 == self.objects.len() => 0x23,
                                (0x12, 2) if target.base == ALIAS.1 as usize => ALIAS.0,
                                (5, 2) if target.base == ALIAS.1 as usize => word(records, 5)?,
                                _ => return Err(Halt::Refused),
                            };
                            slot.get_mut(..2)
                                .ok_or(Halt::Crashed)?
                                .copy_from_slice(&value.to_le_bytes());
                            if kind == 5 { 7 } else { 5 }
                        }
                        _ => return Err(Halt::Refused),
                    };
                    records = sub(records, bytes)?;
                }
            }
        }
        Ok(())
    }
}
impl Wide {
    /// Dispatch INT 33h mouse motion and left button events. SI and DI count
    /// relative motion since initialisation, independent of screen clipping.
    pub fn mouse_event(
        &mut self,
        dx: i16,
        dy: i16,
        down: bool,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.restore()?;
        let callback = self.callback.ok_or(Halt::Refused)?;
        let event = if self.mouse.down == down {
            1
        } else if down {
            2
        } else {
            4
        };
        self.mouse = super::Mouse {
            x: dx as u16,
            y: dy as u16,
            down,
        };
        if callback.mask & event == 0 {
            return Ok(());
        }
        let saved = self.r;
        let seg = self.seg;
        let flags = self.flags;
        let origin = match self.mode {
            Mode::Flat(_) => CODE,
            Mode::Real(_) | Mode::Resident => super::addr(super::LOAD, 0),
        };
        let resume = self.code().checked_sub(origin).ok_or(Halt::Crashed)?;
        self.push(u32::from(seg[super::CS]), self.width())?;
        self.push(self.ip, self.width())?;
        self.seg[super::CS] = callback.cs;
        self.r[AX] = event.into();
        self.r[BX] = u32::from(down);
        self.r[CX] = u32::from(self.mouse.x);
        self.r[DX] = u32::from(self.mouse.y);
        self.r[SI] = self.r[CX];
        self.r[DI] = self.r[DX];
        self.ip = callback.ip;
        if !self.run(HZ / 8, Some(resume), stop)? || self.r[SP] != saved[SP] {
            return Err(Halt::Refused);
        }
        self.r = saved;
        self.seg = seg;
        self.flags = flags;
        Ok(())
    }
    pub(super) fn map_le(&mut self, exe: &[u8]) -> Result<(), Halt> {
        let h = sub(exe, number(exe, 60)?)?;
        let count = number(h, 68)?;
        if !h.starts_with(b"LE\0\0")
            || number(h, 40)? != PAGE
            || !matches!(count, 2 | 4)
            || number(h, 24)? != 1
            || number(h, 32)? != count
        {
            return Err(Halt::Refused);
        }
        let table = sub(h, number(h, 64)?)?;
        let objects = (0..count)
            .map(|i| Object::parse(sub(table, 24 * i)?))
            .collect::<Result<Vec<_>, Halt>>()?;
        let code = objects.first().ok_or(Halt::Crashed)?;
        let data = objects.last().ok_or(Halt::Crashed)?;
        let entry = number(h, 28)?;
        let stack = number(h, 36)?;
        let pages = number(h, 20)?;
        let last = number(h, 44)?;
        if code.base != CODE as usize
            || entry >= code.size
            || stack > data.size
            || code.first != 0
            || objects.windows(2).any(|w| {
                w[1].base < w[0].base + w[0].size.max(w[0].pages * PAGE)
                    || w[1].first != w[0].first + w[0].pages
            })
            || data.first + data.pages != pages
            || last > PAGE
        {
            return Err(Halt::Crashed);
        }
        let image = Image {
            objects: &objects,
            pages: sub(exe, number(h, 128)?)?,
            map: sub(h, number(h, 72)?)?,
            offsets: sub(h, number(h, 104)?)?,
            fixups: sub(h, number(h, 108)?)?,
            last: if last == 0 { PAGE } else { last },
        };
        let end = data.base + data.size;
        let Mode::Flat(ext) = &mut self.mode else {
            return Err(Halt::Refused);
        };
        if count == 4 {
            ext.format = Format::LeWithAlias;
        }
        ext.heap = end.next_multiple_of(PAGE);
        self.pc.mem.grow(ext.heap)?;
        // Watcom tests the ROM date syntax to select IBM PC keyboard services.
        self.pc.mem.ram[0xffff5..0xffffd].copy_from_slice(b"01/01/93");
        self.pc.mem.ram[TIMER_RETURN as usize] = 0xcf;
        image.load(&mut self.pc.mem.ram)?;
        self.ip = CODE + entry as u32;
        self.seg = [PSP_SEL, 0x1b, 0x23, 0x23, 0, 0];
        self.r = [0; 8];
        self.r[SP] = (data.base + stack) as u32;
        let psp = ext.base(PSP_SEL);
        self.write(psp + 0x2c, Word, u32::from(ENV_SEL))
    }
    pub(super) fn timer(&mut self) -> Result<(), Halt> {
        let Mode::Flat(ext) = &self.mode else {
            return Ok(());
        };
        let Some(ip) = ext.timer else { return Ok(()) };
        self.protected_irq(ip)
    }
    pub(super) fn protected_irq(&mut self, ip: u32) -> Result<(), Halt> {
        self.push(u32::from(self.flags), super::Long)?;
        self.push(u32::from(self.seg[super::CS]), super::Long)?;
        self.push(self.ip, super::Long)?;
        self.flags &= !super::INTERRUPT;
        self.ip = ip;
        Ok(())
    }
    fn allocate(&mut self) -> Result<(), Halt> {
        let Mode::Flat(ext) = &mut self.mode else {
            return Err(Halt::Refused);
        };
        let n = ((self.r[BX] << 16) | (self.r[CX] & 65535)) as usize;
        // Watcom probes available memory by repeatedly allocating and freeing
        // successively larger blocks. Keep the high-water mark in the RAM image.
        let mut start = ext.heap;
        for (&base, &limit) in &ext.blocks {
            if base.saturating_sub(start) >= n {
                break;
            }
            start = limit;
        }
        if n == 0 || n > MAX_RAM.saturating_sub(start) {
            self.mark(CARRY, true);
            self.r[AX] = 0x8012;
            return Ok(());
        }
        let end = (start + n).next_multiple_of(PAGE);
        if end > self.pc.mem.ram.len() {
            self.pc.mem.grow(end)?;
        }
        if matches!(ext.format, Format::LeWithAlias) {
            ext.blocks.insert(start, end);
        } else {
            ext.heap = end;
        }
        self.r[BX] = (start >> 16) as u32;
        self.r[CX] = start as u32 & 65535;
        self.r[SI] = self.r[BX];
        self.r[DI] = self.r[CX];
        Ok(())
    }
    // Both the DPMI frame and the real-mode BIOS use ES:DI for the buffer.
    fn vbe_info(&mut self, regs: u32, op: u32) -> Result<(), Halt> {
        let segment = self.read(regs.checked_add(34).ok_or(Halt::Crashed)?, Word)?;
        let ptr = segment * 16 + self.read(regs, Word)?;
        self.vbe_buffer(ptr, op, PACKED_VGA)
    }

    pub(super) fn call_window(&mut self) -> Result<(), Halt> {
        // The window function is a FAR call, with no saved flags.
        self.ip = self.pop(Word)?;
        self.seg[super::CS] = self.pop(Word)? as u16;
        self.set(AX, Word, self.window_status());
        Ok(())
    }

    fn window_status(&self) -> u32 {
        if self.r[BX] & 0xffff <= 1 {
            0x4f
        } else {
            0x14f
        }
    }

    pub(super) fn video_service(&mut self) -> Result<bool, Halt> {
        match (self.r[AX] >> 8) as u8 {
            super::SET_CURSOR | super::WRITE_CHARACTER => return Ok(true),
            0x4f if self.has_vbe() => (),
            _ => return Ok(false),
        }
        let status = match self.r[AX] & 0xffff {
            0x4f01 if !matches!(self.r[CX] & 0xffff, PACKED_VGA | PACKED_400) => 0x14f,
            op @ (0x4f00 | 0x4f01) => {
                let ptr = super::addr(self.seg[ES], self.r[DI] as u16);
                self.vbe_buffer(ptr, op, self.r[CX] & 0xffff)?;
                0x4f
            }
            // The headless BIOS has no framebuffer to remap.
            0x4f02 if matches!(self.r[BX] & 0x3fff, PACKED_VGA | PACKED_400) => 0x4f,
            0x4f05 => self.window_status(),
            _ => 0x14f,
        };
        self.set(AX, Word, status);
        Ok(true)
    }

    fn vbe_buffer(&mut self, ptr: u32, op: u32, mode: u32) -> Result<(), Halt> {
        let real = matches!(self.mode, Mode::Real(_));
        if op == 0x4f00 {
            self.write(ptr, super::Long, u32::from_le_bytes(*b"VESA"))?;
            self.write(ptr + 4, Word, 0x102)?;
            self.write(ptr + 6, super::Long, 0xc0000040)?;
            self.write(ptr + 14, super::Long, 0xc0000000)?;
            self.write(ptr + 18, Word, 16)?;
            self.write(0xc0000, Word, PACKED_VGA)?;
            if real {
                self.write(0xc0002, Word, PACKED_400)?;
            }
            self.write(if real { 0xc0004 } else { 0xc0002 }, Word, 0xffff)?;
        } else {
            let window = if real {
                (u32::from(super::BIOS) << 16) | VBE_WINDOW
            } else {
                0
            };
            self.write(ptr + 12, super::Long, window)?;
            for (offset, value) in [
                (0, 0x1b),
                (2, 7),
                (4, 64),
                (6, 64),
                (8, 0xa000),
                (16, 640),
                (18, 640),
                (20, if mode == PACKED_400 { 400 } else { 480 }),
                (24, 0x0801),
                (26, 0x0405),
            ] {
                self.write(ptr + offset, Word, value)?;
            }
        }
        Ok(())
    }
    /// Select a packed-pixel VESA adapter for a driver that needs SVGA.
    pub fn enable_vbe(&mut self) -> Result<(), Halt> {
        if matches!(self.mode, Mode::Resident) {
            return Err(Halt::Refused);
        }
        self.video = Adapter::Vbe;
        Ok(())
    }
    pub(super) fn has_vbe(&self) -> bool {
        matches!(self.video, Adapter::Vbe)
    }
    fn dpmi(&mut self) -> Result<(), Halt> {
        match self.r[AX] as u16 {
            6 => {
                let Mode::Flat(ext) = &self.mode else {
                    return Err(Halt::Refused);
                };
                let b = ext.base(self.r[BX] as u16);
                self.r[CX] = b >> 16;
                self.r[DX] = b & 65535;
            }
            0x100 if self.r[BX] as u16 <= 0x1000 => {
                self.r[AX] = DOS_SEG;
                self.r[DX] = u32::from(DOS_SEL);
            }
            0x101 => {}
            0x500 => {
                let at = self.linear(ES, self.r[DI]);
                let free = MAX_RAM.saturating_sub(self.pc.mem.ram.len()) as u32;
                for j in 0..12 {
                    self.write(
                        at.checked_add(j * 4).ok_or(Halt::Crashed)?,
                        super::Long,
                        match j {
                            0 => free,
                            1..=8 => free / 4096,
                            _ => u32::MAX,
                        },
                    )?;
                }
            }
            0x300 if self.r[BX] as u8 == 0x10 => {
                let at = self.linear(ES, self.r[DI]);
                let ax = at.checked_add(28).ok_or(Halt::Crashed)?;
                match self.read(ax, Word)? {
                    // The original flat profiles depend on the legacy VGA adapter.
                    0x4f00 | 0x4f01 if !self.has_vbe() => self.write(ax, Word, 0x14f)?,
                    0x4f01 if self.read(at + 24, Word)? != PACKED_VGA => {
                        self.write(ax, Word, 0x14f)?;
                    }
                    op @ (0x4f00 | 0x4f01) => {
                        self.vbe_info(at, op)?;
                        self.write(ax, Word, 0x4f)?;
                    }
                    0x1012 => {}
                    _ => return Err(Halt::Refused),
                }
            }
            0x501 => self.allocate()?,
            // Comet selects its hash table size by probing DPMI services.
            // Retain the fixed allocation order of the flat DOS profile.
            0x502 if self.reuses_blocks() => {
                let Mode::Flat(ext) = &mut self.mode else {
                    return Err(Halt::Refused);
                };
                let handle = (self.r[SI] << 16 | (self.r[DI] & 65535)) as usize;
                if ext.blocks.remove(&handle).is_none() {
                    self.mark(CARRY, true);
                    self.r[AX] = 0x8023;
                }
            }
            // Guest pages are always resident. Locking does not cause host allocation.
            0x600 | 0x601 => {}
            _ => {
                self.mark(CARRY, true);
                self.r[AX] = 0x8001;
            }
        }
        Ok(())
    }
    fn reuses_blocks(&self) -> bool {
        matches!(&self.mode, Mode::Flat(ext) if matches!(ext.format, Format::LeWithAlias))
    }
    fn dos32(&mut self, ah: u8) -> Result<(), Halt> {
        let buf = self.linear(DS, self.r[DX]) as usize;
        match ah {
            7 | 8 => self.r[AX] = u32::from(self.pc.console_byte()?),
            0xb => self.r[AX] = if self.pc.keys.is_empty() { 0 } else { 255 },
            0x19 => self.r[AX] = 2,
            0x1a => self.pc.transfer_area = super::super::fcb::TransferArea::Flat(buf),
            0x2a => {
                self.r[CX] = 2002;
                self.r[DX] = 0x201;
                self.r[AX] = 5;
            }
            0x2c => {
                let time = super::super::DosTime::at(self.cycles());
                self.r[CX] = u32::from(time.hours_minutes);
                self.r[DX] = u32::from(time.seconds_hundredths);
            }
            0x30 => self.r[AX] = 6,
            0x25 if matches!(self.r[AX] as u8, 8 | 0x1c) => {
                if let Mode::Flat(ext) = &mut self.mode {
                    ext.timer = (buf != TIMER_RETURN as usize).then_some(buf as u32);
                }
            }
            0x35 if matches!(self.r[AX] as u8, 8 | 0x1c) => {
                if let Mode::Flat(ext) = &self.mode {
                    self.r[BX] = ext.timer.unwrap_or(TIMER_RETURN);
                    self.seg[ES] = self.seg[super::CS];
                }
            }
            0x35 => {
                self.r[BX] = 0;
                self.seg[ES] = 0;
            }
            _ => return self.file32(ah, buf),
        }
        Ok(())
    }
    fn file32(&mut self, ah: u8, buf: usize) -> Result<(), Halt> {
        let handle = self.r[BX] as u16;
        match ah {
            0x3c => {
                let path = self.ram().get(buf..).ok_or(Halt::Crashed)?;
                let n = path
                    .iter()
                    .take(128)
                    .position(|x| *x == 0)
                    .ok_or(Halt::Crashed)?;
                self.scratch = Some(super::Scratch {
                    path: path[..n].to_vec(),
                    data: bytes::Bytes::new(),
                });
                self.r[AX] = 6;
            }
            0x40 => self.r[AX] = self.r[CX],
            0x43 if self.r[AX] as u8 == 0 => {
                let mut flags = 0;
                self.pc.open(ah, buf, &mut flags)?;
                if flags & CARRY == 0 {
                    self.r[CX] = self.pc.cpu.regs[CX].into();
                } else {
                    self.r[AX] = self.pc.cpu.regs[AX].into();
                    self.mark(CARRY, true);
                }
            }
            0x3d | 0x4e => {
                if ah == 0x3d
                    && let Some(s) = &self.scratch
                    && let Some(path) = self.ram().get(buf..)
                    && path
                        .get(..s.path.len())
                        .is_some_and(|p| p.eq_ignore_ascii_case(&s.path))
                    && path.get(s.path.len()) == Some(&0)
                {
                    self.r[AX] = 6;
                    self.pc.readers.insert(
                        6,
                        super::super::Reader {
                            data: s.data.clone(),
                            offset: 0,
                        },
                    );
                    return Ok(());
                }
                let mut flags = 0;
                self.pc.open(ah, buf, &mut flags)?;
                self.r[AX] = self.pc.cpu.regs[AX].into();
                self.mark(CARRY, flags & CARRY != 0);
            }
            0x3e => {
                self.pc.readers.remove(&handle);
            }
            0x3f => {
                let Some(r) = self.pc.readers.get_mut(&handle) else {
                    // DOS returns error 6 when a program reuses a closed handle.
                    self.mark(CARRY, true);
                    self.r[AX] = 6;
                    return Ok(());
                };
                let b = self.pc.mem.edit(buf, self.r[CX] as usize)?;
                self.r[AX] = r.read(b) as u32;
            }
            0x42 => {
                if let Some(r) = self.pc.readers.get_mut(&handle) {
                    let distance = if matches!(&self.mode,Mode::Flat(ext) if ext.is_x32()) {
                        self.r[CX] << 16 | (self.r[DX] & 65535)
                    } else {
                        self.r[DX]
                    };
                    r.seek(self.r[AX] as u8, distance as i32)?;
                    self.r[AX] = r.offset as u32;
                    self.r[DX] = self.r[AX] >> 16;
                } else {
                    self.mark(CARRY, true);
                    self.r[AX] = 6;
                }
            }
            0x44 => self.r[DX] = if handle < 5 { 0x80d3 } else { 0 },
            0x51 | 0x62 => self.r[BX] = u32::from(PSP_SEL),
            // DOS/4G signature used to select flat addressing for VGA.
            0xff => self.r[AX] = 0x4734ffff,
            0x4c => return Err(Halt::Crashed),
            _ => {
                self.mark(CARRY, true);
                self.r[AX] = 1;
            }
        }
        Ok(())
    }
    pub(super) fn protected(&mut self, v: u8) -> Result<(), Halt> {
        if matches!(&self.mode,Mode::Flat(ext) if ext.is_x32())
            && v == 0x21
            && self.x32_service()?
        {
            return Ok(());
        }
        self.interrupt32(v)
    }
    pub(super) fn interrupt32(&mut self, v: u8) -> Result<(), Halt> {
        let a = self.r[AX] as u16;
        let ah = (a >> 8) as u8;
        self.mark(CARRY, false);
        match (v, ah) {
            (0x21, _) => self.dos32(ah)?,
            (0x31, _) => self.dpmi()?,
            (0x10, 0) => self.write(0x449, Byte, u32::from(a & 127))?,
            (0x10, 0x4f) if self.has_vbe() && matches!(a as u8, 2 | 5) => self.r[AX] = 0x4f,
            (0x10, 0x0f) => {
                self.r[AX] = 0x5000 + self.read(0x449, Byte)?;
                self.r[BX] = 0;
            }
            (0x10, 0x11) => {
                self.r[DX] = 24;
                self.r[CX] = 16;
            }
            (0x10, 0x12) => {
                self.r[BX] = 3;
                self.r[CX] = 9;
            }
            (0x10, 0x1a) => {
                self.r[AX] = 0x1a;
                self.r[BX] = 8;
            }
            (0x16, 2 | 0x12) => self.r[AX] = 0,
            (0x16, 1 | 0x11 | 0 | 0x10) => {
                if let Some(&k) = self.pc.keys.front() {
                    self.r[AX] = k.into();
                    self.mark(super::ZERO, false);
                    if ah & 1 == 0 {
                        self.pc.keys.pop_front();
                    }
                } else if ah & 1 != 0 {
                    self.mark(super::ZERO, true);
                } else {
                    return Err(Halt::Refused);
                }
            }
            (0x1a, 0) => {
                self.r[CX] = 0;
                self.r[DX] = (self.cycles() / TICK) as u32;
                self.r[AX] = 0;
            }
            (0x10 | 0x2f, _) => {}
            (0x33, _) => match a {
                0 => {
                    self.r[AX] = 0xffff;
                    self.r[BX] = 2;
                }
                3 | 5 | 6 => {
                    self.r[BX] = u32::from(self.mouse.down && (a == 3 || self.r[BX] as u16 == 0));
                    self.r[AX] = u32::from(self.mouse.down);
                    self.r[CX] = self.mouse.x.into();
                    self.r[DX] = self.mouse.y.into();
                }
                0xc => {
                    let mask = self.r[CX] as u16;
                    self.callback = (mask != 0).then_some(Callback {
                        cs: self.seg[super::CS],
                        ip: self.r[DX],
                        mask,
                    });
                }
                _ => {}
            },
            _ => return Err(Halt::Refused),
        }
        Ok(())
    }
}
