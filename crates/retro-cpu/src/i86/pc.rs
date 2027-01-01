//! DOS on the V20 and the 386 subset in `wide`. The host supplies the BIOS and DOS
//! services at their interrupt vectors. Guest handlers can save and chain those vectors.
//! No host filesystem or graphics output.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

use super::{AX, BX, Bus, CARRY, CS, CX, DS, DX, ES, Halt, SP, SS, V20, ZERO};
use crate::arm::{Pages, Spare};

mod ems;
mod find;
#[cfg(feature = "i386-jit")]
mod marks;
pub mod wide;

const PSP: u16 = 0x1000;
const LOAD: u16 = PSP + 16;
const BIOS: u16 = 0xf000;
const SHIFT_FLAGS: u32 = 0x417;
const TOP: u16 = 0xa000;
/// A virtual clock for the DOS timer and the opponent's time budget.
pub const HZ: u64 = 8_000_000;
const TICK: u64 = HZ * 65536 / 1_193_182;

struct DosTime {
    hours_minutes: u16,
    seconds_hundredths: u16,
}

impl DosTime {
    const PERIOD: u64 = HZ / 100;

    fn at(cycles: u64) -> Self {
        let t = cycles / Self::PERIOD;
        Self {
            hours_minutes: (((t / 360000 % 24) << 8) | (t / 6000 % 60)) as u16,
            seconds_hundredths: (((t / 100 % 60) << 8) | (t % 100)) as u16,
        }
    }
}

fn addr(seg: u16, off: u16) -> u32 {
    (u32::from(seg) * 16 + u32::from(off)) & super::ADDRESS_MASK
}

#[derive(Clone, Debug)]
struct Memory {
    ram: Vec<u8>,
    ems: Option<Box<ems::Manager>>,
    #[cfg(feature = "i386-jit")]
    marks: marks::Marks,
    pages: Pages,
    // Keep one contiguous PSRAM allocation across all plies. A fresh
    // allocation after the first snapshot can fail due to fragmentation.
    spare: Arc<Mutex<Spare>>,
    retrace: u8,
    keyboard: u8,
    key_pending: bool,
}

// The V20 never executes translated code. Keep the validation table
// out of its instruction loop and compare its small RAM at snapshot time.
struct V20Bus<'a>(&'a mut Memory);

impl Bus for V20Bus<'_> {
    fn interrupt_ack(&mut self) -> u8 {
        self.0.interrupt_ack()
    }

    fn read(&mut self, a: u32) -> u8 {
        self.0.read(a)
    }

    fn write(&mut self, a: u32, v: u8) {
        self.0.store_byte(a, v);
    }

    fn fetch(&mut self, a: u32) -> u8 {
        self.0.fetch(a)
    }

    fn input(&mut self, port: u16) -> u8 {
        self.0.input(port)
    }
}

impl Bus for Memory {
    fn interrupt_ack(&mut self) -> u8 {
        if std::mem::take(&mut self.key_pending) {
            return 9;
        }
        // The BIOS timer dispatches the user's INT 1Ch handler once per tick.
        0x1c
    }

    fn read(&mut self, a: u32) -> u8 {
        self.ram.get(a as usize).copied().unwrap_or(0xff)
    }
    fn write(&mut self, a: u32, v: u8) {
        #[cfg(feature = "i386-jit")]
        self.marks.store(a);
        self.store_byte(a, v);
    }
    fn fetch(&mut self, a: u32) -> u8 {
        // IRET from each emulated service, using the guest's own interrupt frame.
        if (0xf0000..0xf0100).contains(&a) {
            0xcf
        } else {
            self.read(a)
        }
    }
    fn input(&mut self, port: u16) -> u8 {
        // Turbo Pascal waits for the retrace edges before writing to CGA memory.
        if port == 0x60 {
            self.keyboard
        } else if port == 0x3da {
            self.retrace ^= 9;
            self.retrace
        } else {
            0
        }
    }
}

/// A read-only file of the verified set.
#[derive(Clone, Debug)]
pub struct File {
    pub name: &'static str,
    pub data: bytes::Bytes,
}

impl File {
    // The verified files have unique DOS basenames, including those in subdirectories.
    // HIARCS requests egascreen.bin, stored under its 8.3 name EGASCREE.BIN.
    fn matches(&self, path: &[u8]) -> bool {
        let Some(name) = path.rsplit(|&b| matches!(b, b'\\' | b'/' | b':')).next() else {
            return false;
        };
        let name = name.trim_ascii_end();
        if let Some(dot) = name.iter().position(|&b| b == b'.') {
            let Some((stem, ext)) = self.name.split_once('.') else {
                return false;
            };
            // DOS truncates both parts of an 8.3 name. Rebel 8 appends
            // a fourth character when reopening its CHS and EXE files.
            let suffix = &name[dot + 1..];
            stem.as_bytes().eq_ignore_ascii_case(&name[..dot.min(8)])
                && ext
                    .as_bytes()
                    .eq_ignore_ascii_case(&suffix[..suffix.len().min(3)])
        } else {
            self.name.as_bytes().eq_ignore_ascii_case(name)
        }
    }
}

