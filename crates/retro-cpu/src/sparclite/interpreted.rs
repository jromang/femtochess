//! The SPARClite without its translator: the interpreter runs everything.

/// Nothing to keep between two runs.
#[derive(Clone, Debug, Default)]
pub(super) struct Cache(());

impl Cache {
    pub(super) fn stored(&mut self, _at: usize, _value: u32) {}
    pub(super) fn park(&mut self) {}
}
