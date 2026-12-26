//! Lower counted loops to bulk operations. Decode again at entry (code can
//! be in writable RAM). Only whole iterations inside a linear memory bank
//! may be folded. Never skip a read of a device, even for TST.

use super::{Bus68k, Cpu};

#[inline]
fn word(code: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_be_bytes(*code.get(i..)?.first_chunk()?))
}

fn flags(value: u32, sign: u32) -> u16 {
    if value == 0 {
        4
    } else if value & sign != 0 {
        8
    } else {
        0
    }
}

/// What ends a loop: DBRA, or SUBQ with a branch on its flags.
struct Counter {
    register: usize,
    dec: u32,
    /// The bits of the register that count.
    mask: u32,
    /// How many times the loop still runs.
    limit: u32,
    /// Where the guest goes after that.
    exit: u32,
    /// The instructions before these, a word each.
    body: u32,
    db: bool,
}

impl Counter {
    fn of(c: &Cpu, code: &[u8], branch: u32) -> Option<Self> {
        let len = branch.checked_sub(c.pc)?;
        if len > 64 || len & 1 != 0 {
            return None;
        }
        let br = word(code, len as usize)?;
        if br & 0xfff8 == 0x51c8 {
            if i32::from(word(code, len as usize + 2)? as i16) != -(len as i32) - 2 {
                return None;
            }
            let register = (br & 7) as usize;
            return Some(Self {
                register,
                dec: 1,
                mask: 65535,
                limit: (c.d[register] & 65535) + 1,
                exit: branch.checked_add(4)?,
                body: len / 2,
                db: true,
            });
        }
        if len < 2
            || !matches!(br >> 8, 0x64 | 0x66 | 0x6a)
            || i32::from(br as i8) != -(len as i32) - 2
        {
            return None;
        }
        let sub = word(code, len as usize - 2)?;
        if !matches!(sub & 0xf1f8, 0x5140 | 0x5180) {
            return None;
        }
        let register = (sub & 7) as usize;
        let mask = if sub & 0xc0 == 0x40 { 65535 } else { u32::MAX };
        let dec = quick(sub);
        let v = c.d[register] & mask;
        let limit = match br >> 8 {
            0x64 => (v / dec).saturating_add(1), // BCC ends on borrow
            0x66 if v != 0 && v.is_multiple_of(dec) => v / dec,
            0x6a if v <= mask >> 1 => v / dec + 1,
            _ => return None,
        };
        Some(Self {
            register,
            dec,
            mask,
            limit,
            exit: branch.checked_add(2)?,
            body: len / 2 - 1,
            db: false,
        })
    }

    /// Counts `n` times. The flags that a SUBQ leaves replace `ccr`.
    fn count(&self, c: &mut Cpu, n: u32, mut ccr: u16) {
        let Self { dec, mask, .. } = *self;
        let old = c.d[self.register];
        let value = old.wrapping_sub(n * dec) & mask;
        if !self.db {
            let before = value.wrapping_add(dec) & mask;
            let sign = (mask >> 1) + 1;
            ccr = flags(value, sign)
                | (u16::from(before < dec) * 17)
                | (u16::from((before ^ dec) & (before ^ value) & sign != 0) * 2);
        }
        c.set_ccr(ccr);
        c.d[self.register] = (old & !mask) | value;
        if n == self.limit {
            c.pc = self.exit;
        }
    }
}

/// The constant of ADDQ and SUBQ, 1 to 8.
fn quick(op: u16) -> u32 {
    u32::from((op >> 9).wrapping_sub(1) & 7) + 1
}

/// What the body did, for a number of whole iterations.
struct Done {
    n: u32,
    /// The clocks of each.
    cost: u32,
    ccr: u16,
}

