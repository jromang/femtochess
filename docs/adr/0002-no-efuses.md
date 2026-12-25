# 2. No eFuses

15 December 2026.

**Context.** Secure boot, flash encryption, encrypted NVS and hardware rollback protection all burn
eFuses, once and for ever. The CoreP4X is a general-purpose board that belongs to its owner.

**Decision.** The firmware never burns an eFuse; `boards/corep4x/build.rs` refuses the options that
would.

**Cost.** Secrets in flash are in plain text, the firmware is not verified at start, and an older
signed firmware can be flashed over USB.