#[derive(Clone, Debug)]
struct Reader {
    data: bytes::Bytes,
    offset: usize,
}

impl Reader {
    fn seek(&mut self, origin: u8, distance: i32) -> Result<(), Halt> {
        let start = match origin {
            0 => 0,
            1 => self.offset,
            2 => self.data.len(),
            _ => return Err(Halt::Crashed),
        };
        self.offset = start
            .checked_add_signed(distance as isize)
            .filter(|&p| u32::try_from(p).is_ok())
            .ok_or(Halt::Crashed)?;
        Ok(())
    }

    fn read(&mut self, buf: &mut [u8]) -> usize {
        // DOS permits seeking past EOF. A read there returns zero bytes
        // and leaves the cursor in place for the next relative seek.
        let Some(source) = self.data.get(self.offset..) else {
            return 0;
        };
        let len = source.len().min(buf.len());
        buf[..len].copy_from_slice(&source[..len]);
        self.offset += len;
        len
    }
}

#[derive(Clone, Debug)]
pub struct Pc {
    cpu: V20,
    mem: Memory,
    cycles: u64,
    keys: VecDeque<u16>,
    files: Arc<[File]>,
    readers: BTreeMap<u16, Reader>,
    transfer_area: usize,
    ega_switches: Option<u16>,
    blocks: Blocks,
}

/// DOS conventional memory in paragraphs, including space for a control block
/// immediately before every allocation. The program initially owns all of it.
#[derive(Clone, Debug)]
struct Blocks(BTreeMap<u16, u16>);

impl Blocks {
    fn service(&mut self, ah: u8, c: &mut V20, flags: &mut u16) {
        let segment = c.sregs[ES];
        if ah != 0x48 && !self.0.contains_key(&segment) {
            c.regs[AX] = 9;
            *flags |= CARRY;
        } else if ah == 0x49 {
            self.0.remove(&segment);
        } else {
            let resize = (ah == 0x4a).then_some(segment);
            match self.reserve(resize, c.regs[BX]) {
                Ok(base) => c.regs[AX] = base,
                Err(largest) => {
                    c.regs[BX] = largest;
                    c.regs[AX] = 8;
                    *flags |= CARRY;
                }
            }
        }
    }

    fn reserve(&mut self, resize: Option<u16>, size: u16) -> Result<u16, u16> {
        let mut start = resize.unwrap_or(PSP);
        let mut largest = 0;
        // Find the first gap, or only the gap after the specified block for resize.
        for (&segment, &length) in self.0.iter().chain(std::iter::once((&TOP, &0))) {
            if resize.is_some_and(|base| segment <= base) {
                continue;
            }
            let available = (segment - u16::from(segment != TOP)).saturating_sub(start);
            if size > 0 && available >= size {
                self.0.insert(start, size);
                return Ok(start);
            }
            largest = largest.max(available);
            if resize.is_some() {
                break;
            }
            // Blocks end at or below TOP, well within a segment number.
            start = segment + length + 1;
        }
        Err(largest)
    }
}

fn word(bytes: &[u8], at: usize) -> Result<u16, Halt> {
    let b = bytes
        .get(at..)
        .and_then(|b| b.first_chunk::<2>())
        .ok_or(Halt::Crashed)?;
    Ok(u16::from_le_bytes(*b))
}

impl Memory {
    fn store_byte(&mut self, a: u32, v: u8) {
        if let Some(b) = self.ram.get_mut(a as usize) {
            *b = v;
            self.written(a as usize, 1);
        }
    }

    fn copy_within(&mut self, from: usize, to: usize, len: usize) -> Result<(), Halt> {
        let end = from
            .checked_add(len)
            .filter(|&n| n <= self.ram.len())
            .ok_or(Halt::Crashed)?;
        self.edit(to, len)?;
        self.ram.copy_within(from..end, to);
        Ok(())
    }

    // DOS, BIOS and FPU transfers can span many physical buckets.
    fn edit(&mut self, start: usize, len: usize) -> Result<&mut [u8], Halt> {
        let end = start.checked_add(len).ok_or(Halt::Crashed)?;
        let bytes = self.ram.get_mut(start..end).ok_or(Halt::Crashed)?;
        #[cfg(feature = "i386-jit")]
        self.marks.edit(start..end);
        Ok(bytes)
    }