/// The caller has seen a short backwards branch from 'branch' to cpu.pc.
pub(crate) fn run(
    c: &mut Cpu,
    bus: &mut Bus68k<'_>,
    branch: u32,
    budget: u32,
) -> Option<(u32, u32)> {
    let (code, wait) = bus.span(c.pc)?;
    let counter = Counter::of(c, code, branch)?;
    let Counter { body, db, .. } = counter;
    let op = word(code, 0)?;
    let fetch = (4 + wait) * ((counter.exit - c.pc) / 2);
    let fetched = Done {
        n: counter.limit.min(budget / fetch),
        cost: fetch,
        ccr: c.sr() & 31,
    };
    if fetched.n == 0 {
        return None;
    }
    let done = if db && body == 3 && op & 0xf1f8 == 0x3018 {
        scatter(c, bus, &counter, budget, fetched)?
    } else if !db && body == 2 && op & 0xf1f8 == 0xc150 {
        mask_words(c, bus, &counter, budget, fetched)?
    } else if db && body >= 2 && body.is_multiple_of(2) && op & 0xf1f8 == 0x1080 {
        fill_bytes(c, bus, &counter, budget, fetched)?
    } else if body > 0 {
        unrolled(c, bus, &counter, budget, fetched)?
    } else {
        fetched
    };
    counter.count(c, done.n, done.ccr);
    let steps = body + if db { 1 } else { 2 };
    Some((done.n * done.cost, done.n * steps))
}

fn scatter(
    c: &mut Cpu,
    bus: &mut Bus68k<'_>,
    counter: &Counter,
    budget: u32,
    Done { n, cost, .. }: Done,
) -> Option<Done> {
    let code = bus.span(c.pc)?.0;
    let cost = cost + 3 * (4 + bus.ram_wait);
    let body = [word(code, 0)?, word(code, 2)?, word(code, 4)?];
    let n = c.scatter_words(
        bus.ram,
        bus.ram_base,
        c.pc,
        body,
        counter.register,
        n.min(budget / cost),
    );
    if n == 0 {
        return None;
    }
    // Scattered stores bypass Bus68k::write_inline. Their destinations
    // can include another part of the compiled region.
    bus.text_written = true;
    let ccr = c.sr() & 31;
    Some(Done { n, cost, ccr })
}

/// AND.W Ds,(An) / ADDQ.W #stride,An / SUBQ / Bcc.
/// The last SUBQ replaces all flags. The mask must be invariant.
fn mask_words(
    c: &mut Cpu,
    bus: &mut Bus68k<'_>,
    counter: &Counter,
    budget: u32,
    Done { n, cost, ccr }: Done,
) -> Option<Done> {
    let code = bus.span(c.pc)?.0;
    let op = word(code, 0)?;
    let addr = (op & 7) as usize;
    let src = (op >> 9 & 7) as usize;
    let add = word(code, 2)?;
    let to = c.a[addr];
    if add & 0xf1ff != 0x5048 | addr as u16 || src == counter.register || to & 1 != 0 {
        return None;
    }
    let stride = quick(add);
    if stride & 1 != 0 {
        return None;
    }
    let (data, w) = bus.writable(to)?;
    let cost = cost + 2 * (4 + w);
    let n = n.min(budget / cost).min(data.len() as u32 / stride);
    let end = to.checked_add(stride * n)?;
    if n == 0 || (to < counter.exit && end > c.pc) {
        return None;
    }
    let [hi, lo] = (c.d[src] as u16).to_be_bytes();
    for entry in data[..(stride * n) as usize].chunks_exact_mut(stride as usize) {
        entry[0] &= hi;
        entry[1] &= lo;
    }
    c.a[addr] = end;
    Some(Done { n, cost, ccr })
}

