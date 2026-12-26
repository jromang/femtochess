//! Linux RV32 diagnostic counters shared by all images of the same
//! translation, including its optimized mapping and any takebacks.
use super::Bounds;
use std::sync::Mutex;

#[derive(Debug)]
pub(super) struct Profile {
    cpu: &'static str,
    calls: u64,
    instructions: u64,
    deadlines: u64,
    empty: u64,
    outside: u64,
    redirected: u64,
    exits: Vec<u32>,
}

impl Profile {
    pub(super) fn new(bounds: Bounds) -> Option<Mutex<Self>> {
        std::env::var_os("JIT_EXITS")?;
        Some(Mutex::new(Self {
            cpu: bounds.cpu,
            calls: 0,
            instructions: 0,
            deadlines: 0,
            empty: 0,
            outside: 0,
            redirected: 0,
            exits: vec![0; bounds.text as usize / 2],
        }))
    }

    pub(super) fn record(&mut self, budget: u32, frame: &[u32; 23]) {
        self.calls += 1;
        self.instructions += u64::from(frame[18]);
        if frame[17] as i32 <= 0 {
            self.deadlines += 1;
            return;
        }
        self.empty += u64::from(frame[17] == budget);
        let offset = if self.cpu == "ARM26" {
            frame[16] & !0x0200_0000
        } else {
            frame[16]
        };
        if let Some(slot) = self.exits.get_mut(offset as usize / 2) {
            *slot += 1;
        } else {
            self.outside += 1;
        }
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        if self.calls == 0 {
            return;
        }
        eprintln!(
            "JIT_EXITS {} {} calls {} instructions {} deadline {} early {} empty {} outside {} step {}",
            self.cpu,
            self.exits.len() * 2,
            self.calls,
            self.instructions,
            self.deadlines,
            self.calls - self.deadlines,
            self.empty,
            self.outside,
            self.calls - self.deadlines - self.redirected
        );
        let mut pcs: Vec<_> = self
            .exits
            .iter()
            .copied()
            .enumerate()
            .filter(|&(_, n)| n != 0)
            .collect();
        pcs.sort_unstable_by_key(|&(pc, n)| (std::cmp::Reverse(n), pc));
        for (slot, n) in pcs.into_iter().take(16) {
            eprintln!("JIT_EXIT +{:04x} {n}", slot * 2);
        }
    }
}

// Most CPU adapters immediately interpret one instruction on an early
// return. Later 68k models may instead hand off to another fast path.
#[cfg(feature = "m68k-jit")]
impl super::Linked {
    pub(crate) fn redirected(&self) {
        if let Some(profile) = &self.profile
            && super::tier::searching()
        {
            profile
                .lock()
                .expect("no thread should have panicked with the counters")
                .redirected += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deadlines_and_early_returns_partition_calls() {
        let mut profile = Profile {
            cpu: "test",
            calls: 0,
            instructions: 0,
            deadlines: 0,
            empty: 0,
            outside: 0,
            redirected: 0,
            exits: vec![0; 4],
        };
        let mut frame = [0; 23];
        for (pc, left, steps) in [(0, 0, 4), (2, u32::MAX, 5), (6, 1, 3), (8, 4, 0)] {
            frame[16..19].copy_from_slice(&[pc, left, steps]);
            profile.record(4, &frame);
        }
        assert_eq!((profile.calls, profile.instructions), (4, 12));
        assert_eq!(
            (profile.deadlines, profile.empty, profile.outside),
            (2, 1, 1)
        );
        assert_eq!(profile.exits, [0, 0, 0, 1]);
    }
}
