use std::io::{Read, Seek, SeekFrom};

use crate::{Error, within};

/// A file read from its start, whose length is known: no read goes past its end, and no memory is
/// asked for what it does not hold.
#[derive(Debug)]
pub struct Source<R> {
    inner: R,
    len: u64,
    at: u64,
}

impl<R: Read + Seek> Source<R> {
    /// The whole of `inner`, wherever it stands.
    pub fn new(mut inner: R) -> Result<Source<R>, Error> {
        let len = inner.seek(SeekFrom::End(0))?;
        inner.seek(SeekFrom::Start(0))?;
        Ok(Source { inner, len, at: 0 })
    }

    /// The file's length.
    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Where the next read starts.
    pub fn at(&self) -> u64 {
        self.at
    }

    /// The bytes from here to the end.
    pub fn left(&self) -> u64 {
        self.len.saturating_sub(self.at)
    }

    /// The bytes that `count` things of `each` bytes take, when there are as many from here.
    pub fn section(&self, count: u64, each: u64) -> Result<u64, Error> {
        count
            .checked_mul(each)
            .filter(|&size| size <= self.left())
            .ok_or(Error::CutShort)
    }

    /// Goes to `at`, an offset from the start.
    pub fn seek(&mut self, at: u64) -> Result<(), Error> {
        if at > self.len {
            return Err(Error::CutShort);
        }
        self.at = self.inner.seek(SeekFrom::Start(at))?;
        Ok(())
    }

    /// Passes over `count` bytes.
    pub fn skip(&mut self, count: u64) -> Result<(), Error> {
        self.seek(self.at.checked_add(count).ok_or(Error::CutShort)?)
    }

    /// Fills `into`.
    pub fn read(&mut self, into: &mut [u8]) -> Result<(), Error> {
        let size = into.len() as u64;
        if size > self.left() {
            return Err(Error::CutShort);
        }
        self.inner.read_exact(into)?;
        self.at += size;
        Ok(())
    }

    /// Reads the next `size` bytes, `what` they are, into `into`, whose memory is used again.
    /// `most`: the longest its reader takes.
    pub fn read_into(
        &mut self,
        into: &mut Vec<u8>,
        what: &'static str,
        size: u64,
        most: usize,
    ) -> Result<(), Error> {
        into.clear();
        let length = within(what, size, most)?;
        if size > self.left() {
            return Err(Error::CutShort);
        }
        into.resize(length, 0);
        self.read(into)
    }

    /// The next `size` bytes, as [`Source::read_into`].
    pub fn bytes(&mut self, what: &'static str, size: u64, most: usize) -> Result<Vec<u8>, Error> {
        let mut bytes = Vec::new();
        self.read_into(&mut bytes, what, size, most)?;
        Ok(bytes)
    }

    pub fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let mut bytes = [0; N];
        self.read(&mut bytes)?;
        Ok(bytes)
    }

    pub fn u8(&mut self) -> Result<u8, Error> {
        self.array().map(u8::from_le_bytes)
    }

    pub fn u16(&mut self) -> Result<u16, Error> {
        self.array().map(u16::from_le_bytes)
    }

    pub fn u32(&mut self) -> Result<u32, Error> {
        self.array().map(u32::from_le_bytes)
    }

    pub fn u64(&mut self) -> Result<u64, Error> {
        self.array().map(u64::from_le_bytes)
    }
}

/// All of `source`, `what` it is, when it is no longer than `most`.
pub fn read_whole(source: impl Read, what: &'static str, most: usize) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::new();
    let limit = (most as u64).saturating_add(1);
    let size = source.take(limit).read_to_end(&mut bytes)?;
    within(what, size as u64, most)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn source(len: usize) -> Source<Cursor<Vec<u8>>> {
        let bytes = (0..len).map(|n| n as u8).collect();
        Source::new(Cursor::new(bytes)).expect("a source")
    }

    #[test]
    fn fields_and_places() {
        let mut source = source(20);
        assert_eq!((source.len(), source.at(), source.left()), (20, 0, 20));
        assert_eq!(source.u16().expect("u16"), 0x0100);
        source.skip(2).expect("two bytes");
        assert_eq!(source.u32().expect("u32"), 0x0706_0504);
        assert_eq!(source.at(), 8);
        source.seek(18).expect("near the end");
        assert_eq!(source.array().expect("the last two"), [18, 19]);
        assert!(matches!(source.u8(), Err(Error::CutShort)));
        source.seek(20).expect("the end is a place");
        assert!(matches!(source.seek(21), Err(Error::CutShort)));
        assert!(matches!(source.skip(u64::MAX), Err(Error::CutShort)));
        source.seek(1).expect("near the start");
        assert_eq!(source.u64().expect("u64"), 0x0807_0605_0403_0201);
    }

    #[test]
    fn the_whole_of_a_file_and_an_empty_one() {
        let mut whole = source(16);
        assert!(!whole.is_empty());
        assert_eq!(whole.bytes("all of it", 16, 16).expect("all").len(), 16);
        assert_eq!(whole.left(), 0);
        let mut empty = source(0);
        assert!(empty.is_empty());
        assert!(matches!(empty.bytes("a byte", 1, 1), Err(Error::CutShort)));
    }

    #[test]
    fn a_length_is_compared_before_memory_is_asked_for() {
        let mut source = source(16);
        let huge = u64::from(u32::MAX);
        let mut into = Vec::new();
        let refused = source.read_into(&mut into, "a name", huge, 1000);
        assert!(matches!(
            refused,
            Err(Error::TooLong { what: "a name", size, most: 1000 }) if size == huge
        ));
        let refused = source.read_into(&mut into, "a name", huge, usize::MAX);
        assert!(matches!(refused, Err(Error::CutShort)));
        assert_eq!(into.capacity(), 0);
        assert_eq!(source.bytes("a name", 3, 3).expect("within"), [0, 1, 2]);
    }

    #[test]
    fn a_section_is_there_or_refused() {
        let source = source(24);
        assert_eq!(source.section(2, 12).expect("the whole"), 24);
        assert!(matches!(source.section(3, 12), Err(Error::CutShort)));
        assert!(matches!(source.section(u64::MAX, 12), Err(Error::CutShort)));
    }

    #[test]
    fn a_whole_file_up_to_its_most() {
        let read = |len: usize| read_whole(&vec![7; len][..], "a file", 10);
        assert_eq!(read(10).expect("the most").len(), 10);
        assert!(matches!(
            read(5000),
            Err(Error::TooLong {
                size: 11,
                most: 10,
                ..
            })
        ));
    }
}
