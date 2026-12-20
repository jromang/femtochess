//! Value numbering and allocation on the common, pre-compression RV32
//! operations. No memory value is assumed constant. Calls, return paths
//! and indirect transfers preserve the register contract of every emitter.
#[derive(Debug, Default)]
pub struct Stats {
    pub samples: u32,
    pub ranges: u32,
    pub constants: u32,
    pub dead: u32,
    pub allocated: u32,
    pub fused: u32,
    pub loops: u32,
}

// A temporary has one definition in a straight-line block. Inputs 0..31
// are fixed by the guest ABI. The remaining value IDs name instructions.
// At every join we reconstruct the original register assignment.
const NOP: u32 = 0x13;
type Value = u16;
const FIRST: usize = 32;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Alu,
    Immediate,
    Upper,
    Load,
    Store,
    Branch,
    Jump,
    Barrier,
}

#[derive(Clone, Copy, Debug)]
struct Inst {
    kind: Kind,
    word: u32,
    dst: u8,
    a: u8,
    b: u8,
    inputs: [Value; 2],
    entry: bool,
    live: u32, // physical registers live *after* this operation
}
impl Inst {
    fn lift(word: u32) -> Self {
        let d = ((word >> 7) & 31) as u8;
        let s = ((word >> 15) & 31) as u8;
        let t = ((word >> 20) & 31) as u8;
        let (kind, dst, a, b) = match word & 127 {
            0x33 => (Kind::Alu, d, s, t),
            0x13 => (Kind::Immediate, d, s, 0),
            0x37 => (Kind::Upper, d, 0, 0),
            3 => (Kind::Load, d, s, 0),
            0x23 => (Kind::Store, 0, s, t),
            0x63 => (Kind::Branch, 0, s, t),
            0x6f if d == 0 => (Kind::Jump, 0, 0, 0),
            // Helper calls, returns and indirect dispatch expose all
            // registers. Do not move or discard anything across them.
            _ => (Kind::Barrier, 0, 0, 0),
        };
        Self {
            kind,
            dst,
            a,
            b,
            word,
            inputs: [0; 2],
            entry: false,
            live: 0,
        }
    }
    fn rewrite(&mut self, word: u32) {
        *self = Self {
            entry: self.entry,
            live: self.live,
            ..Self::lift(word)
        };
    }
    fn end(self) -> bool {
        matches!(self.kind, Kind::Barrier | Kind::Jump | Kind::Branch)
    }
    fn target(self, i: usize) -> Option<usize> {
        let d = match self.kind {
            Kind::Branch => super::compact::branch_offset(self.word),
            Kind::Jump => super::compact::jump_offset(self.word),
            _ => return None,
        };
        i.checked_add_signed((d as i32 / 4) as isize)
    }
    fn before(self) -> u32 {
        if self.kind == Kind::Barrier {
            return u32::MAX;
        }
        (self.live & !(1 << self.dst)) | (1 << self.a) | (1 << self.b)
    }
    fn constant(self, a: Option<u32>, b: Option<u32>) -> Option<u32> {
        let imm = (self.word as i32 >> 20) as u32;
        let f = self.word >> 12 & 7;
        Some(match self.kind {
            Kind::Upper => self.word & !4095,
            Kind::Immediate => match f {
                0 => a?.wrapping_add(imm),
                1 if imm < 32 => a? << imm,
                2 => u32::from((a? as i32) < (imm as i32)),
                3 => u32::from(a? < imm),
                4 => a? ^ imm,
                5 if imm < 32 => a? >> imm,
                5 if (1024..1056).contains(&imm) => ((a? as i32) >> (imm & 31)) as u32,
                6 => a? | imm,
                7 => a? & imm,
                _ => return None,
            },
            Kind::Alu => match (self.word >> 25, f) {
                (0, 0) => a?.wrapping_add(b?),
                (32, 0) => a?.wrapping_sub(b?),
                (0, 1) => a?.wrapping_shl(b?),
                (0, 4) => a? ^ b?,
                (0, 5) => a?.wrapping_shr(b?),
                (0, 6) => a? | b?,
                (0, 7) => a? & b?,
                (16, 2 | 4 | 6) => b?.wrapping_add(a? << (f / 2)),
                _ => return None,
            },
            _ => return None,
        })
    }
}

