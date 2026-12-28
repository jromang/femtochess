//! A ChessMachine with the monitor and application already transferred to RAM.

use super::{Board, Core, Port};
use crate::Halt;

const APPLICATION: usize = 0x1000;
const CLOCK: usize = 0xb94;
const COMMAND: usize = 0xb9c;
const MESSAGE: usize = 0xba0;
const INPUT: usize = 0xba4;
const OUTPUT: usize = 0xca4;

/// The host exchanges messages at the monitor's buffers, after serial
/// reception and before serial transmission. No pins need driving.
#[derive(Clone)]
struct Disconnected;

impl Port for Disconnected {
    fn read(&mut self, _: u32) -> u32 {
        0
    }
    fn write(&mut self, _: u32, _: u32, _: u32) {}
}

#[derive(Clone, Debug)]
pub struct LoadedModule {
    cpu: Core<Disconnected>,
}

impl LoadedModule {
    /// The monitor owns the vectors and supervisor calls. Its final branch
    /// enters the downloaded program in user mode with the RAM size in R0.
    pub fn new(monitor: &[u8], image: &[u8]) -> Result<Self, Halt> {
        let mut core = Core::new(Board::Module, [].into(), Disconnected);
        let (low, high) = core.ram.split_at_mut(APPLICATION);
        for (area, bytes) in [(&mut low[..CLOCK], monitor), (high, image)] {
            if bytes.is_empty() || !bytes.len().is_multiple_of(4) {
                return Err(Halt::Refused);
            }
            area.get_mut(..bytes.len())
                .ok_or(Halt::Refused)?
                .copy_from_slice(bytes);
        }
        core.overlay = false;
        core.regs.set_psr(0);
        core.regs.pc = APPLICATION as u32;
        core.regs.r[0] = core.ram.len() as u32;
        Ok(Self { cpu: core })
    }

    /// Page-aligned ranges of application code observed on this disk.
    #[cfg(feature = "arm-jit")]
    pub fn seed_code(&mut self, ranges: &[std::ops::Range<usize>]) {
        self.cpu.native.code.seed_ram(self.cpu.ram.len(), ranges);
    }

    pub fn compact(&mut self) {
        self.cpu.compact();
    }

    /// The supervisor publishes its message number before copying the
    /// payload. Only the return to user mode makes the whole frame visible.
    pub fn run(&mut self, clocks: u32) -> Result<u32, Halt> {
        if clocks > u32::MAX / 2 {
            return Err(Halt::Refused);
        }
        let mut used = self.cpu.run(clocks)?;
        for _ in 0..1024 {
            if self.cpu.regs.r[15] & 3 == 0 {
                return Ok(used);
            }
            used = used.checked_add(self.cpu.run(1)?).ok_or(Halt::Crashed)?;
        }
        Err(Halt::Crashed)
    }

    pub fn command(&mut self, kind: u8, data: &[u8]) -> Result<(), Halt> {
        self.cpu.restore();
        if kind == 0 || data.len() > OUTPUT - INPUT || self.cpu.ram[COMMAND] != 0 {
            return Err(Halt::Refused);
        }
        self.cpu.post(INPUT, data);
        self.cpu.post(COMMAND, &[kind]);
        Ok(())
    }

    /// The status and first move occupy the first three bytes. The rest
    /// of the principal variation is only for the PC's analysis window.
    pub fn receive(&mut self) -> Result<Option<Message>, Halt> {
        self.cpu.restore();
        let kind = self.cpu.ram[MESSAGE];
        if kind == 0 {
            return Ok(None);
        }
        let mut data = [0; 3];
        data.copy_from_slice(&self.cpu.ram[OUTPUT..OUTPUT + 3]);
        self.cpu.post(MESSAGE, &[0]);
        Ok(Some(Message { kind, data }))
    }

    pub fn tick(&mut self) {
        self.cpu.restore();
        let now = super::word(&self.cpu.ram, CLOCK as u32);
        self.cpu.post(CLOCK, &now.wrapping_add(1).to_le_bytes());
    }
}

#[derive(Debug)]
pub struct Message {
    pub kind: u8,
    pub data: [u8; 3],
}

impl Core<Disconnected> {
    fn post(&mut self, address: usize, bytes: &[u8]) {
        for (i, &byte) in bytes.iter().enumerate() {
            self.write((address + i) as u32, byte.into(), true);
        }
        #[cfg(feature = "arm-jit-check")]
        if let Some(reference) = &mut self.native.reference {
            reference.post(address, bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_and_application_exchange_a_frame_across_snapshots() -> Result<(), Halt> {
        // Echo the first word of the command buffer, then its message number.
        let image: Vec<_> = [
            0xe59f1010,
            0xe5912008,
            0xe5812108,
            0xe5912000,
            0xe5812004,
            0xeafffffe,
            COMMAND as u32,
        ]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
        let mut module = LoadedModule::new(&[0; 16], &image)?;
        module.compact();
        assert!(module.command(0, &[]).is_err());
        assert!(module.command(7, &[0; OUTPUT - INPUT + 1]).is_err());
        module.command(7, &[1, 2, 3])?;
        assert!(module.command(8, &[]).is_err());
        assert!(module.receive()?.is_none());
        module.compact();
        let mut resumed = module.clone();
        resumed.run(100)?;
        resumed.compact();
        let reply = resumed
            .receive()?
            .expect("the echo program has published its reply");
        assert_eq!((reply.kind, reply.data), (7, [1, 2, 3]));
        assert!(resumed.receive()?.is_none());
        assert!(module.receive()?.is_none());
        Ok(())
    }

    #[test]
    fn rejects_incomplete_images_and_a_monitor_overlapping_the_clock() {
        assert!(LoadedModule::new(&[], &[0; 4]).is_err());
        assert!(LoadedModule::new(&[0; 4], &[0; 3]).is_err());
        assert!(LoadedModule::new(&[0; CLOCK + 4], &[0; 4]).is_err());
    }
}