    // A geometrically growing Vec can temporarily need twice the RAM the
    // guest requests. Refuse a DOS allocation if no contiguous block fits.
    fn grow(&mut self, size: usize) -> Result<(), Halt> {
        let more = size.checked_sub(self.ram.len()).ok_or(Halt::Crashed)?;
        self.ram
            .try_reserve_exact(more)
            .map_err(|_| Halt::Refused)?;
        self.ram.resize(size, 0);
        Ok(())
    }

    fn image(&mut self, exe: &[u8], load: u16, fix: u16) -> Result<(), Halt> {
        if !exe.starts_with(b"MZ") || exe.len() < 28 {
            return Err(Halt::Crashed);
        }
        let header = usize::from(word(exe, 8)?) * 16;
        let base = usize::from(load) * 16;
        let last = usize::from(word(exe, 2)?);
        let pages = usize::from(word(exe, 4)?);
        if header < 28 || last != exe.len() % 512 || pages != exe.len().div_ceil(512) {
            return Err(Halt::Crashed);
        }
        let body = exe.get(header..).ok_or(Halt::Crashed)?;
        if base
            .checked_add(body.len())
            .is_none_or(|end| end > usize::from(TOP) * 16)
        {
            return Err(Halt::Crashed);
        }
        self.edit(base, body.len())?.copy_from_slice(body);
        let table = usize::from(word(exe, 24)?);
        // All header fields are words. Even the largest segment plus offset fits in 21 bits.
        let relocations = exe[..header]
            .get(table..)
            .ok_or(Halt::Crashed)?
            .get(..usize::from(word(exe, 6)?) * 4)
            .ok_or(Halt::Crashed)?;
        for slot in relocations.as_chunks::<4>().0 {
            let at = usize::from(word(slot, 0)?) + 16 * usize::from(word(slot, 2)?);
            let fixed = word(body, at)?.wrapping_add(fix);
            self.write_word((base + at) as u32, fixed);
        }
        Ok(())
    }
}

impl Pc {
    /// Load the initial MZ image and set up its PSP and interrupt table.
    pub fn load(exe: &[u8], files: Arc<[File]>) -> Result<Self, Halt> {
        let mut pc = Self::blank(files);
        pc.mem.image(exe, LOAD, LOAD)?;
        let size = exe.len() - usize::from(word(exe, 8)?) * 16;
        // Packed programs can start at PSP:0100. Relocate CS as a word,
        // then require the resulting address to be in the loaded body.
        let cs = LOAD.wrapping_add(word(exe, 22)?);
        let ip = word(exe, 20)?;
        let entry = addr(cs, ip)
            .checked_sub(addr(LOAD, 0))
            .ok_or(Halt::Crashed)? as usize;
        if entry >= size || size + usize::from(word(exe, 10)?) * 16 > usize::from(TOP - LOAD) * 16 {
            return Err(Halt::Crashed);
        }
        pc.cpu.sregs = [PSP, cs, LOAD.wrapping_add(word(exe, 14)?), PSP];
        pc.cpu.ip = ip;
        pc.cpu.regs[SP] = word(exe, 16)?;
        Ok(pc)
    }

    fn blank(files: Arc<[File]>) -> Self {
        let mut mem = Memory {
            ram: vec![0; usize::from(TOP) * 16],
            ems: None,
            #[cfg(feature = "i386-jit")]
            marks: marks::Marks::default(),
            pages: Pages::default(),
            spare: Arc::default(),
            retrace: 0,
            keyboard: 0,
            key_pending: false,
        };
        for n in 0..256 {
            mem.write_word(n * 4, n as u16);
            mem.write_word(n * 4 + 2, BIOS);
        }
        mem.write_word(addr(PSP, 2), TOP);
        mem.write_word(addr(PSP, 0x2c), PSP - 16);
        mem.write(addr(PSP, 0x81), 13);
        mem.write_word(0x413, TOP / 64);
        mem.write(0x449, 3);
        mem.write_word(0x44a, 80);
        mem.write_word(0x463, 0x3d4);
        mem.write_word(0x41a, 0x1e);
        mem.write_word(0x41c, 0x1e);
        let mut cpu = V20::new();
        cpu.iflag = true;
        Self {
            cpu,
            mem,
            cycles: 0,
            keys: VecDeque::new(),
            files,
            readers: BTreeMap::new(),
            transfer_area: addr(PSP, 0x80) as usize,
            ega_switches: None,
            blocks: Blocks([(PSP, TOP - PSP)].into()),
        }
    }

    /// Report a colour EGA monitor to programs probing the adapter switches.
    pub fn enable_ega(&mut self) {
        self.ega_switches = Some(9);
    }

    pub fn command_tail(&mut self, tail: &[u8]) -> Result<(), Halt> {
        let psp = self.mem.edit(addr(PSP, 0x80) as usize, 128)?;
        if tail.len() > 126 {
            return Err(Halt::Refused);
        }
        psp[0] = tail.len() as u8;
        psp[1..=tail.len()].copy_from_slice(tail);
        psp[1 + tail.len()] = 13;
        Ok(())
    }