// Direct edges preserve the whole guest state. Solve liveness across
// back edges too, including flags consumed in out-of-line recovery code.
fn liveness(ops: &mut [Inst]) {
    for op in ops.iter_mut() {
        op.live = 0;
    }
    for _ in 0..24 {
        let mut changed = false;
        let mut next = u32::MAX;
        for i in (0..ops.len()).rev() {
            let op = ops[i];
            let taken = op
                .target(i)
                .and_then(|j| ops.get(j))
                .map_or(u32::MAX, |v| v.before());
            let live = match op.kind {
                Kind::Branch => next | taken,
                Kind::Jump => taken,
                Kind::Barrier => u32::MAX,
                _ => next,
            };
            changed |= live != op.live;
            ops[i].live = live;
            next = ops[i].before();
        }
        if !changed {
            return;
        }
    }
    // A pathological graph should only reduce optimization.
    for op in ops {
        op.live = u32::MAX;
    }
}

fn number(ops: &mut [Inst]) {
    let mut defs: [Value; 32] = std::array::from_fn(|r| r as Value);
    for (i, op) in ops.iter_mut().enumerate() {
        op.inputs = [defs[op.a as usize], defs[op.b as usize]];
        if op.dst != 0 {
            defs[op.dst as usize] = (FIRST + i) as Value;
        }
    }
}

fn fold(ops: &mut [Inst], stats: &mut Stats) {
    let mut known = [None; 32];
    known[0] = Some(0);
    for op in ops {
        let a = known[op.a as usize];
        let b = known[op.b as usize];
        let value = op.constant(a, b);
        if op.dst != 0 {
            let d = u32::from(op.dst) << 7;
            if let Some(k) = value {
                let w = if (-2048..2048).contains(&(k as i32)) {
                    0x13 | d | k << 20
                } else if k & 4095 == 0 {
                    0x37 | d | k
                } else {
                    op.word
                };
                if w != op.word {
                    op.rewrite(w);
                    stats.constants += 1;
                }
            } else if op.kind == Kind::Alu
                && op.word >> 25 == 0
                && matches!(op.word >> 12 & 7, 0 | 2 | 3 | 4 | 6 | 7)
                && let Some(k) = b
                && (-2048..2048).contains(&(k as i32))
            {
                op.rewrite((op.word & 0xfff80) | 0x13 | k << 20);
                stats.constants += 1;
            }
            known[op.dst as usize] = value;
        }
    }
}

// Skip an invariant literal on a back edge only if every path since
// its definition kept the same value. Independent labels break the proof.
fn loops(ops: &mut [Inst], stats: &mut Stats) {
    for i in 1..ops.len() {
        let op = ops[i];
        let Some(j) = op.target(i) else { continue };
        if j >= i {
            continue;
        }
        let first = ops[j];
        if first.dst != 0
            && (first.kind == Kind::Upper || first.kind == Kind::Immediate && first.a == 0)
            && ops[j + 1..=i]
                .iter()
                .all(|v| !v.entry && v.dst != first.dst && v.kind != Kind::Barrier)
        {
            let d = ((j + 1) as i32 - i as i32) * 4;
            ops[i].rewrite(if op.kind == Kind::Jump {
                super::jal(d)
            } else {
                super::compact::branch(op.word, d as u32)
            });
            ops[j + 1].entry = true;
            stats.loops += 1;
        }
        // Lower the common inverse exit test plus loop latch to one branch.
        if op.kind == Kind::Jump
            && !ops[i].entry
            && ops[i - 1].kind == Kind::Branch
            && ops[i - 1].target(i - 1) == Some(i + 1)
        {
            let to = ops[i].target(i).expect("validated loop target");
            let delta = (to as i32 - i as i32 + 1) * 4;
            if (-4096..4096).contains(&delta) {
                let w = ops[i - 1].word;
                ops[i - 1].rewrite(super::compact::branch(w ^ 0x1000, delta as u32));
                ops[i].rewrite(NOP);
                stats.loops += 1;
            }
        }
    }
}

