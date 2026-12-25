# 4. Local merges, a CI that reports

25 December 2026.

**Context.** One owner works with several coding agents at once. Until now no push was checked.

**Decision.** Branches are merged locally and `main` is pushed. CI runs on every push to `main` and on
pull requests, and reports. It does not block.

**Cost.** `main` can be red for a while. The checks are therefore one local command (`cargo xtask
ci`), run before a merge, and a red `main` is repaired before anything else is merged.
