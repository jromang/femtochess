//! The two timers and their prescaler.

#[derive(Clone, Debug)]
pub(super) struct Timers {
    pub(super) phase: u16,
    pub(super) div: [u16; 2],
    pub(super) count: [u8; 2],
    pub(super) reload: bool,
    pub(super) load: u8,
    pub(super) low: u8,
}

impl Timers {
    pub(super) fn mode(&mut self, timer: usize, value: u8) {
        const DIV: [[u16; 8]; 2] = [
            [1024, 512, 256, 64, 16, 4, 2, 1],
            [1024, 256, 64, 16, 4, 2, 1, 0],
        ];
        self.div[timer] = DIV[timer][usize::from(value & 7)];
        if timer == 1 {
            self.reload = value & 8 != 0;
        }
    }

    #[inline]
    pub(super) fn tick(&mut self, flags: &mut u16) {
        let prev = self.phase;
        self.phase = (prev + 1) & 0x7ff;
        let rising = self.phase & !prev;
        if rising & (self.div[0] | self.div[1]) == 0 {
            return;
        }
        for i in 0..2 {
            if rising & self.div[i] != 0 {
                self.count[i] = self.count[i].wrapping_add(1);
                if self.count[i] == 0 {
                    *flags |= 1 << (6 + 2 * i);
                    if i == 1 && self.reload {
                        self.count[1] = self.load;
                    }
                }
            }
        }
    }
}
