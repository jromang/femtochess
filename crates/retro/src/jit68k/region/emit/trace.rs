//! Fuse likely paths without changing the meaning of any guest label.
//! The ordinary block remains reachable from the trace's deadline guard.
use super::{Builder, CV, Flags, Guard, NZ, Recovery, Resume, SideExits, TraceMode, jal};
#[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
use super::{MAX_WORDS, profile};

impl Builder<'_> {
    #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
    pub(super) fn profiled_pass(&mut self, targets: &[bool], mode: TraceMode) -> Option<()> {
        let in_place = matches!(
            mode,
            TraceMode::Linear | TraceMode::Strict | TraceMode::InPlace
        );
        let mut starts = profile::PATHS.iter().peekable();
        let mut pc = 0;
        while pc < self.text.len() as u32 {
            while starts.next_if(|path| u32::from(path[0]) < pc).is_some() {}
            let Some(row) = starts.next_if(|path| u32::from(path[0]) == pc) else {
                pc = self.translate(pc, targets)?;
                continue;
            };
            if in_place {
                pc = self.translate_path(pc, targets, &row[1..], mode)?;
            } else {
                // Redirect sequential arrivals as well as table lookups.
                self.link(pc);
                pc = self.translate(pc, targets)?;
                if mode == TraceMode::Inline {
                    self.continue_at(pc);
                    self.traces(std::slice::from_ref(row), targets, mode)?;
                }
            }
        }
        self.bail(self.text.len() as u32);
        if matches!(mode, TraceMode::Layout | TraceMode::Grouped) {
            self.traces(profile::PATHS, targets, mode)?;
        }
        if in_place {
            self.fallbacks(targets)?;
        }
        Some(())
    }

    pub(super) fn fallbacks(&mut self, targets: &[bool]) -> Option<()> {
        // Complete the deadline exits before publishing fallback copies.
        // Deadline and prediction miss stubs can enter a copy. Other arrivals
        // keep using the fused entry, including back edges in the copy.
        self.exits(true)?;
        for (site, pc) in std::mem::take(&mut self.cold) {
            let index = 1 + pc as usize / 2;
            let hot = self.code[index];
            let next = self.translate(pc, targets)?;
            self.code[site] = jal(self.code[index] as i32 + 4 - site as i32 * 4);
            self.code[index] = hot;
            self.continue_at(next);
        }
        Some(())
    }

    // A logical result can drive a branch via NZ alone. If the next
    // definition kills CV, clear it only on intervening side exits.
    // Stop at any internal control flow, which could bypass a definition.
    pub(super) fn defer_clear(&mut self, start: usize, guards: usize) {
        let mut clear = None;
        for i in start..self.code.len() {
            let w = self.code[i];
            let op = w & 127;
            match op {
                0x13 | 0x33 | 0x03 | 0x37 | 0x23 => (),
                0x63 if w & 0xfe00_0f80 == 0 => (),
                _ => break,
            }
            if op != 0x37 && (w >> 15) & 31 == CV
                || matches!(op, 0x23 | 0x33 | 0x63) && (w >> 20) & 31 == CV
            {
                clear = None;
            }
            if !matches!(op, 0x23 | 0x63) && (w >> 7) & 31 == CV {
                if let Some(at) = clear {
                    self.code[at] = 0x13;
                    for g in &mut self.guards[guards..] {
                        if g.site > at && g.site < i && g.recovery.flags.is_none() {
                            g.recovery.flags = Some(Flags::Logical(NZ, 2));
                        }
                    }
                }
                clear = (w == 0x13 | CV << 7).then_some(i);
            }
        }
    }

    pub(super) fn continue_at(&mut self, pc: u32) {
        if pc < self.text.len() as u32 {
            self.link(pc);
        } else {
            self.bail(pc);
        }
    }

    #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
    fn traces(&mut self, paths: &[&[u16]], targets: &[bool], mode: TraceMode) -> Option<()> {
        if paths.is_empty() {
            return Some(());
        }
        self.exits(true)?;
        for row in paths {
            let (&start, path) = row.split_first()?;
            let pc = u32::from(start);
            if self.code.len() + 2048 > MAX_WORDS {
                break;
            }
            if self.code[1 + pc as usize / 2] == 0 {
                continue;
            }
            let path = if mode == TraceMode::Layout { &[] } else { path };
            let next = self.translate_path(pc, targets, path, mode)?;
            self.continue_at(next);
        }
        Some(())
    }

    // Only edges produced by an actual Bcc/BRA/BSR can be folded.
    // The branch has run on both paths, including any BSR stack write.
    pub(super) fn follow(
        &mut self,
        dest: u32,
        targets: &[bool],
        mode: TraceMode,
        resume_scan: &mut Option<u32>,
    ) -> bool {
        if matches!(mode, TraceMode::Linear | TraceMode::Strict) && self.next != dest
            || mode == TraceMode::Strict && targets.get(dest as usize / 2) != Some(&false)
        {
            return false;
        }
        if dest >= self.text.len() as u32 || dest & 1 != 0 || !self.prepay {
            return false;
        }
        if self.straight {
            return self.next == dest;
        }
        let Some(&(site, target, conditional)) = self.links.last() else {
            return false;
        };
        if self.text[self.pc as usize] >> 4 != 6
            || site + 1 != self.code.len()
            || (dest != target && (!conditional || self.next != dest))
        {
            return false;
        }
        self.links.pop();
        self.code.pop();
        if conditional && target != self.next {
            let taken = dest == target;
            let other = if taken { self.next } else { target };
            // The original instruction skips a JAL when the condition
            // is false. Invert it if fallthrough is the predicted edge.
            self.code[site - 1] &= !0xfe00_0f80;
            if !taken {
                self.code[site - 1] ^= 0x1000;
            }
            self.guards.push(Guard {
                site: site - 1,
                recovery: Recovery {
                    resume: if other < self.text.len() as u32 {
                        Resume::Linked(other)
                    } else {
                        Resume::Interpret(other)
                    },
                    pending: self.cost,
                    prior: self.prior + 1,
                    flags: None,
                    rom_probe: None,
                    merge_byte: None,
                    replay: super::live::Replay::default(),
                },
            });
        } else if conditional {
            self.code.pop();
        }
        // A taken edge leaves the linear scan. Publish all skipped PCs
        // normally, even if a later edge in this trace turns back.
        if mode == TraceMode::InPlace && dest != self.next {
            resume_scan.get_or_insert(self.next);
        }
        self.next = dest;
        self.predicate = None;
        true
    }
}
