# 5. ROM tests run locally

25 December 2026.

**Context.** Some 480 tests play the vintage machines from their ROMs, which may not be published.
They used to pass without checking anything when the ROMs were absent.

**Decision.** Such a test is ignored by default, and fails when it is asked for without its ROM. CI runs
the others. `cargo xtask test --full` runs them all on a machine that has the ROMs, before a change
to the emulators is merged.

**Cost.** CI alone does not vouch for the emulators.