    /// Send both edges to games that install their own IRQ1 handler.
    pub fn keystroke(&mut self, scan: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.keyboard_events(&[scan, scan | 0x80], stop)
    }

    pub fn keyboard_events(&mut self, codes: &[u8], stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.restore()?;
        for &code in codes {
            self.mem.keyboard = code;
            if self.mem.read_word(9 * 4 + 2) == BIOS {
                // An external interrupt executes its first instruction in the
                // same CPU step. The BIOS stub would immediately IRET.
                self.bios_key()?;
            } else {
                self.mem.key_pending = true;
                self.cpu.hold_irq();
            }
            self.run_until(HZ * 30 / 1000, None, stop)?;
            if self.mem.key_pending {
                return Err(Halt::Refused);
            }
        }
        Ok(())
    }

    pub fn compact(&mut self) {
        if self.mem.ram.is_empty() {
            return;
        }
        #[cfg(feature = "i386-jit")]
        let clean = |range| self.mem.marks.unchanged(range);
        #[cfg(not(feature = "i386-jit"))]
        let clean = |_| false;
        let parked = self.mem.pages.park(&mut self.mem.ram, clean);
        #[cfg(feature = "i386-jit")]
        self.mem.marks.tags.clear();
        let mut spare = self
            .mem
            .spare
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if parked.capacity() >= spare.capacity() {
            *spare = parked;
        }
    }
    fn restore(&mut self) -> Result<(), Halt> {
        if self.mem.ram.is_empty() {
            let mut spare = self.mem.spare.lock().map_err(|_| Halt::Refused)?;
            let parked = std::mem::take(&mut *spare);
            drop(spare);
            self.mem.ram = self.mem.pages.resume(parked).map_err(|_| Halt::Refused)?;
        }
        Ok(())
    }
    pub fn type_keys(&mut self, bytes: &[u8]) {
        self.keys.extend(bytes.iter().copied().map(u16::from));
    }
    pub fn scan(&mut self, code: u8) {
        self.keys.push_back(u16::from(code) << 8);
    }
    pub fn cycles(&self) -> u64 {
        self.cycles
    }
    pub fn stack_pointer(&self) -> u16 {
        self.cpu.regs[SP]
    }
    pub fn ram(&self) -> &[u8] {
        &self.mem.ram
    }

    /// Stop just before the instruction at the given offset relative to the loaded image.
    /// Always advance past the current instruction, so successive visits are distinct.
    pub fn run_until(
        &mut self,
        cycles: u64,
        offset: Option<u32>,
        stop: &dyn Fn() -> bool,
    ) -> Result<bool, Halt> {
        let reached = match offset {
            Some(goal) => self.run_to(cycles, [goal], stop)?,
            None => self.run_to(cycles, [], stop)?,
        };
        Ok(reached.is_some())
    }

