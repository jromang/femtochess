//! The ARM without its translator: the interpreter runs everything.

use std::marker::PhantomData;

#[derive(Clone)]
pub(super) struct Cache<P>(PhantomData<P>);

impl<P> Default for Cache<P> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<P> Cache<P> {
    pub(super) fn storing(&mut self, _ram: &[u8], _address: u32) {}
    pub(super) fn stored(&mut self, _address: u32) {}
    pub(super) fn park(&mut self) {}
    pub(super) fn resume(&mut self) {}
}
