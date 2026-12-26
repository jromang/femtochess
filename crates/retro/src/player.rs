//! The player's hands and eyes, whatever the machine: how its keys are pressed, its pieces moved
//! and its own move read, by the kind of board it has.
//!
//! - [`keypad`]: no board that sees the pieces, the moves typed;
//! - [`pressure`]: a board of squares to press, the machine's move shown a square at a time;
//! - [`sensors`]: a board of magnets, the machine's move shown whole;
//! - [`sensory`]: squares to press or magnets, the machine's move shown a square at a time.
//!
//! What a machine shows is its move once it is [`steady`].

pub(crate) mod keypad;
pub(crate) mod pressure;
pub(crate) mod sensors;
pub(crate) mod sensory;
pub(crate) mod steady;
