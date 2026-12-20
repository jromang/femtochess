//! Keep the 68000 register file live across V5 rendezvous. A non-null
//! fourth argument is supplied only by the dual-CPU scheduler. A native
//! instruction can read the cached status but never mutate a latch.
use super::{Builder, EA, LEFT, P, SP, T, V};
use crate::eag68k::{Handoff, LINK_SLICE};
use crate::rv32::{Emitter, compact};
use std::mem::offset_of;

const REQUEST: u32 = offset_of!(Handoff, request) as u32;
const REPLY: u32 = offset_of!(Handoff, reply) as u32;
const RESPONSE: u32 = offset_of!(Handoff, response) as u32;
const LIMIT: u32 = offset_of!(Handoff, limit) as u32;
const THROUGH: u32 = offset_of!(Handoff, through) as u32;
const TARGET: u32 = offset_of!(Handoff, target) as u32;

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

    fn forward(&mut self, cc: u32, a: u32, b: u32) -> usize {
        let at = self.code.len();
        self.emit(0x63 | cc << 12 | a << 15 | b << 20);
        at
    }

    fn resolve(&mut self, at: usize) {
        self.code[at] = compact::branch(self.code[at], (self.code.len() - at) as u32 * 4);
    }

    pub(super) fn handoff(&mut self, role: Role) {
        self.i(0x2003, EA, SP, 64);
        let ordinary = self.forward(0, EA, 0);
        let guard = self.forward(4, 0, LEFT);
        // Only even PCs within the dispatch table may resume. Rotating
        // puts the alignment bit above the unsigned word index.
        self.i(0x5013, T, P, 0x601);
        self.li(V, self.text.len() as u32 / 2);
        let outside = self.forward(7, T, V);
        self.store(P, SP, 68, 2);
        match role {
            Role::Primary => self.primary(),
            Role::Secondary => self.secondary(),
        }
        self.i(0x2003, P, SP, 68);
        for at in [ordinary, guard, outside] {
            self.resolve(at);
        }
    }

    fn redispatch(&mut self) {
        self.i(0x2003, P, SP, 68);
        self.jump(self.dispatch);
    }

    // Poll until T has V's epoch, or the peer unwinds (STOP = -1).
    // Only the matching load needs acquire ordering.
    fn receive(&mut self, slot: u32) {
        #[cfg(feature = "bench-waits")]
        const TIMING: u32 = offset_of!(Handoff, timing) as u32;
        #[cfg(feature = "bench-waits")]
        {
            self.emit(0xc0002073 | P << 7); // rdcycle
            self.store(P, EA, TIMING + 4, 2);
        }
        let poll = self.code.len();
        self.i(0x2003, P, EA, slot);
        self.i(0x2003, T, P, 0);
        self.imm(P, T, 1);
        let stopped = self.forward(0, P, 0);
        self.i(0x4033, P, T, V);
        self.emit(compact::branch(
            0x4063 | P << 15,
            ((poll as i32 - self.code.len() as i32) * 4) as u32,
        ));
        self.resolve(stopped);
        self.emit(0x0230000f); // fence r,rw
        #[cfg(feature = "bench-waits")]
        {
            // T holds the message and V the expected epoch. Preserve both.
            self.emit(0xc0002073 | P << 7);
            self.store(V, EA, TIMING + 8, 2);
            self.i(0x2003, V, EA, TIMING + 4);
            self.i(0x40000033, P, P, V);
            self.i(0x2003, V, EA, TIMING);
            self.i(0x33, P, P, V);
            self.store(P, EA, TIMING, 2);
            self.i(0x2003, V, EA, TIMING + 8);
        }
    }

    fn publish(&mut self, slot: u32, value: u32) {
        self.i(0x2003, P, EA, slot);
        self.emit(0x0310000f); // fence rw,w
        self.store(value, P, 0, 2);
    }

    fn primary(&mut self) {
        // LEFT is zero or negative. Charge the exact overshoot and
        // reserve another full slice before promising it to the worker.
        self.li(T, LINK_SLICE);
        self.sub(T, T, LEFT);
        self.i(0x2003, P, EA, THROUGH);
        self.add(P, P, T);
        self.i(0x2003, V, EA, LIMIT);
        let timer = self.forward(6, V, P);
        self.store(P, EA, THROUGH, 2);
        self.imm(P, P, LINK_SLICE);
        self.store(P, EA, TARGET, 2);
        self.li(LEFT, LINK_SLICE);
        self.i(0x2003, V, EA, RESPONSE);
        self.li(P, Handoff::DEFERRED);
        let quiet = self.forward(0, V, P);

        // Form epoch | FINAL | NEXT | clocks. V predicts an unchanged
        // reply. A new latch, quiet period or STOP must go back to Rust
        // before any further guest instruction can observe the old view.
        self.li(P, Handoff::FLIP);
        self.i(0x4033, V, V, P);
        self.i(0x7033, P, P, V);
        self.i(0x6033, T, T, P);
        self.li(P, Handoff::PRIVATE << 24);
        self.i(0x6033, T, T, P);
        self.publish(REQUEST, T);
        self.receive(REPLY);
        self.store(T, EA, RESPONSE, 2);
        let changed = self.forward(1, T, V);
        self.resolve(quiet);
        self.redispatch();
        self.resolve(changed);
        self.resolve(timer);
    }

    fn secondary(&mut self) {
        let waiting = Handoff::poll_range(self.text).map(|(start, bytes)| {
            self.offset(T, P, start.wrapping_neg());
            self.i(0x3013, T, T, bytes);
            self.forward(1, T, 0)
        });
        self.i(0x2003, V, EA, RESPONSE);
        self.receive(REQUEST);
        // Compare flags excluding the epoch, latch bytes and duration.
        // STOP, reset, reads, writes and no NEXT all go to Rust.
        self.i(0x1013, P, T, 1);
        self.i(0x5013, P, P, 25);
        self.i(0x4013, P, P, Handoff::PRIVATE);
        let changed = self.forward(1, P, 0);
        self.zx(T, T, 1);
        self.i(0x2003, P, EA, THROUGH);
        self.add(T, T, P);
        self.i(0x2003, P, EA, LIMIT);
        let timer = self.forward(6, P, T);

        // Finish any extra cycles the main CPU actually used. Do not
        // reply until the instruction crossing that deadline ran.
        self.i(0x2003, P, EA, TARGET);
        self.sub(LEFT, LEFT, P);
        self.add(LEFT, LEFT, T);
        self.store(T, EA, TARGET, 2);
        let extra = self.forward(4, 0, LEFT);
        self.store(T, EA, THROUGH, 2);
        self.imm(T, T, LINK_SLICE);
        self.store(T, EA, TARGET, 2);
        self.imm(LEFT, LEFT, LINK_SLICE);
        self.li(T, Handoff::FLIP);
        self.i(0x4033, T, T, V);
        self.store(T, EA, RESPONSE, 2);
        self.publish(REPLY, V);
        self.resolve(extra);
        self.redispatch();
        self.resolve(timer);
        self.resolve(changed);
        if let Some(at) = waiting {
            self.resolve(at);
        }
    }
}
