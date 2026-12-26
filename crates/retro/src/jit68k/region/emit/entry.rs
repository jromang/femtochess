//! The start of an image, which loads the guest's registers and goes to the code of its program
//! counter, and the end, which puts them back.
use super::{
    A, BANK_BYTES, BASE, Builder, EA, Emitter, FIELDS, FRAME, FRAME_BYTES, GUEST, LIMIT, P, PAGE,
    RAM, ROM_BYTES, SAVED, SP, STEPS, T, Test, V, ZERO, slots,
};

impl Builder<'_> {
    pub(super) fn entry(&mut self) -> std::ops::Range<usize> {
        // Only checked even offsets can reach the indirect jump.
        self.table_address(EA);
        let role = self.role();
        let stack = if self.hash_bytes != 0 || role.is_some() {
            80
        } else {
            64
        };
        self.addi(SP, SP, -stack);
        if self.anchor.is_some() {
            self.li(V, 2048);
            self.skip(Test::Eq, BANK_BYTES, ZERO, 1);
            self.add(BANK_BYTES, BANK_BYTES, V);
            self.sw(BANK_BYTES, SP, 64);
            self.sw(ZERO, SP, 68);
        } else if self.hash_bytes != 0 || role.is_some() {
            self.sw(BANK_BYTES, SP, 64);
        }
        for (slot, r) in slots(0).zip(SAVED) {
            self.sw(r, SP, slot);
        }
        self.sw(FRAME_BYTES, SP, 52);
        self.sw(EA, SP, 56);
        if self.rom {
            if self.anchor.is_some() {
                self.li(T, 2048);
                self.add(ROM_BYTES, ROM_BYTES, T);
            }
            self.sw(ROM_BYTES, SP, 60);
        }
        let start = self.code.len();
        if let Some(expected) = self.classic_a5 {
            // ROM starts at zero. Use the spare base register to address
            // the middle of the data window with signed RV32 displacements.
            self.li(BASE, 0x2000);
            self.add(BASE, RAM, BASE);
            self.li(LIMIT, expected);
        } else {
            self.li(BASE, self.base);
            self.li(LIMIT, self.limit());
        }
        for (i, r) in GUEST.iter() {
            self.lw(r, FRAME_BYTES, 4 * i);
        }
        self.mov(T, FRAME_BYTES);
        for (slot, r) in slots(64).zip(FIELDS) {
            let latches = r == STEPS && self.cache_status();
            self.lw(r, T, if latches { 88 } else { slot });
        }
        // A5 is often a stable pointer into the data segment. Check the
        // assumption once on entry, before jumping to any guest label.
        let mut mismatch = None;
        if let Some(anchor) = self.anchor {
            // Bias RAM by half an immediate range. A whole 4 KiB
            // page now fits in the signed load/store displacement.
            self.li(T, 2048);
            self.add(RAM, RAM, T);
            self.frame();
            self.lw(T, SP, 52);
            self.lw(P, T, 64);
            self.li(T, anchor);
            self.skip(Test::Eq, T, PAGE, 1);
            mismatch = Some(self.code.hole());
            self.li(T, self.profile.data_page.unwrap_or(0));
            self.add(PAGE, RAM, T);
        }
        self.dispatch = self.code.len();
        self.lw(EA, SP, 56);
        self.sh1add(T, P, EA);
        self.lw(T, T, 0);
        self.add(T, EA, T);
        self.jump_register(T);
        self.exit = self.code.len();
        if let Some(mismatch) = mismatch {
            self.code.jump_here(mismatch);
        }
        if let Some(role) = role {
            self.handoff(role);
        }
        if self.anchor.is_some() {
            self.lw(STEPS, SP, 68);
        }
        self.lw(T, SP, 52);
        for (i, r) in GUEST.iter() {
            if r != PAGE || self.anchor.is_none() {
                self.sw(r, T, 4 * i);
            }
        }
        for (slot, r) in slots(64).zip(FIELDS) {
            if r == STEPS && self.cache_status() {
                continue;
            }
            self.sw(r, T, slot);
        }
        let end = self.code.len();
        for (slot, r) in slots(0).zip(SAVED) {
            self.lw(r, SP, slot);
        }
        self.addi(SP, SP, stack);
        self.ret();
        start..end
    }

    // A6 may address any aligned frame in the first 8 KiB of data.
    // Recompute the pointer at entry and on every definition of A6.
    pub(super) fn frame(&mut self) {
        self.predicate = None; // Clobbers both comparison operands.
        self.sub(FRAME, A.at(6), BASE);
        self.li(T, !0x1ffc);
        self.and(T, T, FRAME);
        self.li(P, 0x4000);
        self.add(FRAME, FRAME, RAM);
        self.skip(Test::Eq, T, P, 1);
        self.mov(FRAME, ZERO);
    }

    /// What an offset in the RAM is compared with.
    fn limit(&self) -> u32 {
        if self.is_high() {
            // First word that cannot start a 32-bit read.
            self.ram_size / 2 - 1
        } else if self.is_large() {
            // Not looked at: an access to such a RAM compares its page.
            self.end
        } else {
            self.ram_size
        }
    }
}
