//! Fuse likely paths without changing the meaning of any guest label.
//! The ordinary block remains reachable from the trace's deadline guard.
#[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
use super::profile;
use super::{
    Builder, CV, Error, Flags, Guard, Inst, NZ, Resume, SideExits, TraceMode, Word, ZERO, index,
};

impl Builder<'_> {
    #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
    pub(super) fn profiled_pass(&mut self, targets: &[bool], mode: TraceMode) -> Result<(), Error> {
        let in_place = matches!(
            mode,
            TraceMode::Linear | TraceMode::Strict | TraceMode::InPlace
        );
        let mut starts = profile::PATHS.iter().peekable();
        let mut pc = 0;
        while pc < self.end {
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
        self.bail(self.end);
        if matches!(mode, TraceMode::Layout | TraceMode::Grouped) {
            self.traces(profile::PATHS, targets, mode)?;
        }
        if in_place {
            self.fallbacks(targets)?;
        }
        Ok(())
    }

    pub(super) fn fallbacks(&mut self, targets: &[bool]) -> Result<(), Error> {
        // Complete the deadline exits before publishing fallback copies.
        // Deadline and prediction miss stubs can enter a copy. Other arrivals
        // keep using the fused entry, including back edges in the copy.
        self.exits(true);
        for (site, pc) in std::mem::take(&mut self.cold) {
            let entry = index(pc);
            let hot = self.code.entry(entry);
            let next = self.translate(pc, targets)?;
            let copy = self.code.entry(entry).ok_or(Error::Entry(entry))?;
            self.code.set_jump(site, copy);
            self.code.set_entry(entry, hot);
            self.continue_at(next);
        }
        Ok(())
    }

    // A logical result can drive a branch via NZ alone. If the next
    // definition kills CV, clear it only on intervening side exits.
    // Stop at any internal control flow, which could bypass a definition.
    pub(super) fn defer_clear(&mut self, start: usize, guards: usize) {
        let mut clear = None;
        for i in start..self.code.len() {
            let word = self.code[i];
            if !word.is_plain() && !word.is_open_branch() {
                break;
            }
            if word.reads() & CV.bit() != 0 {
                clear = None;
            }
            if word.writes() & CV.bit() != 0 {
                if let Some(at) = clear {
                    self.code[at] = Word::NOP;
                    for g in &mut self.guards[guards..] {
                        if g.site > at && g.site < i && g.recovery.flags.is_none() {
                            g.recovery.flags = Some(Flags::Logical(NZ, 2));
                        }
                    }
                }
                clear = (word == Inst::copy(CV, ZERO).encode()).then_some(i);
            }
        }
    }

    pub(super) fn continue_at(&mut self, pc: u32) {
        if pc < self.end {
            self.link(pc);
        } else {
            self.bail(pc);
        }
    }

    #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
    fn traces(&mut self, paths: &[&[u16]], targets: &[bool], mode: TraceMode) -> Result<(), Error> {
        if paths.is_empty() {
            return Ok(());
        }
        self.exits(true);
        for row in paths {
            let Some((&start, path)) = row.split_first() else {
                continue;
            };
            let pc = u32::from(start);
            if self.room(2048).is_err() {
                break;
            }
            if self.code.entry(index(pc)).is_none() {
                continue;
            }
            let path = if mode == TraceMode::Layout { &[] } else { path };
            let next = self.translate_path(pc, targets, path, mode)?;
            self.continue_at(next);
        }
        Ok(())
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
            || mode == TraceMode::Strict && targets.get(index(dest)) != Some(&false)
        {
            return false;
        }
        if dest >= self.end || dest & 1 != 0 || !self.prepay {
            return false;
        }
        if self.straight {
            return self.next == dest;
        }
        let Some(&(site, target, conditional)) = self.links.last() else {
            return false;
        };
        if self.word(self.pc) >> 12 != 6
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
            let skip = self.code[site - 1].with_offset(0).map(|skip| {
                let skip = if taken { skip } else { skip.inverted() };
                skip.inst()
            });
            self.code.replace(site - 1, skip);
            let resume = if other < self.end {
                Resume::Linked(other)
            } else {
                Resume::Interpret(other)
            };
            self.guards.push(Guard {
                site: site - 1,
                recovery: super::Recovery {
                    pending: self.cost,
                    prior: self.prior + 1,
                    ..self.recovery(resume)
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
