//! The machines' own programs, run through the translators. What each translator does with an
//! instruction is tested beside it, in `femtochess-retro-cpu`, which lends its tests' platform.

#[cfg(feature = "jit-check")]
mod games;
#[cfg(feature = "jit-words")]
mod words;
