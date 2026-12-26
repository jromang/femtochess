//! Fold polling loops that also maintain a byte counter in ordinary RAM.
//! Each path must overwrite every register it uses, read invariant halfwords
//! and return to the increment. Keep a complete iteration for the actual
//! loads, flags, delay slots and the full-width result of the last ADD.
#[cfg(feature = "sparc-jit-check")]
use super::COUNT;
use super::{Builder, Emitter, GLOBAL, LEFT, T, Test, X, Y, ZERO, branch_distance, small};

#[derive(Clone, Copy)]
struct Check {
    offset: i32,
    mask: i32,
    zero: bool,
}

struct Path {
    tests: Vec<Check>,
    clocks: u32,
    steps: u32,
}

fn paths(code: &[u32]) -> Option<(i32, Vec<Path>)> {
    let &[load, add, store, ..] = code else {
        return None;
    };
    let reg = load >> 25 & 31;
    if load & 0xc1ff_e000 != 0xc008_e000
        || matches!(reg, 0 | 3)
        || add != 0x8000_2001 | reg << 25 | reg << 14
        || store != load | 4 << 19
    {
        return None;
    }
    let byte = small(load)?;
    let mut paths = Vec::new();
    // Bound both the compile-time search and the amount of emitted code.
    let mut pending = vec![(
        3,
        None,
        Path {
            tests: Vec::new(),
            clocks: 6,
            steps: 3,
        },
    )];
    let code = &code[..code.len().min(48)];
    while let Some((mut i, mut value, mut path)) = pending.pop() {
        if path.tests.len() >= 5 || paths.len() == 2 {
            continue;
        }
        while let Some(&w) = code.get(i) {
            if w & 0xc1ff_e000 == 0xc010_e000 {
                // LDUH [%g3 + k], rd. The halfword must not overlap the byte.
                let Some(k) = small(w) else { break };
                let rd = w >> 25 & 31;
                if k & 1 != 0 || k == byte & !1 || matches!(rd, 0 | 3) {
                    break;
                }
                value = Some((rd, k));
                path.clocks += 2;
            } else if w & 0xc1ff_e000 == 0x8010_2000 && w >> 25 & 31 == reg {
                // MOV imm, counter register. It cannot change a subsequent test.
                if value.is_some_and(|(rd, _)| rd == reg) {
                    value = None;
                }
                path.clocks += 1;
            } else {
                break;
            }
            path.steps += 1;
            i += 1;
        }
        let Some((rd, offset)) = value else { continue };
        let Some(&[cmp, branch, slot]) = code.get(i..i + 3) else {
            continue;
        };
        // ANDcc rd, mask, %g0 followed by BE,a or BNE,a. An annulled
        // slot costs one clock but does not count as an executed instruction.
        if cmp & !8191 != 0x8088_2000 | rd << 14 || !matches!(branch >> 22, 0x8a | 0xca) {
            continue;
        }
        let Some(mask) = small(cmp) else { continue };
        let zero = branch >> 22 == 0x8a;
        // Back to the load, or forward to another test.
        let next = |&target: &usize| target == 0 || target > i + 2 && target < code.len();
        let taken = target(i + 1, branch).filter(next);
        path.clocks += 3;
        path.steps += 2;
        if slot == 0x01000000
            && let Some(target) = taken
        {
            let mut tests = path.tests.clone();
            tests.push(Check { offset, mask, zero });
            let taken = Path {
                tests,
                clocks: path.clocks,
                steps: path.steps + 1,
            };
            if target == 0 {
                paths.push(taken);
            } else {
                pending.push((target, value, taken));
            }
        }
        path.tests.push(Check {
            offset,
            mask,
            zero: !zero,
        });
        pending.push((i + 3, value, path));
    }
    (!paths.is_empty()).then_some((byte, paths))
}

/// Where a branch at instruction `at` goes, in the code that is looked at.
fn target(at: usize, branch: u32) -> Option<usize> {
    let words = branch_distance(branch).cast_signed() / 4;
    at.checked_add_signed(words.try_into().ok()?)
}

impl Builder {
    pub(super) fn counter(&mut self, code: &[u32]) {
        let Some((byte, paths)) = paths(code) else {
            return;
        };
        self.guard(Test::Ne, GLOBAL, ZERO);
        for path in paths {
            self.li(T, path.clocks * 2);
            let short = self.code.hole();
            let mut misses = Vec::new();
            for test in path.tests {
                self.lhu(X, GLOBAL, test.offset ^ 2);
                self.andi(X, X, test.mask);
                misses.push((self.code.hole(), Test::Ne.when(test.zero)));
            }
            self.li(T, path.clocks);
            self.divu(X, LEFT, T);
            self.addi(X, X, -1);
            self.mul(Y, X, T);
            self.sub(LEFT, LEFT, Y);
            #[cfg(feature = "sparc-jit-check")]
            {
                self.li(T, path.steps);
                self.mul(Y, X, T);
                self.add(COUNT, COUNT, Y);
            }
            self.lbu(Y, GLOBAL, byte ^ 3);
            self.add(Y, Y, X);
            self.sb(Y, GLOBAL, byte ^ 3);
            for (miss, test) in misses {
                self.code.branch_here(miss, test, X, ZERO);
            }
            self.code.branch_here(short, Test::Lt, LEFT, T);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_disjoint_stable_poll_can_skip_the_increment() {
        let mut words = [
            0xd408e241, 0x9402a001, 0xd428e241, 0xd010e232, 0x808a2200, 0x22bffffb, 0x01000000,
        ];
        let (byte, found) = paths(&words).unwrap();
        assert_eq!((byte, found[0].clocks, found[0].steps), (0x241, 11, 7));
        words[3] = 0xd010e240;
        assert!(paths(&words).is_none());
        words[3] = 0xd010e232;
        words[6] = 0xd428e241;
        assert!(paths(&words).is_none());
    }
}