fn fuse(ops: &mut [Inst], stats: &mut Stats) {
    number(ops);
    for i in 1..ops.len() {
        let prev = ops[i - 1];
        let op = ops[i];
        let id = (i - 1 + FIRST) as Value;
        if prev.word & 0x707f == 0x13
            && prev.dst != 0
            && op.inputs[0] == id
            && op.inputs[1] != id
            && (op.dst == prev.dst || op.live & (1 << prev.dst) == 0)
            && (op.kind == Kind::Load || op.kind == Kind::Store || op.word & 0x707f == 0x13)
        {
            let store = op.kind == Kind::Store;
            let offset = if store {
                ((op.word as i32 >> 25) << 5) | (op.word as i32 >> 7 & 31)
            } else {
                op.word as i32 >> 20
            };
            let sum = (prev.word as i32 >> 20) + offset;
            if (-2048..2048).contains(&sum) {
                let imm = sum as u32;
                let base = u32::from(prev.a) << 15;
                let w = if store {
                    (op.word & 0x01f0707f) | base | (imm & 31) << 7 | (imm & 0xfe0) << 20
                } else {
                    (op.word & 0x7fff) | base | imm << 20
                };
                ops[i - 1].rewrite(NOP);
                ops[i].rewrite(w);
                stats.fused += 1;
                continue;
            }
        }
        if prev.kind != Kind::Immediate
            || prev.dst == 0
            || op.kind != Kind::Alu
            || op.word & 0xfe00707f != 0x33
        {
            continue;
        }
        let base = match op.inputs {
            [a, b] if a == id && b != id => op.b,
            [a, b] if b == id && a != id => op.a,
            _ => continue,
        };
        let shift = prev.word >> 20;
        if prev.word & 0x707f == 0x1013
            && (1..=3).contains(&shift)
            && (op.dst == prev.dst || op.live & (1 << prev.dst) == 0)
        {
            ops[i - 1].rewrite(NOP);
            ops[i].rewrite(
                0x20000033
                    | shift << 13
                    | u32::from(base) << 20
                    | u32::from(prev.a) << 15
                    | u32::from(op.dst) << 7,
            );
            stats.fused += 1;
        }
    }
}

// Linear scan of local value lifetimes. Prefer the compact RV32C bank
// for short-lived temporaries. Values needed by successors stay pinned.
// No spill slot or additional stack space in generated code.
fn allocate(ops: &mut [Inst], stats: &mut Stats) {
    number(ops);
    for i in 0..ops.len() {
        let d = ops[i].dst;
        if d < 5 || (8..16).contains(&d) {
            continue;
        }
        let id = (FIRST + i) as Value;
        let Some(last) = ops[i + 1..]
            .iter()
            .rposition(|v| v.inputs.contains(&id))
            .map(|k| k + i + 1)
        else {
            continue;
        };
        if ops[last].live & (1 << d) != 0 && ops[last].dst != d {
            continue;
        }
        let mut free = 0xff00u32 & !ops[i].live;
        for v in &ops[i + 1..=last] {
            free &= !((1 << v.a) | (1 << v.b) | (1 << v.dst));
        }
        if free == 0 {
            continue;
        }
        let r = free.trailing_zeros();
        let rename = |mut v: Inst, j: usize| {
            if j == i {
                v.word = (v.word & !0xf80) | r << 7;
            }
            if v.inputs[0] == id {
                v.word = (v.word & !(31 << 15)) | r << 15;
            }
            if v.inputs[1] == id {
                v.word = (v.word & !(31 << 20)) | r << 20;
            }
            v.word
        };
        let score = |w| i32::from(super::compact::short(w).is_some());
        let delta: i32 = (i..=last)
            .map(|j| score(rename(ops[j], j)) - score(ops[j].word))
            .sum();
        if delta <= 0 {
            continue;
        }
        for (j, v) in ops.iter_mut().enumerate().take(last + 1).skip(i) {
            let inputs = v.inputs;
            v.rewrite(rename(*v, j));
            v.inputs = inputs;
            if j < last {
                v.live |= 1 << r;
            }
        }
        stats.allocated += 1;
    }
}

fn blocks(ops: &mut [Inst], mut pass: impl FnMut(&mut [Inst])) {
    let mut start = 0;
    for i in 1..ops.len() {
        if ops[i].entry || ops[i - 1].end() {
            pass(&mut ops[start..i]);
            start = i;
        }
    }
    pass(&mut ops[start..]);
}

