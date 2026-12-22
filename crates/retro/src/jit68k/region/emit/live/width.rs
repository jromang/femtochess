//! Forward equal values within one single-entry run. Each new definition
//! gets a fresh number. Low bytes and words can agree even when a 68k
//! partial write leaves the two registers' high bits different.
use super::{Guard, NOP, Recovery, TraceMode};

const S8: u8 = 1;
const S16: u8 = 2;
const U8: u8 = 4;
const U16: u8 = 8;
const CLEAR8: u8 = 16;
const CLEAR16: u8 = 32;

#[derive(Clone, Copy)]
struct Value {
    full: u16,
    byte: u16,
    word: u16,
    properties: u8,
    // Source of a copy. A write to the source invalidates the hint.
    source: u8,
}

impl Value {
    fn new(id: u16) -> Self {
        Self {
            full: id,
            byte: id,
            word: id,
            properties: if id == 0 { u8::MAX } else { 0 },
            source: 0,
        }
    }
    fn has(self, bits: u8) -> bool {
        self.properties & bits != 0
    }
    fn field(self, kind: u8) -> u16 {
        if kind & (S8 | U8) != 0 {
            self.byte
        } else {
            self.word
        }
    }
}

fn src(w: u32) -> usize {
    (w >> 15 & 31) as usize
}
fn dst(w: u32) -> usize {
    (w >> 7 & 31) as usize
}
fn other(w: u32) -> usize {
    (w >> 20 & 31) as usize
}

// XOR t,d,s / ZEXT.H t,t / XOR d,d,t copies exactly the low word
// from s. The temporary cannot alias either input.
fn word_merge(code: &[u32]) -> Option<usize> {
    let &[x, z, y, ..] = code else { return None };
    let t = dst(x);
    let d = src(x);
    (x & 0xfe00707f == 0x4033
        && t != 0
        && t != d
        && t != other(x)
        && z == 0x08004033 | (t as u32) << 7 | (t as u32) << 15
        && y == 0x4033 | (d as u32) << 7 | (d as u32) << 15 | (t as u32) << 20)
        .then_some(other(x))
}

pub(super) fn forward(code: &mut [u32], guards: &[Guard<Recovery>], mode: TraceMode) {
    // Limit tag arithmetic even if the prepaid run length changes.
    if code.len() > u16::MAX as usize - 32 {
        return;
    }
    let extend = mode != TraceMode::Copies;
    let copies = mode != TraceMode::Extend;
    let mut regs: [Value; 32] = std::array::from_fn(|r| Value::new(r as u16));
    let mut exits = guards.iter();
    let mut i = 0;
    while i < code.len() {
        let w = code[i];
        let op = w & 127;
        let new = Value::new((i + 32) as u16);
        if op == 0x63 {
            // ROM retry jumps over the pointer addition and clobbers
            // temporaries. Begin again at the actual join.
            if exits
                .next()
                .expect("validated guard")
                .recovery
                .rom_probe
                .is_some()
            {
                regs = std::array::from_fn(|r| Value::new(r as u16));
                i += 2;
                continue;
            }
        }
        if extend && let Some(s) = word_merge(&code[i..]) {
            let d = src(w);
            if d != 0 {
                regs[d] = Value {
                    byte: regs[s].byte,
                    word: regs[s].word,
                    ..new
                };
            }
            regs[dst(w)] = Value::new((i + 33) as u16);
            i += 3;
            continue;
        }
        // Keep definitions available to side exits. The existing backwards
        // pass removes a copy only when neither successor needs it.
        let mut rewritten = w;
        if op != 0x37 {
            for shift in [15, 20] {
                if shift == 20 && !matches!(op, 0x33 | 0x23 | 0x63) {
                    break;
                }
                let r = (w >> shift & 31u32) as usize;
                let v = regs[r];
                let s = v.source as usize;
                if regs[s].full == v.full && s != r {
                    rewritten = (rewritten & !(31 << shift)) | (s as u32) << shift;
                }
            }
        }
        code[i] = rewritten;
        i += 1;
        let d = dst(w);
        if op == 0x63 || op == 0x23 || d == 0 {
            continue;
        }
        let a = regs[src(w)];
        let b = regs[other(w)];
        let mut value = new;
        let mut copy = None;
        let kind = match w & 0xfff0707f {
            0x60401013 => S8,
            0x60501013 => S16,
            0x0ff07013 => U8,
            0x08004033 => U16,
            _ => 0,
        };
        if extend && kind != 0 {
            let key = a.field(kind);
            copy = regs
                .iter()
                .position(|v| v.has(kind) && v.field(kind) == key);
            value.byte = a.byte;
            if matches!(kind, S16 | U16) {
                value.word = a.word;
            }
            value.properties = match kind {
                S8 => S8 | S16,
                U8 => U8 | U16 | S16,
                _ => kind,
            };
        } else if copies && w & 0xfff0707f == 0x13 {
            copy = Some(src(rewritten));
        } else {
            value.properties = match w & 0x707f {
                0x0003 => S8 | S16,
                0x1003 => S16,
                0x4003 => U8 | U16 | S16,
                0x5003 => U16,
                0x7013 if w >> 20 == 0xf00 => CLEAR8,
                0x1013 if w >> 20 == 16 => CLEAR8 | CLEAR16,
                0x5013 if w >> 20 == 16 => U16,
                0x5013 if w >> 20 == 0x410 => S16,
                0x13 if src(w) == 0 => S16,
                _ => 0,
            };
            if w & 0xfe00707f == 0x6033 {
                if a.has(CLEAR8) {
                    value.byte = b.byte;
                }
                if a.has(CLEAR16) {
                    value.word = b.word;
                }
            }
        }
        if let Some(s) = copy {
            value = regs[s];
            if s == d || value.full == regs[d].full {
                code[i - 1] = NOP;
            } else {
                code[i - 1] = 0x13 | (d as u32) << 7 | (s as u32) << 15;
                value.source = s as u8;
            }
        }
        regs[d] = value;
    }
}
