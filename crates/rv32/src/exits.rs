//! The ways out of the straight line of the code: checks that branch, when they fail, to a piece of
//! code out of the way which puts the guest's state right and leaves.

use crate::code::open_branch;
use crate::emitter::Emitter;
use crate::{Error, Reg, Test};

/// A check whose exit is still to be written.
#[derive(Clone, Copy, Debug)]
pub struct Guard<R> {
    /// The place of its branch.
    pub site: usize,
    /// All that has to be known to write its exit.
    pub recovery: R,
}

/// What an address of the guest must be, for the access that follows to stay inside a memory. It
/// is counted from that memory's start, or from a place that the checked page tells apart. Each
/// form is the shortest for its case; `scratch` may be the address's own register.
#[derive(Clone, Copy, Debug)]
pub enum Extent {
    /// In the page of `1 << shift` bytes that `page` numbers, and aligned to `1 << align` bytes.
    Page {
        shift: u32,
        align: u32,
        page: Page,
        scratch: Reg,
    },
    /// Not in the `count` pages of `1 << shift` bytes from number `first` on: the guest's text,
    /// which its translation does not see change.
    Outside {
        shift: u32,
        first: u32,
        count: u32,
        scratch: Reg,
    },
    /// Under the size in `limit`, for a byte.
    Under { limit: Reg },
    /// At most `last`, the place of the last access that fits.
    AtMost { last: u32, scratch: Reg },
    /// Aligned to `1 << align` bytes.
    Aligned { align: u32, scratch: Reg },
}

/// Which page of the address space a memory is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Number(u32),
    /// The number is in a register.
    Held(Reg),
}

/// An emitter whose code has checks. Those that fail with the same state share their exit.
pub trait SideExits: Emitter {
    /// The guest's state at a check, as far as its exit depends on it.
    type Recovery: Copy + Eq;
    /// The most instructions that [`recover`](Self::recover) writes.
    const MAX_EXIT_WORDS: usize;
    /// How far, in instructions, the first check may be from its exit. A branch reaches 1,023.
    const FLUSH_AT: usize;

    fn guards(&mut self) -> &mut Vec<Guard<Self::Recovery>>;

    /// Writes the code of an exit.
    fn recover(&mut self, state: Self::Recovery);

    /// Leaves the straight line if `test` passes.
    fn exit_if(&mut self, test: Test, rs1: Reg, rs2: Reg, recovery: Self::Recovery) {
        let site = self.code().len();
        self.guards().push(Guard { site, recovery });
        self.code().push(open_branch(test, rs1, rs2));
    }

    /// Goes on only if `address`, counted from the start of a memory, is within `extent`. Every
    /// access of the guest to an address that is not known in advance comes after one or two of
    /// these: they are what keeps the code inside the memories that it is lent.
    fn mem_guard(&mut self, address: Reg, extent: Extent, recovery: Self::Recovery) {
        match extent {
            Extent::Page {
                shift,
                align,
                page,
                scratch,
            } => {
                self.aligned_page(scratch, address, shift, align);
                let page = self.page_tag(scratch, page);
                self.exit_if(Test::Ne, scratch, page, recovery);
            }
            Extent::Outside {
                shift,
                first,
                count,
                scratch,
            } => {
                self.srli(scratch, address, shift);
                self.page_tag(scratch, Page::Number(first));
                if count == 1 {
                    self.exit_if(Test::Eq, scratch, Reg::ZERO, recovery);
                } else {
                    self.sltiu(scratch, scratch, count);
                    self.exit_if(Test::Ne, scratch, Reg::ZERO, recovery);
                }
            }
            Extent::Under { limit } => self.exit_if(Test::Geu, address, limit, recovery),
            Extent::AtMost { last, scratch } => {
                self.li(scratch, last);
                self.exit_if(Test::Ltu, scratch, address, recovery);
            }
            Extent::Aligned { align, scratch } => {
                match 1u32.checked_shl(align) {
                    Some(size) => self.andi(scratch, address, size - 1),
                    None => {
                        let code = self.code();
                        code.fail(code.len(), Error::Amount(align));
                    }
                }
                self.exit_if(Test::Ne, scratch, Reg::ZERO, recovery);
            }
        }
    }

