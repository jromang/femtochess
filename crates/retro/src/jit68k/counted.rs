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

/// The caller has seen a short backwards branch from 'branch' to cpu.pc.
pub(crate) fn run(
    c: &mut Cpu,
    bus: &mut Bus68k<'_>,
    branch: u32,
    budget: u32,
) -> Option<(u32, u32)> {
    let (code, wait) = bus.span(c.pc)?;
    let len = branch.checked_sub(c.pc)?;
    if len > 64 || len & 1 != 0 {
        return None;
    }
    let op = word(code, 0)?;
    let br = word(code, len as usize)?;
    let db = br & 0xfff8 == 0x51c8;
    let (counter, dec, mask, limit, exit, body) = if db {
        if word(code, len as usize + 2)? as i16 as i32 != -(len as i32) - 2 {
            return None;
        }
        let d = (br & 7) as usize;
        (
            d,
            1,
            65535,
            (c.d[d] & 65535) + 1,
            branch.checked_add(4)?,
            len / 2,
        )
    } else {
        if len < 2 || !matches!(br >> 8, 0x64 | 0x66 | 0x6a) || br as i8 as i32 != -(len as i32) - 2
        {
            return None;
        }
        let sub = word(code, len as usize - 2)?;
        if !matches!(sub & 0xf1f8, 0x5140 | 0x5180) {
            return None;
        }
        let d = (sub & 7) as usize;
        let mask = if sub & 0xc0 == 0x40 { 65535 } else { u32::MAX };
        let dec = (((sub >> 9).wrapping_sub(1) & 7) + 1) as u32;
        let v = c.d[d] & mask;
        let limit = match br >> 8 {
            0x64 => (v / dec).saturating_add(1), // BCC ends on borrow
            0x66 if v != 0 && v.is_multiple_of(dec) => v / dec,
            0x6a if v <= mask >> 1 => v / dec + 1,
            _ => return None,
        };
        (d, dec, mask, limit, branch.checked_add(2)?, len / 2 - 1)
    };
    let fetch = (4 + wait) * ((exit - c.pc) / 2);
    let mut cost = fetch;
    let mut n = limit.min(budget / fetch);
    if n == 0 {
        return None;
    }
    let mut ccr = c.sr() & 31;
    if db && body == 3 && op & 0xf1f8 == 0x3018 {
        cost += 3 * (4 + bus.ram_wait);
        let body = [op, word(code, 2)?, word(code, 4)?];
        n = c.scatter_words(
            bus.ram,
            bus.ram_base,
            c.pc,
            body,
            counter,
            n.min(budget / cost),
        );
        if n == 0 {
            return None;
        }
        // Scattered stores bypass Bus68k::write_inline. Their destinations
        // can include another part of the compiled region.
        bus.text_written = true;
        ccr = c.sr() & 31;
    } else if !db && body == 2 && op & 0xf1f8 == 0xc150 {
        // AND.W Ds,(An) / ADDQ.W #stride,An / SUBQ / Bcc.
        // The last SUBQ replaces all flags. The mask must be invariant.
        let addr = (op & 7) as usize;
        let src = (op >> 9 & 7) as usize;
        let add = word(code, 2)?;
        let to = c.a[addr];
        if add & 0xf1ff != 0x5048 | addr as u16 || src == counter || to & 1 != 0 {
            return None;
        }
        let stride = u32::from(((add >> 9).wrapping_sub(1) & 7) + 1);
        if stride & 1 != 0 {
            return None;
        }
        let (data, w) = bus.writable(to)?;
        cost += 2 * (4 + w);
        n = n.min(budget / cost).min(data.len() as u32 / stride);
        let end = to.checked_add(stride * n)?;
        if n == 0 || (to < exit && end > c.pc) {
            return None;
        }
        let [hi, lo] = (c.d[src] as u16).to_be_bytes();
        for entry in data[..(stride * n) as usize].chunks_exact_mut(stride as usize) {
            entry[0] &= hi;
            entry[1] &= lo;
        }
        c.a[addr] = end;
    } else if db && body >= 2 && body.is_multiple_of(2) && op & 0xf1f8 == 0x1080 {
        // Strided byte fill: MOVE.B Dn,(An) / ADDQ.W #stride,An, unrolled.
        let add = word(code, 2)?;
        let dst = (op >> 9 & 7) as usize;
        let src = (op & 7) as usize;
        if add & 0xf1ff != 0x5048 | dst as u16 || src == counter {
            return None;
        }
        for k in 1..body / 2 {
            if word(code, (4 * k) as usize)? != op || word(code, (4 * k + 2) as usize)? != add {
                return None;
            }
        }
        let stride = (((add >> 9).wrapping_sub(1) & 7) + 1) as u32;
        let bytes = stride * (body / 2);
        let to = c.a[dst];
        let (data, w) = bus.writable(to)?;
        cost += (body / 2) * (4 + w);
        n = n.min(budget / cost).min(data.len() as u32 / bytes);
        let end = to.checked_add(bytes * n)?;
        if n == 0 || (to < exit && end > c.pc) {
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
        ccr = (ccr & 16) | flags(byte as u32, 128);
    } else if body > 0 {
        // Unrolled loops consist of identical one-word operations.
        for k in 1..body {
            if word(code, (2 * k) as usize)? != op {
                return None;
            }
        }
        let src = (op & 7) as usize;
        let dst = ((op >> 9) & 7) as usize;
        let clear = op & 0xfff8 == 0x4258;
        let test = op & 0xfff8 == 0x4a98;
        let fill = op & 0xf1f8 == 0x20c0 && src != counter;
        let copy = op & 0xf1f8 == 0x20d8 && src != dst;
        if !test && !clear && !fill && !copy {
            return None;
        }
        let width = if clear { 2 } else { 4 };
        let stride = width * body;
        let mut last = 0;
        if test || copy {
            let from = c.a[src];
            if from & 1 != 0 {
                return None;
            }
            let (bytes, w) = bus.span(from)?;
            cost += body * (4 + w + if from & 2 != 0 { w } else { 0 });
            n = n.min(bytes.len() as u32 / stride);
        }
        let target = if clear { src } else { dst };
        if !test {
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
        if test || copy {
            let from = c.a[src];
            let end = from.checked_add(len)?;
            last = u32::from_be_bytes(*bus.span(end - 4)?.0.first_chunk()?);
        }
        if !test {
            let to = c.a[target];
            let end = to.checked_add(len)?;
            if to < exit && end > c.pc {
                return None;
            }
            if copy {
                let from = c.a[src];
                if from < end && from + len > to {
                    return None;
                }
                // Non-overlapping direct RAM windows only.
                let a = from.checked_sub(bus.ram_base)? as usize;
                let b = to.checked_sub(bus.ram_base)? as usize;
                if a + len as usize > bus.ram.len() || b + len as usize > bus.ram.len() {
                    return None;
                }
                bus.ram.copy_within(a..a + len as usize, b);
            } else {
                last = if clear { 0 } else { c.d[src] };
                let data = &mut bus.writable(to)?.0[..len as usize];
                if last == 0 {
                    data.fill(0);
                } else {
                    data.as_chunks_mut::<4>().0.fill(last.to_be_bytes());
                }
            }
            c.a[target] = end;
        }
        if test || copy {
            c.a[src] += len;
        }
        ccr = (ccr & 16) | flags(last, 1 << 31);
    }
    let old = c.d[counter];
    let value = old.wrapping_sub(n * dec) & mask;
    if !db {
        let before = value.wrapping_add(dec) & mask;
        let sign = (mask >> 1) + 1;
        ccr = flags(value, sign)
            | (u16::from(before < dec) * 17)
            | (u16::from((before ^ dec) & (before ^ value) & sign != 0) * 2);
    }
    c.set_ccr(ccr);
    c.d[counter] = (old & !mask) | value;
    if n == limit {
        c.pc = exit;
    }
    Some((n * cost, n * (body + if db { 1 } else { 2 })))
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
