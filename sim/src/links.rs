//! Links to a chessboard on the PC: a real one on a serial port, or the emulated one.

use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use femtochess_eboard_proto::BoardEmulator;
use femtochess_platform::{BoardLink, LinkError};

/// Locks the emulator; a panic in another holder leaves the board usable.
pub fn lock(board: &Mutex<BoardEmulator>) -> MutexGuard<'_, BoardEmulator> {
    board
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The emulated board, shared with its window.
#[derive(Debug)]
pub struct EmulatedLink {
    board: Arc<Mutex<BoardEmulator>>,
    pending: Vec<u8>,
}

impl EmulatedLink {
    pub fn new(board: Arc<Mutex<BoardEmulator>>) -> EmulatedLink {
        EmulatedLink {
            board,
            pending: Vec::new(),
        }
    }

    /// The link to the emulated board, if its cable is plugged in.
    pub fn open(board: Arc<Mutex<BoardEmulator>>) -> Result<Box<dyn BoardLink>, LinkError> {
        if !lock(&board).plugged() {
            return Err(LinkError::Disconnected);
        }
        Ok(Box::new(EmulatedLink::new(board)))
    }
}

impl BoardLink for EmulatedLink {
    /// Fails once the board's cable is pulled out.
    fn write(&mut self, bytes: &[u8]) -> Result<(), LinkError> {
        let mut board = lock(&self.board);
        if !board.plugged() {
            return Err(LinkError::Disconnected);
        }
        board.receive(bytes);
        Ok(())
    }

    /// Fails once the board's cable is pulled out.
    fn read(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, LinkError> {
        let deadline = Instant::now() + timeout;
        loop {
            if !lock(&self.board).plugged() {
                return Err(LinkError::Disconnected);
            }
            if self.pending.is_empty() {
                self.pending = lock(&self.board).take_output();
            }
            if !self.pending.is_empty() {
                let n = buf.len().min(self.pending.len());
                buf[..n].copy_from_slice(&self.pending[..n]);
                self.pending.drain(..n);
                return Ok(n);
            }
            if Instant::now() >= deadline {
                return Ok(0);
            }
            thread::sleep(Duration::from_millis(5));
        }
    }
}

/// A real e-board on a USB serial port (9600 baud, 8N1).
pub struct SerialLink {
    port: Box<dyn serialport::SerialPort>,
}

impl std::fmt::Debug for SerialLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SerialLink")
            .field("port", &self.port.name())
            .finish()
    }
}

impl SerialLink {
    pub fn open(path: &str) -> Result<SerialLink, serialport::Error> {
        let port = serialport::new(path, 9600)
            .data_bits(serialport::DataBits::Eight)
            .parity(serialport::Parity::None)
            .stop_bits(serialport::StopBits::One)
            .flow_control(serialport::FlowControl::None)
            .timeout(Duration::from_millis(20))
            .open()?;
        Ok(SerialLink { port })
    }
}

impl BoardLink for SerialLink {
    fn write(&mut self, bytes: &[u8]) -> Result<(), LinkError> {
        self.port.write_all(bytes)?;
        Ok(())
    }

    fn read(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, LinkError> {
        self.port
            .set_timeout(timeout)
            .map_err(|e| LinkError::Io(e.into()))?;
        match self.port.read(buf) {
            Ok(n) => Ok(n),
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => Ok(0),
            Err(e) => Err(e.into()),
        }
    }
}
