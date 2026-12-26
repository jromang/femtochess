//! The machines' own programs, run through the translators. What each translator does with an
//! instruction is tested beside it, in `femtochess-retro-cpu`, which lends its tests' platform.

#[cfg(feature = "jit-check")]
mod games;
#[cfg(all(
    feature = "m68k-jit",
    feature = "h8-jit",
    feature = "avr-jit",
    feature = "sparc-jit",
    feature = "arm-jit"
))]
mod words;