    /// Return the first program boundary reached, or None when the budget expires.
    pub fn run_to<const N: usize>(
        &mut self,
        cycles: u64,
        offsets: [u32; N],
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<u32>, Halt> {
        self.restore()?;
        let end = self.cycles.saturating_add(cycles);
        let goals = offsets.map(|off| addr(LOAD, 0).saturating_add(off));
        while self.cycles < end {
            if stop() {
                return Err(Halt::Stopped);
            }
            let before = self.cycles / TICK;
            let slice = end.min(self.cycles.saturating_add(8192));
            while self.cycles < slice {
                if self.cpu.sregs[CS] == BIOS {
                    self.service()?;
                }
                let spent = self.cpu.step(&mut V20Bus(&mut self.mem));
                self.cycles = self.cycles.saturating_add(u64::from(spent.max(1)));
                let ip = addr(self.cpu.sregs[CS], self.cpu.ip);
                if goals.contains(&ip) {
                    return Ok(Some(ip - addr(LOAD, 0)));
                }
            }
            if self.cpu.fault() {
                return Err(Halt::Crashed);
            }
            let ticks = self.cycles / TICK;
            if ticks != before && self.mem.read_word(0x1c * 4 + 2) != BIOS {
                self.cpu.hold_irq();
            }
            self.mem.write_word(0x46c, ticks as u16);
            self.mem.write_word(0x46e, (ticks >> 16) as u16);
        }
        Ok(None)
    }

    fn bios_key(&mut self) -> Result<(), Halt> {
        let scan = self.mem.keyboard;
        if scan & 0x7f == 0x38 {
            let flags = self.mem.read(SHIFT_FLAGS);
            self.mem.write(
                SHIFT_FLAGS,
                if scan == 0x38 { flags | 8 } else { flags & !8 },
            );
            return Ok(());
        }
        if scan < 0x80 && !matches!(scan, 0x2a | 0x36 | 0x1d) {
            // A chained IRQ 1 handler can consume Alt shortcuts in the BIOS
            // ring before DOS gets a chance to read them.
            if self.mem.read(SHIFT_FLAGS) & 8 != 0 {
                return self.buffer_key(u16::from(scan) << 8);
            }
            let ascii =
                b"\0\x1b1234567890-=\x08\tqwertyuiop[]\r\0asdfghjkl;'\x60\0\\zxcvbnm,./\0*\0 "
                    .get(usize::from(scan))
                    .copied()
                    .unwrap_or(0);
            self.keys.push_back(u16::from_le_bytes([ascii, scan]));
        }
        Ok(())
    }

    fn service(&mut self) -> Result<(), Halt> {
        let c = &mut self.cpu;
        let flags = addr(c.sregs[SS], c.regs[SP].wrapping_add(4));
        let mut f = self.mem.read_word(flags);
        let [al, ah] = c.regs[AX].to_le_bytes();
        match c.ip {
            9 => self.bios_key()?,
            0x10 => match ah {
                0 => self.mem.write(0x449, al),
                0x0f => {
                    c.regs[AX] = 0x5000 + u16::from(self.mem.read(0x449));
                    c.regs[BX] = 0;
                }
                0x12 => {
                    c.regs[BX] = 3;
                    if let Some(switches) = self.ega_switches {
                        c.regs[CX] = switches;
                    }
                }
                0x1a => {
                    c.set_al(0x1a);
                    c.regs[BX] = 8;
                }
                _ => {}
            },
            0x11 => c.regs[AX] = 0x21,
            0x12 => c.regs[AX] = TOP / 64,
            0x16 => match ah {
                2 => c.regs[AX] = u16::from(self.mem.read(SHIFT_FLAGS)),
                0 | 1 | 0x10 | 0x11 => {
                    if let Some(&key) = self.keys.front() {
                        c.regs[AX] = key;
                        if ah & 1 == 0 {
                            self.keys.pop_front();
                        }
                        f &= !ZERO;
                    } else if ah & 1 == 0 {
                        return Err(Halt::Refused);
                    } else {
                        f |= ZERO;
                    }
                }
                _ => c.regs[AX] = 0,
            },
            0x1a => {
                let ticks = self.cycles / TICK;
                c.regs[CX] = (ticks >> 16) as u16;
                c.regs[DX] = ticks as u16;
                c.set_al(0);
            }
            0x1c => {} // A guest timer handler can chain the BIOS's empty handler.
            0x21 => self.dos(&mut f)?,
            0x33 => c.regs[AX] = 0,
            _ => return Err(Halt::Crashed),
        }
        self.mem.write_word(flags, f);
        Ok(())
    }

    // The overlay loader uses the original DOS file control block (FCB) API.
    // A caller can copy its FCB, so resolve the padded name on each request.
    fn fcb(&mut self, operation: u8, at: usize) -> Result<(), Halt> {
        let block = self.mem.edit(at, 37)?;
        let file = self.files.iter().find(|f| {
            f.name.split_once('.').is_some_and(|(stem, ext)| {
                block[1..9]
                    .trim_ascii_end()
                    .eq_ignore_ascii_case(stem.as_bytes())
                    && block[9..12]
                        .trim_ascii_end()
                        .eq_ignore_ascii_case(ext.as_bytes())
            })
        });
        let Some(file) = file else {
            self.cpu.set_al(0xff);
            return Ok(());
        };
        if operation == 0x0f {
            block[12..14].fill(0);
            block[14..16].copy_from_slice(&128_u16.to_le_bytes());
            block[16..20].copy_from_slice(&(file.data.len() as u32).to_le_bytes());
            self.mem.written(at + 12, 8);
            self.cpu.set_al(0);
            return Ok(());
        }
        // Psion addresses its executable in bytes, with a four-byte random record.
        if word(block, 14)? != 1 {
            return Err(Halt::Refused);
        }
        let offset = u32::from_le_bytes([block[33], block[34], block[35], block[36]]) as usize;
        let requested = usize::from(self.cpu.regs[CX]);
        let start = offset.min(file.data.len());
        let count = requested.min(file.data.len() - start);
        let next = start.checked_add(count).ok_or(Halt::Crashed)?;
        block[33..37].copy_from_slice(&(next as u32).to_le_bytes());
        self.mem.written(at + 33, 4);
        let out = self.mem.edit(self.transfer_area, count)?;
        out.copy_from_slice(&file.data[start..next]);
        self.mem.written(self.transfer_area, count);
        self.cpu.regs[CX] = count as u16;
        self.cpu.set_al(u8::from(count != requested));
        Ok(())
    }

    fn open(&mut self, operation: u8, at: usize, flags: &mut u16) -> Result<(), Halt> {
        if operation == 0x4e {
            return self.find_first(at, flags);
        }
        let path = find::path(&self.mem.ram, at)?;
        let Some(file) = self.files.iter().find(|f| f.matches(path)) else {
            self.cpu.regs[AX] = 2;
            *flags |= CARRY;
            return Ok(());
        };
        if operation == 0x43 {
            // The virtual disk only mounts ordinary files. Querying attributes
            // must not allocate a handle or alter the transfer area.
            self.cpu.regs[CX] = 0x20;
            return Ok(());
        }
        if operation == 0x4b {
            let at = addr(self.cpu.sregs[ES], self.cpu.regs[BX]);
            let base = self.mem.read_word(at);
            let fix = self.mem.read_word(at + 2);
            self.mem.image(&file.data, base, fix)?;
            self.cpu.regs[AX] = 0;
            return Ok(());
        }
        // Reserve handle 6 for discarded output. Leave fifteen slots for input files.
        let Some(handle) = (5..=20).find(|h| *h != 6 && !self.readers.contains_key(h)) else {
            self.cpu.regs[AX] = 4;
            *flags |= CARRY;
            return Ok(());
        };
        self.readers.insert(
            handle,
            Reader {
                data: file.data.clone(),
                offset: 0,
            },
        );
        self.cpu.regs[AX] = handle;
        Ok(())
    }

    fn console_byte(&mut self) -> Result<u8, Halt> {
        // DOS returns an extended key in two calls, zero then its scan code.
        let key = self.keys.pop_front().ok_or(Halt::Refused)?;
        if key > 255 && key as u8 == 0 {
            self.keys.push_front(key >> 8);
        }
        Ok(key as u8)
    }

    fn dos(&mut self, flags: &mut u16) -> Result<(), Halt> {
        let c = &mut self.cpu;
        let m = &mut self.mem;
        let [al, ah] = c.regs[AX].to_le_bytes();
        let vector = u32::from(al) * 4;
        let buf = addr(c.sregs[DS], c.regs[DX]) as usize;
        *flags &= !CARRY;
        match ah {
            0x06 if c.regs[DX] as u8 != 0xff => c.set_al(c.regs[DX] as u8),
            // Console output is discarded, including the echo of function 01h.
            0x01 | 0x07 | 0x08 => {
                let key = self.console_byte()?;
                self.cpu.set_al(key);
            }
            0x0b => c.set_al(if self.keys.is_empty() { 0 } else { 0xff }),
            0x0f | 0x27 => self.fcb(ah, buf)?,
            0x10 => c.set_al(0),
            0x1a => self.transfer_area = buf,
            0x19 => c.set_al(2),
            0x25 => {
                m.write_word(vector, c.regs[DX]);
                m.write_word(vector + 2, c.sregs[DS]);
            }
            0x2c => {
                let time = DosTime::at(self.cycles);
                c.regs[CX] = time.hours_minutes;
                c.regs[DX] = time.seconds_hundredths;
            }
            0x30 => c.regs[AX] = 5,
            0x35 => {
                c.regs[BX] = m.read_word(vector);
                c.sregs[ES] = m.read_word(vector + 2);
            }
            // Game logs are discarded. Only files of the verified archive can be read.
            0x3c => c.regs[AX] = 6,
            0x3d | 0x4e => self.open(ah, buf, flags)?,
            0x4f => self.find_next(flags)?,
            0x4b if al == 3 => self.open(ah, buf, flags)?,
            0x3e => {
                self.readers.remove(&c.regs[BX]);
            }
            0x3f => {
                let out = m.edit(buf, usize::from(c.regs[CX]))?;
                c.regs[AX] = self
                    .readers
                    .get_mut(&c.regs[BX])
                    .ok_or(Halt::Crashed)?
                    .read(out) as u16;
                m.written(buf, usize::from(c.regs[AX]));
            }
            0x40 => c.regs[AX] = c.regs[CX],
            0x42 => {
                let distance = (u32::from(c.regs[CX]) << 16) | u32::from(c.regs[DX]);
                let reader = self.readers.get_mut(&c.regs[BX]).ok_or(Halt::Crashed)?;
                reader.seek(al, distance as i32)?;
                c.regs[AX] = reader.offset as u16;
                c.regs[DX] = (reader.offset >> 16) as u16;
            }
            0x44 => {
                let handle = c.regs[BX];
                let device = handle < 5
                    || handle == ems::DEVICE_HANDLE && self.readers.contains_key(&handle);
                c.regs[DX] = if device { 0x80 } else { 0 };
            }
            0x48..=0x4a => self.blocks.service(ah, c, flags),
            0x4c => return Err(Halt::Crashed),
            _ => {
                *flags |= CARRY;
                c.regs[AX] = 1;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{File, Halt, Pc};

    // A one-page EXE with one relocation, CS in the immediate of MOV AX,seg.
    pub(super) fn image() -> Vec<u8> {
        let mut exe = vec![0; 32];
        exe[..2].copy_from_slice(b"MZ");
        exe[4] = 1;
        exe[6] = 1;
        exe[8] = 2;
        exe[17] = 2;
        exe[24] = 28;
        exe[28] = 1;
        exe.extend_from_slice(&[
            0xb8, 0, 0, 0x8e, 0xd8, // DS = relocated segment
            0xb4, 0, 0xcd, 0x16, // read key
            0xa2, 0, 1, // store at DS:0100
            0xeb, 0xfe, // spin
        ]);
        exe[2] = exe.len() as u8;
        exe
    }

    fn load(exe: &[u8]) -> Result<Pc, Halt> {
        Pc::load(exe, Vec::<File>::new().into())
    }

    #[test]
    fn relocated_code_reads_the_keyboard_after_takeback() {
        let mut pc = load(&image()).expect("valid MZ");
        assert_eq!(pc.run_until(1000, Some(5), &|| false), Ok(true));
        pc.compact();
        for key in b"ed" {
            let mut copy = pc.clone();
            copy.type_keys(&[*key]);
            assert_eq!(copy.run_until(1000, Some(12), &|| false), Ok(true));
            assert_eq!(copy.ram()[0x10200], *key);
            assert_eq!(copy.run_until(100, Some(15), &|| false), Ok(false));
            assert_eq!(copy.run_until(100, None, &|| true), Err(Halt::Stopped));
        }
    }

    #[test]
    fn reads_only_the_named_file_and_stops_at_eof() {
        let files = [File {
            name: "BOOK.DAT",
            data: b"abcd".as_slice().into(),
        }];
        let mut exe = image();
        exe.truncate(32 + 5);
        exe.extend_from_slice(&[
            0xba, 0x40, 0, // name at DS:0040
            0xb8, 0, 0x3d, 0xcd, 0x21, // open
            0x72, 0x16, // carry branches to the end
            0x93, // handle in BX
            0xb9, 0, 0, 0xba, 1, 0, 0xb8, 0, 0x42, 0xcd, 0x21, // skip the first byte
            0xb9, 8, 0, 0xba, 0, 1, 0xb4, 0x3f, 0xcd, 0x21, // read up to 8 bytes
        ]);
        let end = (exe.len() - 32) as u32;
        exe.extend_from_slice(&[0xa3, 0x10, 1, 0xeb, 0xfe]); // save count or DOS error
        exe.resize(32 + 0x40, 0);
        exe.extend_from_slice(b"book.dat\0");
        exe[2] = exe.len() as u8;
        for (expected, result) in [(b"bcd", 3), (b"\0\0\0", 2)] {
            let mut pc = Pc::load(&exe, files.clone().into()).expect("valid MZ");
            assert_eq!(pc.run_until(2000, Some(end + 3), &|| false), Ok(true));
            assert_eq!(&pc.ram()[0x10200..0x10203], expected);
            assert_eq!(pc.ram()[0x10210], result);
            exe[32 + 0x40] = b'x';
        }
    }

    #[test]
    fn irq_keyboard_survives_takeback() {
        let mut pc = load(&image()).expect("valid MZ");
        assert_eq!(pc.run_until(1000, Some(5), &|| false), Ok(true));
        pc.compact();
        for (scan, key) in [(0x12, b'e'), (0x03, b'2')] {
            let mut copy = pc.clone();
            assert_eq!(copy.keystroke(scan, &|| false), Ok(()));
            assert_eq!(copy.ram()[0x10200], key);
        }
    }

    #[test]
    fn dos_paths_and_independent_handles() {
        let files = [
            File {
                name: "EGASCREE.BIN",
                data: b"one".as_slice().into(),
            },
            File {
                name: "HELP.OVR",
                data: b"two".as_slice().into(),
            },
        ];
        let mut exe = image();
        exe.truncate(32 + 5);
        exe.extend_from_slice(&[
            0xba, 0x40, 0, 0xb8, 0, 0x3d, 0xcd, 0x21, 0x50, // open and save first handle
            0xba, 0x60, 0, 0xb8, 0, 0x3d, 0xcd, 0x21, 0x93, // open second in BX
            0xb9, 3, 0, 0xba, 0, 1, 0xb4, 0x3f, 0xcd, 0x21, 0x5b, 0xba, 3, 1, 0xb4, 0x3f, 0xcd,
            0x21,
        ]);
        let end = (exe.len() - 32) as u32;
        exe.extend_from_slice(&[0xeb, 0xfe]);
        exe.resize(32 + 0x40, 0);
        exe.extend_from_slice(b"egascreen.bin\0");
        exe.resize(32 + 0x60, 0);
        exe.extend_from_slice(b"data\\help.ovr \0");
        exe[2] = exe.len() as u8;
        let mut pc = Pc::load(&exe, files.into()).expect("valid MZ");
        assert_eq!(pc.run_until(3000, Some(end), &|| false), Ok(true));
        assert_eq!(&pc.ram()[0x10200..0x10206], b"twoone");
    }

    #[test]
    fn overlay_reads_stop_at_eof_and_reject_a_transfer_outside_ram() {
        let files = [File {
            name: "TEST.OVL",
            data: b"abcd".as_slice().into(),
        }];
        let mut exe = image();
        exe.truncate(32 + 5);
        exe.extend_from_slice(&[
            0xba, 0x40, 0, 0xb4, 0x0f, 0xcd, 0x21, // open the FCB at DS:0040
            0xc7, 0x06, 0x4e, 0, 1, 0, // one-byte records
            0xba, 0, 1, 0xb4, 0x1a, 0xcd, 0x21, // transfer to DS:0100
            0xba, 0x40, 0, 0xb9, 8, 0, 0xb4, 0x27, 0xcd, 0x21, // read eight records
            0x89, 0x0e, 0x10, 1, // save the actual record count
        ]);
        let end = (exe.len() - 32) as u32;
        exe.extend_from_slice(&[0xeb, 0xfe]);
        exe.resize(32 + 0x40, 0);
        exe.extend_from_slice(b"\0TEST    OVL");
        exe.resize(32 + 0x40 + 37, 0);
        exe[32 + 0x40 + 33] = 2;
        exe[2] = exe.len() as u8;
        let mut pc = Pc::load(&exe, files.clone().into()).expect("valid MZ");
        assert_eq!(pc.run_until(3000, Some(end), &|| false), Ok(true));
        assert_eq!(&pc.ram()[0x10200..0x10203], b"cd\0");
        assert_eq!(pc.ram()[0x10210], 2);

        // The FCB stays in RAM, but the transfer area is in the BIOS segment.
        exe.splice(
            32 + 18..32 + 25,
            [
                0x1e, 0xb8, 0, 0xf0, 0x8e, 0xd8, 0xb4, 0x1a, 0xcd, 0x21, 0x1f,
            ],
        );
        exe.drain(32 + 0x40..32 + 0x44);
        let mut pc = Pc::load(&exe, files.into()).expect("valid MZ");
        assert_eq!(pc.run_until(3000, None, &|| false), Err(Halt::Crashed));
    }

    #[test]
    fn timer_calls_a_guest_handler_after_restore() {
        let mut exe = image();
        exe.truncate(32 + 5);
        exe.extend_from_slice(&[
            0xba, 0x0f, 0, 0xb8, 0x1c, 0x25, 0xcd, 0x21, // hook INT 1Ch
            0xeb, 0xfe, // spin
            0xfe, 0x06, 0, 1, 0xcf, // inc byte [0100], iret
        ]);
        exe[2] = exe.len() as u8;
        let mut pc = load(&exe).expect("valid MZ");
        assert_eq!(pc.run_until(1000, Some(13), &|| false), Ok(true));
        pc.compact();
        assert_eq!(
            pc.run_until(super::TICK + 16384, None, &|| false),
            Ok(false)
        );
        assert_eq!(pc.ram()[0x10200], 1);
    }

    #[test]
    fn a_dos_program_can_release_and_reuse_memory() {
        let mut exe = image();
        exe.truncate(32 + 5);
        exe.extend_from_slice(&[
            0xbb, 0x40, 0, 0xb4, 0x4a, 0xcd, 0x21, // shrink the PSP block
            0xbb, 2, 0, 0xb4, 0x48, 0xcd, 0x21, // allocate two paragraphs
            0xa3, 0, 1, 0x8e, 0xc0, 0xb4, 0x49, 0xcd, 0x21, // save segment and free it
            0xb4, 0x48, 0xcd, 0x21, 0xa3, 2, 1, // allocate again
            0xeb, 0xfe,
        ]);
        exe[2] = exe.len() as u8;
        let mut pc = load(&exe).expect("valid MZ");
        assert_eq!(pc.run_until(2000, None, &|| false), Ok(false));
        assert_eq!(&pc.ram()[0x10200..0x10204], &[0x41, 0x10, 0x41, 0x10]);
    }

    #[test]
    fn rejects_truncated_images_and_bad_relocations() {
        let mut exe = image();
        for end in 0..exe.len() {
            assert!(matches!(load(&exe[..end]), Err(Halt::Crashed)));
        }
        exe[28] = 13;
        assert!(matches!(load(&exe), Err(Halt::Crashed)));
        exe[6] = 2;
        assert!(matches!(load(&exe), Err(Halt::Crashed)));
    }
}
