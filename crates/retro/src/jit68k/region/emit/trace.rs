//! Fuse likely paths without changing the meaning of any guest label.
//! The ordinary block remains reachable from the trace's deadline guard.
use super::{Builder, CV, Error, Flags, Guard, Inst, NZ, Resume, SideExits, Word, ZERO, index};

impl Builder<'_> {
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

    // Only edges produced by an actual Bcc/BRA/BSR can be folded.
    // The branch has run on both paths, including any BSR stack write.
    pub(super) fn follow(&mut self, dest: u32) -> bool {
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
            let recovery = self.recovery(resume);
            self.guards.push(Guard {
                site: site - 1,
                recovery: super::Recovery {
                    pending: 0,
                    prior: 0,
                    ..recovery
                },
            });
        } else if conditional {
            self.code.pop();
        }
        self.next = dest;
        self.predicate = None;
        true
    }
}
