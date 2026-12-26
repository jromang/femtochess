//! Keep the 68000 register file live across V5 rendezvous. A non-null
//! fourth argument is supplied only by the dual-CPU scheduler. A native
//! instruction can read the cached status but never mutate a latch.
use super::{Builder, EA, Emitter, Hole, LEFT, P, Reg, SP, T, Test, V, ZERO};
use crate::eag68k::{Handoff, LINK_SLICE};
use femtochess_rv32::Fence;
use std::mem::offset_of;

/// The offset of a field, which is in the first bytes of a small structure.
const fn field(offset: usize) -> u32 {
    assert!(offset < 256);
    offset.to_le_bytes()[0] as u32
}

const REQUEST: u32 = field(offset_of!(Handoff<'_>, request));
const REPLY: u32 = field(offset_of!(Handoff<'_>, reply));
const RESPONSE: u32 = field(offset_of!(Handoff<'_>, response));
const LIMIT: u32 = field(offset_of!(Handoff<'_>, limit));
const THROUGH: u32 = field(offset_of!(Handoff<'_>, through));
const TARGET: u32 = field(offset_of!(Handoff<'_>, target));

/// A branch forward whose destination comes later.
struct Forward {
    hole: Hole,
    test: Test,
    a: Reg,
    b: Reg,
}

pub(super) enum Role {
    Primary,
    Secondary,
}

impl Builder<'_> {
    pub(super) fn v5_role(&self) -> Option<Role> {
        let map = self.classic?;
        match (self.base, map.ram, self.ram_base, map.rom) {
            (0, 0x4000, 0x104000, 0x20000) => Some(Role::Primary),
            (0, 0x4000, 0x44000, 0x10000) => Some(Role::Secondary),
            _ => None,
        }
    }

    fn forward(&mut self, test: Test, a: Reg, b: Reg) -> Forward {
        let hole = self.code.hole();
        Forward { hole, test, a, b }
    }

    /// The branch goes here.
    fn land(&mut self, from: Forward) {
        self.code.branch_here(from.hole, from.test, from.a, from.b);
    }

    pub(super) fn handoff(&mut self, role: Role) {
        self.lw(EA, SP, 64);
        let ordinary = self.forward(Test::Eq, EA, ZERO);
        let guard = self.forward(Test::Lt, ZERO, LEFT);
        // Only even PCs within the dispatch table may resume. Rotating
        // puts the alignment bit above the unsigned word index.
        self.rori(T, P, 1);
        self.li(V, self.end / 2);
        let outside = self.forward(Test::Geu, T, V);
        self.sw(P, SP, 68);
        match role {
            Role::Primary => self.primary(),
            Role::Secondary => self.secondary(),
        }
        self.lw(P, SP, 68);
        for at in [ordinary, guard, outside] {
            self.land(at);
        }
    }

    fn redispatch(&mut self) {
        self.lw(P, SP, 68);
        self.jump_to(self.dispatch);
    }

    // Poll until T has V's epoch, or the peer unwinds (STOP = -1).
    // Only the matching load needs acquire ordering.
    fn receive(&mut self, slot: u32) {
        #[cfg(feature = "bench-waits")]
        const TIMING: u32 = field(offset_of!(Handoff<'_>, timing));
        #[cfg(feature = "bench-waits")]
        {
            self.read_cycles(P);
            self.sw(P, EA, TIMING + 4);
        }
        let poll = self.code.len();
        self.lw(P, EA, slot);
        self.lw(T, P, 0);
        self.addi(P, T, 1);
        let stopped = self.forward(Test::Eq, P, ZERO);
        self.xor(P, T, V);
        self.branch_to(Test::Lt, P, ZERO, poll);
        self.land(stopped);
        self.fence(Fence::Acquire);
        #[cfg(feature = "bench-waits")]
        {
            // T holds the message and V the expected epoch. Preserve both.
            self.read_cycles(P);
            self.sw(V, EA, TIMING + 8);
            self.lw(V, EA, TIMING + 4);
            self.sub(P, P, V);
            self.lw(V, EA, TIMING);
            self.add(P, P, V);
            self.sw(P, EA, TIMING);
            self.lw(V, EA, TIMING + 8);
        }
    }

    fn publish(&mut self, slot: u32, value: Reg) {
        self.lw(P, EA, slot);
        self.fence(Fence::Release);
        self.sw(value, P, 0);
    }

    fn primary(&mut self) {
        // LEFT is zero or negative. Charge the exact overshoot and
        // reserve another full slice before promising it to the worker.
        self.li(T, LINK_SLICE);
        self.sub(T, T, LEFT);
        self.lw(P, EA, THROUGH);
        self.add(P, P, T);
        self.lw(V, EA, LIMIT);
        let timer = self.forward(Test::Ltu, V, P);
        self.sw(P, EA, THROUGH);
        self.addi(P, P, LINK_SLICE);
        self.sw(P, EA, TARGET);
        self.li(LEFT, LINK_SLICE);
        self.lw(V, EA, RESPONSE);
        self.li(P, Handoff::DEFERRED);
        let quiet = self.forward(Test::Eq, V, P);

        // Form epoch | FINAL | NEXT | clocks. V predicts an unchanged
        // reply. A new latch, quiet period or STOP must go back to Rust
        // before any further guest instruction can observe the old view.
        self.li(P, Handoff::FLIP);
        self.xor(V, V, P);
        self.and(P, P, V);
        self.or(T, T, P);
        self.li(P, Handoff::PRIVATE << 24);
        self.or(T, T, P);
        self.publish(REQUEST, T);
        self.receive(REPLY);
        self.sw(T, EA, RESPONSE);
        let changed = self.forward(Test::Ne, T, V);
        self.land(quiet);
        self.redispatch();
        self.land(changed);
        self.land(timer);
    }

    fn secondary(&mut self) {
        let waiting = Handoff::poll_range(self.text).map(|(start, bytes)| {
            self.offset(T, P, start.wrapping_neg());
            self.sltiu(T, T, bytes);
            self.forward(Test::Ne, T, ZERO)
        });
        self.lw(V, EA, RESPONSE);
        self.receive(REQUEST);
        // Compare flags excluding the epoch, latch bytes and duration.
        // STOP, reset, reads, writes and no NEXT all go to Rust.
        self.slli(P, T, 1);
        self.srli(P, P, 25);
        self.xori(P, P, Handoff::PRIVATE);
        let changed = self.forward(Test::Ne, P, ZERO);
        self.zx(T, T, 1);
        self.lw(P, EA, THROUGH);
        self.add(T, T, P);
        self.lw(P, EA, LIMIT);
        let timer = self.forward(Test::Ltu, P, T);

        // Finish any extra cycles the main CPU actually used. Do not
        // reply until the instruction crossing that deadline ran.
        self.lw(P, EA, TARGET);
        self.sub(LEFT, LEFT, P);
        self.add(LEFT, LEFT, T);
        self.sw(T, EA, TARGET);
        let extra = self.forward(Test::Lt, ZERO, LEFT);
        self.sw(T, EA, THROUGH);
        self.addi(T, T, LINK_SLICE);
        self.sw(T, EA, TARGET);
        self.addi(LEFT, LEFT, LINK_SLICE);
        self.li(T, Handoff::FLIP);
        self.xor(T, T, V);
        self.sw(T, EA, RESPONSE);
        self.publish(REPLY, V);
        self.land(extra);
        self.redispatch();
        self.land(timer);
        self.land(changed);
        if let Some(at) = waiting {
            self.land(at);
        }
    }
}
