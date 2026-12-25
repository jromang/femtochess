//! What the code may touch: slices, each at an address of its own.

use std::fmt;
use std::sync::atomic::{AtomicU32, Ordering};

/// The memory behind a [`Segment`].
#[derive(Debug)]
pub enum Backing<'a> {
    Writable(&'a mut [u8]),
    ReadOnly(&'a [u8]),
    /// A word that another thread may use at the same time. Only whole words are accessed.
    Shared(&'a AtomicU32),
}

/// A memory as the code sees it.
#[derive(Debug)]
pub struct Segment<'a> {
    pub name: &'static str,
    pub base: u32,
    pub backing: Backing<'a>,
}

impl Segment<'_> {
    fn len(&self) -> usize {
        match &self.backing {
            Backing::Writable(bytes) => bytes.len(),
            Backing::ReadOnly(bytes) => bytes.len(),
            Backing::Shared(_) => 4,
        }
    }

    /// How far outside the segment an access is.
    fn distance(&self, address: u32) -> u32 {
        let below = self.base.wrapping_sub(address);
        let above = address
            .wrapping_sub(self.base)
            .wrapping_sub(self.len() as u32);
        below.min(above)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Load,
    Store,
}

impl fmt::Display for Access {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Load => "load",
            Self::Store => "store",
        })
    }
}

/// Why an access was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error("it is not aligned")]
    Misaligned,
    #[error("`{0}` is read-only")]
    ReadOnly(&'static str),
    #[error("`{0}` is a word shared between threads")]
    PartOfShared(&'static str),
    /// Outside every segment. The nearest one tells which bound was missed.
    #[error("no memory is there; the nearest is `{name}`, {length:#x} bytes at {base:#010x}")]
    Outside {
        name: &'static str,
        base: u32,
        length: usize,
    },
    #[error("the code was given no memory")]
    Empty,
}

/// An access that the code had no right to make.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{access} of {bytes} bytes at {address:#010x}: {refusal}")]
pub struct Fault {
    pub access: Access,
    pub address: u32,
    pub bytes: usize,
    pub refusal: Refusal,
}

/// All that a call may touch.
#[derive(Debug, Default)]
pub struct Memory<'a> {
    segments: Vec<Segment<'a>>,
    /// Loads of shared words so far: a wait for another thread, not work of the code.
    pub(crate) polls: u64,
}

impl<'a> Memory<'a> {
    pub fn new(segments: Vec<Segment<'a>>) -> Self {
        Self { segments, polls: 0 }
    }

    pub(crate) fn push(&mut self, segment: Segment<'a>) {
        self.segments.push(segment);
    }

    /// The `N` bytes at `address`.
    #[inline]
    pub(crate) fn load<const N: usize>(&mut self, address: u32) -> Result<[u8; N], Fault> {
        let fault = |refusal| Fault {
            access: Access::Load,
            address,
            bytes: N,
            refusal,
        };
        if !(address as usize).is_multiple_of(N) {
            return Err(fault(Refusal::Misaligned));
        }
        for segment in &self.segments {
            let at = address.wrapping_sub(segment.base) as usize;
            let bytes = match &segment.backing {
                Backing::Writable(bytes) => &**bytes,
                Backing::ReadOnly(bytes) => bytes,
                Backing::Shared(_) if at >= 4 => continue,
                Backing::Shared(word) => {
                    self.polls += 1;
                    if self.polls.is_multiple_of(64) {
                        // The other thread may need this processor.
                        std::thread::yield_now();
                    }
                    let value = word.load(Ordering::Relaxed).to_le_bytes();
                    return value
                        .as_slice()
                        .try_into()
                        .map_err(|_| fault(Refusal::PartOfShared(segment.name)));
                }
            };
            if let Some(value) = bytes.get(at..).and_then(<[u8]>::first_chunk) {
                return Ok(*value);
            }
        }
        Err(fault(self.nearest(address)))
    }

    #[inline]
    pub(crate) fn store<const N: usize>(
        &mut self,
        address: u32,
        value: [u8; N],
    ) -> Result<(), Fault> {
        let fault = |refusal| Fault {
            access: Access::Store,
            address,
            bytes: N,
            refusal,
        };
        if !(address as usize).is_multiple_of(N) {
            return Err(fault(Refusal::Misaligned));
        }
        for segment in &mut self.segments {
            let at = address.wrapping_sub(segment.base) as usize;
            match &mut segment.backing {
                Backing::Writable(bytes) => {
                    if let Some(slot) = bytes.get_mut(at..).and_then(<[u8]>::first_chunk_mut) {
                        *slot = value;
                        return Ok(());
                    }
                }
                Backing::ReadOnly(bytes) if at < bytes.len() => {
                    return Err(fault(Refusal::ReadOnly(segment.name)));
                }
                Backing::Shared(word) if at < 4 => {
                    let Ok(value) = value.as_slice().try_into() else {
                        return Err(fault(Refusal::PartOfShared(segment.name)));
                    };
                    word.store(u32::from_le_bytes(value), Ordering::Relaxed);
                    return Ok(());
                }
                Backing::ReadOnly(_) | Backing::Shared(_) => {}
            }
        }
        Err(fault(self.nearest(address)))
    }

    #[cold]
    fn nearest(&self, address: u32) -> Refusal {
        self.segments
            .iter()
            .min_by_key(|segment| segment.distance(address))
            .map_or(Refusal::Empty, |segment| Refusal::Outside {
                name: segment.name,
                base: segment.base,
                length: segment.len(),
            })
    }
}