    /// The register that is equal to `number` if it is that of `page`. A number other than zero is
    /// taken off `number` for that.
    fn page_tag(&mut self, number: Reg, page: Page) -> Reg {
        match page {
            Page::Held(tag) => tag,
            Page::Number(0) => Reg::ZERO,
            Page::Number(page) => {
                self.addi(number, number, page.wrapping_neg());
                Reg::ZERO
            }
        }
    }

    /// Writes the exits of the checks so far, and a jump over them: if `force` says so, or if the
    /// first check would soon be out of reach.
    fn exits(&mut self, force: bool) {
        let Some(first) = self.guards().first().map(|guard| guard.site) else {
            return;
        };
        let pending = self.guards().len() * Self::MAX_EXIT_WORDS;
        if !force && self.code().len() - first + pending < Self::FLUSH_AT {
            return;
        }
        let over = self.code().hole();
        let mut last = None;
        for i in 0..self.guards().len() {
            let Guard { site, recovery } = self.guards()[i];
            let exit = match last {
                Some((state, exit)) if state == recovery => exit,
                _ => {
                    let exit = self.code().len();
                    last = Some((recovery, exit));
                    self.recover(recovery);
                    exit
                }
            };
            self.code().set_destination(site, exit);
        }
        self.guards().clear();
        self.code().jump_here(over);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Code, Word};

    #[derive(Default)]
    struct Checks {
        code: Code,
        guards: Vec<Guard<i32>>,
    }

    impl Emitter for Checks {
        fn code(&mut self) -> &mut Code {
            &mut self.code
        }
    }

    impl SideExits for Checks {
        type Recovery = i32;
        const MAX_EXIT_WORDS: usize = 1;
        const FLUSH_AT: usize = 32;
        fn guards(&mut self) -> &mut Vec<Guard<i32>> {
            &mut self.guards
        }
        fn recover(&mut self, state: i32) {
            self.li(Reg::RA, state);
        }
    }

    #[test]
    fn only_equal_states_share_an_exit() {
        let mut checks = Checks::default();
        for state in [11, 11, 12] {
            checks.exit_if(Test::Ne, Reg::new(5), Reg::new(6), state);
        }
        checks.exits(false);
        assert_eq!(checks.code.len(), 3);
        checks.exits(true);
        assert!(checks.guards.is_empty());
        let offsets: Vec<_> = checks.code.iter().map(|word| word.offset()).collect();
        // To instructions 4, 4 and 5, over which a jump goes.
        assert_eq!(offsets[..4], [16, 12, 12, 12].map(Some));
        assert_eq!(checks.code.len(), 6);
    }

    #[test]
    fn an_exit_out_of_reach_is_an_error() {
        let mut checks = Checks::default();
        checks.exit_if(Test::Eq, Reg::ZERO, Reg::ZERO, 1);
        checks.code.extend([Word::NOP; 1022]);
        checks.exits(true);
        let code = checks.code.finish(crate::Header::Jump);
        assert_eq!(code.err(), Some(Error::Branch(4096)));
    }

    #[test]
    fn a_page_number_proves_the_alignment_too() {
        let mut checks = Checks::default();
        let (address, scratch) = (Reg::new(5), Reg::new(6));
        let page = Extent::Page {
            shift: 14,
            align: 1,
            page: Page::Number(0),
            scratch,
        };
        checks.mem_guard(address, page, 1);
        let mut expected = Code::default();
        expected.rori(scratch, address, 1);
        expected.srli(scratch, scratch, 13);
        assert_eq!(checks.code[..2], expected[..]);
        assert_eq!(checks.guards[0].site, 2);
    }
}