/// Strided byte fill: MOVE.B Dn,(An) / ADDQ.W #stride,An, unrolled.
fn fill_bytes(
    c: &mut Cpu,
    bus: &mut Bus68k<'_>,
    counter: &Counter,
    budget: u32,
    Done { n, cost, ccr }: Done,
) -> Option<Done> {
    let code = bus.span(c.pc)?.0;
    let body = counter.body;
    let op = word(code, 0)?;
    let add = word(code, 2)?;
    let dst = (op >> 9 & 7) as usize;
    let src = (op & 7) as usize;
    if add & 0xf1ff != 0x5048 | dst as u16 || src == counter.register {
        return None;
    }
    for k in 1..body / 2 {
        if word(code, (4 * k) as usize)? != op || word(code, (4 * k + 2) as usize)? != add {
            return None;
        }
    }
    let stride = quick(add);
    let bytes = stride * (body / 2);
    let to = c.a[dst];
    let (data, w) = bus.writable(to)?;
    let cost = cost + (body / 2) * (4 + w);
    let n = n.min(budget / cost).min(data.len() as u32 / bytes);
    let end = to.checked_add(bytes * n)?;
    if n == 0 || (to < counter.exit && end > c.pc) {
        return None;
    }
    let byte = c.d[src] as u8;
    for v in data[..(bytes * n) as usize]
        .iter_mut()
        .step_by(stride as usize)
    {
        *v = byte;
    }
    c.a[dst] = end;
    let ccr = (ccr & 16) | flags(u32::from(byte), 128);
    Some(Done { n, cost, ccr })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Bulk {
    /// CLR.W (An)+
    Clear,
    /// TST.L (An)+
    Test,
    /// MOVE.L Dn,(An)+
    Fill,
    /// MOVE.L (Am)+,(An)+
    Copy,
}

impl Bulk {
    fn of(op: u16, counter: usize) -> Option<Self> {
        let src = (op & 7) as usize;
        let dst = (op >> 9 & 7) as usize;
        match op & 0xf1f8 {
            _ if op & 0xfff8 == 0x4258 => Some(Self::Clear),
            _ if op & 0xfff8 == 0x4a98 => Some(Self::Test),
            0x20c0 if src != counter => Some(Self::Fill),
            0x20d8 if src != dst => Some(Self::Copy),
            _ => None,
        }
    }

    fn reads(self) -> bool {
        matches!(self, Self::Test | Self::Copy)
    }
}

/// Identical one-word operations.
fn unrolled(
    c: &mut Cpu,
    bus: &mut Bus68k<'_>,
    counter: &Counter,
    budget: u32,
    Done { n, cost, ccr }: Done,
) -> Option<Done> {
    let code = bus.span(c.pc)?.0;
    let body = counter.body;
    let op = word(code, 0)?;
    for k in 1..body {
        if word(code, (2 * k) as usize)? != op {
            return None;
        }
    }
    let bulk = Bulk::of(op, counter.register)?;
    let src = (op & 7) as usize;
    let width = if bulk == Bulk::Clear { 2 } else { 4 };
    let stride = width * body;
    let target = match bulk {
        Bulk::Test => None,
        Bulk::Clear => Some(src),
        Bulk::Fill | Bulk::Copy => Some((op >> 9 & 7) as usize),
    };
    let (mut n, mut cost) = (n, cost);
    if bulk.reads() {
        let from = c.a[src];
        if from & 1 != 0 {
            return None;
        }
        let (bytes, w) = bus.span(from)?;
        cost += body * (4 + w + if from & 2 != 0 { w } else { 0 });
        n = n.min(bytes.len() as u32 / stride);
    }
    if let Some(target) = target {
        let to = c.a[target];
        if to & 1 != 0 {
            return None;
        }
        let (bytes, w) = bus.writable(to)?;
        cost += body * (4 + w + if width == 4 && to & 2 != 0 { w } else { 0 });
        n = n.min(bytes.len() as u32 / stride);
    }
    n = n.min(budget / cost);
    if n == 0 {
        return None;
    }
    let len = n * stride;
    let last = match bulk {
        Bulk::Clear => 0,
        Bulk::Fill => c.d[src],
        Bulk::Test | Bulk::Copy => {
            let end = c.a[src].checked_add(len)?;
            u32::from_be_bytes(*bus.span(end - 4)?.0.first_chunk()?)
        }
    };
    if let Some(target) = target {
        let to = c.a[target];
        let end = to.checked_add(len)?;
        if to < counter.exit && end > c.pc {
            return None;
        }
        if bulk == Bulk::Copy {
            copy(bus, c.a[src], to, len)?;
        } else {
            let data = &mut bus.writable(to)?.0[..len as usize];
            if last == 0 {
                data.fill(0);
            } else {
                data.as_chunks_mut::<4>().0.fill(last.to_be_bytes());
            }
        }
        c.a[target] = end;
    }
    if bulk.reads() {
        c.a[src] += len;
    }
    let ccr = (ccr & 16) | flags(last, 1 << 31);
    Some(Done { n, cost, ccr })
}

/// Non-overlapping direct RAM windows only.
fn copy(bus: &mut Bus68k<'_>, from: u32, to: u32, len: u32) -> Option<()> {
    if from < to + len && from + len > to {
        return None;
    }
    let a = from.checked_sub(bus.ram_base)? as usize;
    let b = to.checked_sub(bus.ram_base)? as usize;
    let len = len as usize;
    if a + len > bus.ram.len() || b + len > bus.ram.len() {
        return None;
    }
    bus.ram.copy_within(a..a + len, b);
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus68k::{Io68k, Pins};
    use m68k::{Model, Size};

    struct NoIo;
    impl Io68k for NoIo {
        fn read(&mut self, _: &mut Pins, _: u32, _: Size) -> u32 {
            unreachable!()
        }
        fn write(&mut self, _: &mut Pins, _: u32, _: Size, _: u32) {
            unreachable!()
        }
    }

    const MASK: [u8; 8] = [0xcd, 0x51, 0x50, 0x49, 0x53, 0x85, 0x6a, 0xf8];

    #[test]
    fn strided_mask_matches_whole_interpreted_iterations() {
        for mask in [0, 0x1234, 0xffff] {
            for (budget, len, iterations) in [
                (23, 24, 0),
                (24, 24, 1),
                (71, 24, 2),
                (72, 24, 3),
                (72, 16, 2),
            ] {
                let mut pins = Pins::default();
                let mut ram = vec![0xdb; len];
                let mut io = NoIo;
                let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io)
                    .rom(0, &MASK, 0)
                    .ram(0x1000, &mut ram, 0);
                let mut c = Cpu::new(Model::M68040);
                c.d[5] = 2;
                c.d[6] = 0xabcd0000 | mask;
                c.a[1] = 0x1000;
                let mut reference = c.clone();
                let result = run(&mut c, &mut bus, 6, budget);
                let actual = bus.ram.to_vec();
                bus.ram.fill(0xdb);
                let steps = iterations * 4;
                let clocks = (0..steps).map(|_| reference.step(&mut bus)).sum::<u32>();
                assert_eq!(result, (steps > 0).then_some((clocks, steps)));
                assert_eq!(actual, bus.ram);
                assert_eq!(
                    (c.pc, c.d, c.a, c.sr()),
                    (reference.pc, reference.d, reference.a, reference.sr())
                );
            }
        }
    }

    #[test]
    fn strided_mask_rejects_aliases_unaligned_access_and_devices() {
        for (src, add, addr) in [
            (0xcb, 0x50, 8),
            (0xcd, 0x52, 8),
            (0xcd, 0x50, 9),
            (0xcd, 0x50, 0),
            (0xcd, 0x50, 32),
        ] {
            let mut pins = Pins::default();
            let mut io = NoIo;
            let mut ram = [0xaa; 32];
            ram[..8].copy_from_slice(&MASK);
            ram[0] = src;
            ram[2] = add;
            let before = ram;
            let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io).ram(0, &mut ram, 0);
            let mut c = Cpu::new(Model::M68040);
            c.a[1] = addr;
            assert_eq!(run(&mut c, &mut bus, 6, 72), None);
            assert_eq!(c.a[1], addr);
            assert_eq!(ram, before);
        }
    }
}
