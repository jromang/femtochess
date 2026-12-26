//! The codec, its I2S and the microphones, through `components/femtochess_audio/shim.c`, which
//! refuses a call that comes before its set-up. The frames are two 32-bit samples each.

use std::ffi::{c_int, c_void};

use esp_idf_svc::sys::{EspError, esp_err_t, i2c_master_bus_handle_t};

use super::i2c::Bus;

/// The registers read back after the set-up (`FC_AUDIO_REGISTERS`).
const REGISTERS: usize = 9;

/// What the set-up did (`fc_audio_info_t`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Info {
    pub rate: u32,
    pub mclk_hz: u32,
    pub bclk_hz: u32,
    pub bits: u32,
    pub channels: u32,
    pub dma_buffers: u32,
    pub dma_frames: u32,
    pub volume: i32,
    pub mclk_pin: i32,
    pub bclk_pin: i32,
    pub ws_pin: i32,
    pub dout_pin: i32,
    pub address: u8,
    pub chip_id: [u8; 2],
    pub chip_version: u8,
    pub register_numbers: [u8; REGISTERS],
    pub registers: [u8; REGISTERS],
}

unsafe extern "C" {
    fn fc_audio_start(
        bus: i2c_master_bus_handle_t,
        rate: u32,
        volume: c_int,
        microphones: bool,
        step: *mut c_int,
        info: *mut Info,
    ) -> esp_err_t;
    fn fc_audio_write(frames: *mut c_void, bytes: usize) -> esp_err_t;
    fn fc_audio_microphones_start(bus: i2c_master_bus_handle_t, rate: u32, gain: f32) -> esp_err_t;
    fn fc_audio_microphones_stop();
    fn fc_audio_read(frames: *mut c_void, bytes: usize) -> esp_err_t;
}

/// The set-up that failed, and at which of the shim's steps.
#[derive(Clone, Copy, Debug)]
pub(crate) struct StartError {
    pub step: c_int,
    pub error: EspError,
}

/// Sets the codec on `bus` and its I2S up, once.
pub(crate) fn start(
    bus: &Bus,
    rate: u32,
    volume: c_int,
    microphones: bool,
) -> Result<Info, StartError> {
    let mut step: c_int = 0;
    let mut info = Info::default();
    let handle = bus.handle();
    // SAFETY: the bus's handle is valid for the program's life; the shim writes `step` and
    // `info`, and refuses a second call.
    let code = unsafe {
        fc_audio_start(
            handle,
            rate,
            volume,
            microphones,
            &raw mut step,
            &raw mut info,
        )
    };
    EspError::convert(code)
        .map(|()| info)
        .map_err(|error| StartError { step, error })
}

/// Queues frames for the DAC, waiting while the DMA's buffers are full (a second at most). The
/// driver may change them in place.
pub(crate) fn write(frames: &mut [[i32; 2]]) -> Result<(), EspError> {
    // SAFETY: `frames` is valid for its length in bytes for the call; the shim reads it (and
    // may change it in place), and the I2S driver copies it into its DMA buffers before the
    // call returns.
    let code = unsafe { fc_audio_write(frames.as_mut_ptr().cast(), std::mem::size_of_val(frames)) };
    EspError::convert(code)
}

/// The microphones, on until this is dropped.
#[derive(Debug)]
pub(crate) struct Microphones(());

impl Microphones {
    /// Switches them on, the codec started with them.
    pub(crate) fn start(bus: &Bus, rate: u32, gain: f32) -> Result<Microphones, EspError> {
        // SAFETY: the bus's handle is valid for the program's life; the shim checks its state, and
        // refuses to switch them on twice.
        let code = unsafe { fc_audio_microphones_start(bus.handle(), rate, gain) };
        EspError::convert(code).map(|()| Microphones(()))
    }

    /// Fills `frames`, MIC1 then MIC2, waiting for them.
    pub(crate) fn read(&self, frames: &mut [[i32; 2]]) -> Result<(), EspError> {
        // SAFETY: `frames` is valid for its length in bytes, which the shim fills; the microphones
        // stay on for the call (`&self`).
        let code =
            unsafe { fc_audio_read(frames.as_mut_ptr().cast(), std::mem::size_of_val(frames)) };
        EspError::convert(code)
    }
}

impl Drop for Microphones {
    fn drop(&mut self) {
        // SAFETY: nothing reads them any more.
        unsafe { fc_audio_microphones_stop() };
    }
}