pub(super) fn optimize(code: &mut [u32], header: usize) -> Option<Stats> {
    let (offsets, body) = code.split_at_mut(header);
    if body.len() >= u16::MAX as usize - FIRST {
        return None;
    }
    let mut stats = Stats::default();
    let mut ops = Vec::new();
    ops.try_reserve_exact(body.len()).ok()?;
    stats.fused += super::optimize::thread_edges(body);
    ops.extend(body.iter().copied().map(Inst::lift));
    for off in offsets {
        ops.get_mut(*off as usize / 4)?.entry = true;
    }
    for i in 0..ops.len() {
        let w = ops[i].word;
        let target = if w & 127 == 0x6f {
            let d = super::compact::jump_offset(w) as i32;
            Some(i.checked_add_signed((d / 4) as isize)?)
        } else {
            ops[i].target(i)
        };
        if let Some(j) = target {
            ops.get_mut(j)?.entry = true;
        }
    }
    loops(&mut ops, &mut stats);
    blocks(&mut ops, |b| fold(b, &mut stats));
    liveness(&mut ops);
    blocks(&mut ops, |b| fuse(b, &mut stats));
    liveness(&mut ops);
    for v in &mut ops {
        if matches!(v.kind, Kind::Upper | Kind::Alu | Kind::Immediate)
            && v.dst != 0
            && v.live & (1 << v.dst) == 0
        {
            v.rewrite(NOP);
            stats.dead += 1;
        }
    }
    blocks(&mut ops, |b| allocate(b, &mut stats));
    for (out, v) in body.iter_mut().zip(ops) {
        *out = v.word;
    }
    Some(stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rv32::{compact::branch, jal};

    #[test]
    fn folds_constants_but_keeps_loads_and_independent_entries() {
        // li x5,4 / addi x6,x5,7 / lw x5,0(x10) / li x5,3 / ret
        let mut code = [0, 0x00400293, 0x00728313, 0x00052283, 0x00300293, 0x8067];
        let mut split = code;
        let stats = optimize(&mut code, 1).unwrap();
        assert_eq!((stats.constants, stats.dead), (1, 1));
        assert_eq!(code, [0, NOP, 0x00b00313, 0x00052283, 0x00300293, 0x8067]);
        split[0] = 4;
        optimize(&mut split, 1).unwrap();
        assert_eq!(split[2], 0x00728313);
    }

    #[test]
    fn fuses_scaled_index_only_when_no_side_exit_needs_it() {
        // slli x5,x10,2 / add x6,x5,x11
        let mut op = [0, 0x00251293, 0x00b28333, 0x00000293, 0x8067];
        let mut keep = op;
        assert_eq!(optimize(&mut op, 1).unwrap().fused, 1);
        assert_eq!(op[2], 0x20b54333);
        keep[3] = 0x8067;
        assert_eq!(optimize(&mut keep, 1).unwrap().fused, 0);
    }

    #[test]
    fn folds_signed_store_offsets_but_preserves_the_stored_value() {
        // addi x5,x10,-8 / sw x6,4(x5) / li x5,0 / ret
        let mut code = [0, 0xff850293, 0x0062a223, 0x293, 0x8067];
        let mut alias = code;
        let mut outside = code;
        alias[2] = 0x0052a223; // sw x5,4(x5) needs the updated x5
        outside[1] = 0x7ff50293;
        assert_eq!(optimize(&mut code, 1).unwrap().fused, 1);
        assert_eq!(code[2], 0xfe652e23);
        assert_eq!(optimize(&mut alias, 1).unwrap().fused, 0);
        assert_eq!(optimize(&mut outside, 1).unwrap().fused, 0);
    }

    #[test]
    fn direct_edge_bypasses_a_shared_jump_but_keeps_its_label() {
        let mut code = [0, 4, jal(4), jal(8), 0x8067, 0x8067];
        assert_eq!(optimize(&mut code, 2).unwrap().fused, 1);
        assert_eq!(&code[2..4], &[jal(12), jal(8)]);
    }

    #[test]
    fn temporary_can_use_a_free_compact_register() {
        // lw x5,0(x10) / sw x5,4(x10) / li x8,0 / li x5,0 / ret
        let mut code = [0, 0x00052283, 0x00552223, 0x413, 0x293, 0x8067];
        let mut pinned = code;
        assert_eq!(optimize(&mut code, 1).unwrap().allocated, 1);
        assert_eq!(&code[1..3], &[0x52403, 0x00852223]);
        pinned[3] = NOP;
        assert_eq!(optimize(&mut pinned, 1).unwrap().allocated, 0);
    }

    #[test]
    fn only_the_proven_back_edge_skips_an_invariant() {
        let mut code = [
            0,
            0x00500293,
            0x00130313,
            branch(0x00531063, (-8i32) as u32),
            0x8067,
        ];
        let mut split = code;
        assert_eq!(optimize(&mut code, 1).unwrap().loops, 1);
        assert_eq!(super::super::compact::branch_offset(code[3]) as i32, -4);
        split[0] = 4;
        assert_eq!(optimize(&mut split, 1).unwrap().loops, 0);
        let mut latch = [0, 0x00130313, branch(0x00530063, 8), jal(-8), 0x8067];
        assert_eq!(optimize(&mut latch, 1).unwrap().loops, 1);
        assert_eq!(latch[3], NOP);
    }
}
