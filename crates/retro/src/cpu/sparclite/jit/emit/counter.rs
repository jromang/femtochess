//! Fold polling loops that also maintain a byte counter in ordinary RAM.
//! Each path must overwrite every register it uses, read invariant halfwords
//! and return to the increment. Keep a complete iteration for the actual
//! loads, flags, delay slots and the full-width result of the last ADD.
use super::*;

#[derive(Clone, Copy)]
struct Test {
    offset: u32,
    mask: u32,
    zero: bool,
}

struct Path {
    tests: Vec<Test>,
    clocks: u32,
    steps: u32,
}

fn paths(code: &[u32]) -> Option<(u32, Vec<Path>)> {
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
                    value = None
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
        let target = (i + 1).wrapping_add_signed(((branch as i32) << 10 >> 10) as isize);
        path.clocks += 3;
        path.steps += 2;
        if slot == 0x01000000 && (target == 0 || target > i + 2 && target < code.len()) {
            let mut tests = path.tests.clone();
            tests.push(Test { offset, mask, zero });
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
        path.tests.push(Test {
            offset,
            mask,
            zero: !zero,
        });
        pending.push((i + 3, value, path));
    }
    (!paths.is_empty()).then_some((byte, paths))
}

impl Builder {
    pub(super) fn counter(&mut self, code: &[u32]) {
        let Some((byte, paths)) = paths(code) else {
            return;
        };
        self.guard(1, GLOBAL, 0);
        for path in paths {
            self.li(T, path.clocks * 2);
            let short = self.code.len();
            self.emit(0);
            let mut misses = Vec::new();
            for test in path.tests {
                self.i(0x5003, X, GLOBAL, test.offset ^ 2);
                self.i(0x7013, X, X, test.mask);
                misses.push((self.code.len(), u32::from(test.zero)));
                self.emit(0);
            }
            self.li(T, path.clocks);
            self.i(0x02005033, X, LEFT, T); // DIVU
            self.imm(X, X, u32::MAX);
            self.i(0x02000033, Y, X, T);
            self.sub(LEFT, LEFT, Y);
            #[cfg(feature = "sparc-jit-check")]
            {
                self.li(T, path.steps);
                self.i(0x02000033, Y, X, T);
                self.add(COUNT, COUNT, Y);
            }
            self.i(0x4003, Y, GLOBAL, byte ^ 3);
            self.add(Y, Y, X);
            self.store(Y, GLOBAL, byte ^ 3, 0);
            for (at, cc) in misses {
                self.patch(at, cc, X, 0)
            }
            self.patch(short, 4, LEFT, T);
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
