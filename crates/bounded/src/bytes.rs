use crate::Error;

/// Bytes in memory, read from the front.
#[derive(Clone, Copy, Debug)]
pub struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    pub fn new(bytes: &'a [u8]) -> Bytes<'a> {
        Bytes(bytes)
    }

    /// The bytes from `at` on: an offset found in the data itself.
    pub fn at(bytes: &'a [u8], at: u64) -> Result<Bytes<'a>, Error> {
        usize::try_from(at)
            .ok()
            .and_then(|at| bytes.get(at..))
            .map(Bytes)
            .ok_or(Error::CutShort)
    }

    /// What is left to read.
    pub fn rest(self) -> &'a [u8] {
        self.0
    }

    pub fn is_empty(self) -> bool {
        self.0.is_empty()
    }

    /// The next `count` bytes.
    pub fn take(&mut self, count: usize) -> Result<&'a [u8], Error> {
        let (taken, rest) = self.0.split_at_checked(count).ok_or(Error::CutShort)?;
        self.0 = rest;
        Ok(taken)
    }

    pub fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let (taken, rest) = self.0.split_first_chunk().ok_or(Error::CutShort)?;
        self.0 = rest;
        Ok(*taken)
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

    /// A number in seven bits a byte, the lowest first (LEB128).
    pub fn varint(&mut self) -> Result<u32, Error> {
        let mut value = 0u32;
        for shift in [0, 7, 14, 21, 28] {
            let byte = self.u8()?;
            value |= u32::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(Error::Number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_in_turn_then_nothing_more() {
        let mut bytes = Bytes::new(&[1, 2, 0, 3, 0, 0, 0, 0xac, 0x02, 9]);
        assert_eq!(bytes.u8().expect("u8"), 1);
        assert_eq!(bytes.u16().expect("u16"), 2);
        assert_eq!(bytes.u32().expect("u32"), 3);
        assert_eq!(bytes.varint().expect("varint"), 300);
        assert!(matches!(bytes.u16(), Err(Error::CutShort)));
        assert_eq!(bytes.rest(), [9], "what could not be read is still there");
        assert!(!bytes.is_empty());
        assert_eq!(bytes.take(1).expect("the last"), [9]);
        assert!(bytes.is_empty());
    }

    #[test]
    fn eight_bytes_the_lowest_first() {
        let mut bytes = Bytes::new(&[1, 2, 3, 4, 5, 6, 7, 8, 9]);
        assert_eq!(bytes.u64().expect("u64"), 0x0807_0605_0403_0201);
        assert!(matches!(bytes.u64(), Err(Error::CutShort)));
    }

    #[test]
    fn a_length_or_an_offset_beyond_the_end() {
        let data = [0; 4];
        assert!(matches!(
            Bytes::new(&data).take(usize::MAX),
            Err(Error::CutShort)
        ));
        assert!(Bytes::at(&data, 4).expect("the end").is_empty());
        for at in [5, u64::from(u32::MAX), u64::MAX] {
            assert!(matches!(Bytes::at(&data, at), Err(Error::CutShort)), "{at}");
        }
    }

    #[test]
    fn a_number_that_never_ends() {
        let endless = [0xff; 16];
        assert!(matches!(Bytes::new(&endless).varint(), Err(Error::Number)));
    }
}
