//! The USB host and the e-board's link, through `components/femtochess_usb/shim.c`: it checks that
//! it was started and that a link's number is the open one's, under its own locks.

use std::ffi::c_int;

use esp_idf_svc::sys::{ESP_OK, EspError, esp_err_t};

/// A device attached (`fc_usb_device_t`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
#[expect(clippy::struct_field_names, reason = "the descriptor's names")]
pub(crate) struct Device {
    pub address: u8,
    pub speed: u8,
    pub vid: u16,
    pub pid: u16,
    pub bcd_device: u16,
    pub device_class: u8,
    pub device_subclass: u8,
    pub device_protocol: u8,
    pub interfaces: u8,
    pub max_power_ma: u16,
    pub self_powered: u8,
    pub configuration: u8,
    pub manufacturer: [u8; 32],
    pub product: [u8; 32],
    pub serial: [u8; 24],
}

/// A serial line (`fc_usb_line_t`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Line {
    pub baud: u32,
    pub data_bits: u8,
    pub parity: u8,
    pub stop_bits: u8,
    pub dtr: u8,
    pub rts: u8,
}

/// What opening a link did (`fc_usb_opened_t`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Opened {
    pub line_coding: esp_err_t,
    pub control_lines: esp_err_t,
    pub line_coding_read: esp_err_t,
    pub line_read: Line,
    pub interface: u8,
    pub hid_subclass: u8,
    pub hid_protocol: u8,
    pub usage_page: u16,
    pub report_descriptor: u16,
}

/// The serial drivers, as the shim numbers them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub(crate) enum Driver {
    CdcAcm = 0,
    Cp210x = 1,
    Ch34x = 2,
    Ftdi = 3,
}

unsafe extern "C" {
    fn fc_usb_start(step: *mut c_int, hid: *mut esp_err_t) -> esp_err_t;
    fn fc_usb_phy_sel() -> c_int;
    fn fc_usb_devices(out: *mut Device, max: usize) -> usize;
    fn fc_usb_open_serial(
        transport: c_int,
        vid: u16,
        pid: u16,
        timeout_ms: u32,
        line: *const Line,
        opened: *mut Opened,
        link: *mut u32,
    ) -> esp_err_t;
    fn fc_usb_open_hid(
        vid: u16,
        pid: u16,
        usage_page: u16,
        opened: *mut Opened,
        link: *mut u32,
        descriptor: *mut u8,
        capacity: usize,
    ) -> esp_err_t;
    fn fc_usb_ftdi_serial(link: u32, baud: u32, dtr: bool) -> esp_err_t;
    fn fc_usb_write(link: u32, data: *const u8, len: usize, timeout_ms: u32) -> esp_err_t;
    fn fc_usb_read(
        link: u32,
        buf: *mut u8,
        len: usize,
        timeout_ms: u32,
        read: *mut usize,
    ) -> esp_err_t;
    fn fc_usb_close(link: u32);
    fn fc_usb_counters(failure: *mut c_int, dropped: *mut u32);
}

/// The start that failed, and at which of the shim's steps.
#[derive(Clone, Copy, Debug)]
pub(crate) struct StartError {
    pub step: c_int,
    pub error: EspError,
}

/// Starts the host and its drivers, once: whether the HID driver started too.
pub(crate) fn start() -> Result<Result<(), EspError>, StartError> {
    let (mut step, mut hid) = (0, ESP_OK);
    // SAFETY: the shim writes both values, and refuses a second call.
    let code = unsafe { fc_usb_start(&raw mut step, &raw mut hid) };
    EspError::convert(code)
        .map(|()| EspError::convert(hid))
        .map_err(|error| StartError { step, error })
}

/// The eFuse `USB_PHY_SEL`: which pins USB-Serial-JTAG has.
pub(crate) fn phy_sel() -> i32 {
    // SAFETY: a read of an eFuse, which nothing writes.
    unsafe { fc_usb_phy_sel() }
}

/// The devices attached now.
pub(crate) fn devices() -> Vec<Device> {
    let mut out = [Device::default(); 8];
    // SAFETY: the shim writes at most `out.len()` devices into `out`.
    let n = unsafe { fc_usb_devices(out.as_mut_ptr(), out.len()) };
    out[..n.min(out.len())].to_vec()
}

/// A link opened: its number, never 0, and what its opening did.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Open {
    pub link: u32,
    pub opened: Opened,
}

/// Opens the serial device `vid`:`pid` through `driver`, waiting for it at most `timeout_ms`, its
/// line set to `line`.
pub(crate) fn open_serial(
    driver: Driver,
    vid: u16,
    pid: u16,
    timeout_ms: u32,
    line: &Line,
) -> Result<Open, EspError> {
    let (mut link, mut opened) = (0, Opened::default());
    // SAFETY: `line` is read and `opened` and `link` written by the shim, all valid for the call.
    let code = unsafe {
        fc_usb_open_serial(
            driver as c_int,
            vid,
            pid,
            timeout_ms,
            line,
            &raw mut opened,
            &raw mut link,
        )
    };
    EspError::convert(code).map(|()| Open { link, opened })
}

/// Opens the first HID interface of `vid`:`pid` whose usage page is `usage_page` (any: 0), its
/// report descriptor copied into `descriptor` if it fits.
pub(crate) fn open_hid(
    vid: u16,
    pid: u16,
    usage_page: u16,
    descriptor: &mut [u8],
) -> Result<Open, EspError> {
    let (mut link, mut opened) = (0, Opened::default());
    // SAFETY: the shim writes `opened`, `link` and at most `descriptor.len()` bytes into the
    // buffer, all valid for the call.
    let code = unsafe {
        fc_usb_open_hid(
            vid,
            pid,
            usage_page,
            &raw mut opened,
            &raw mut link,
            descriptor.as_mut_ptr(),
            descriptor.len(),
        )
    };
    EspError::convert(code).map(|()| Open { link, opened })
}

/// Sets the rate and DTR of an FTDI `link`.
pub(crate) fn set_ftdi_serial(link: u32, baud: u32, dtr: bool) -> Result<(), EspError> {
    // SAFETY: the shim checks the link number and transport under its lock.
    EspError::convert(unsafe { fc_usb_ftdi_serial(link, baud, dtr) })
}

/// Writes `data`, or one HID output report, on `link`.
pub(crate) fn write(link: u32, data: &[u8], timeout_ms: u32) -> Result<(), EspError> {
    // SAFETY: the shim reads `data`, valid for the call.
    EspError::convert(unsafe { fc_usb_write(link, data.as_ptr(), data.len(), timeout_ms) })
}

/// Reads one chunk of what `link` received into `buf`, waiting at most `timeout_ms`: its length, 0
/// when nothing came.
pub(crate) fn read(link: u32, buf: &mut [u8], timeout_ms: u32) -> Result<usize, EspError> {
    let mut n = 0;
    // SAFETY: the shim writes at most `buf.len()` bytes into `buf`, and `n`.
    let code = unsafe { fc_usb_read(link, buf.as_mut_ptr(), buf.len(), timeout_ms, &raw mut n) };
    EspError::convert(code).map(|()| n.min(buf.len()))
}

/// Closes `link`; a number no longer open is ignored.
pub(crate) fn close(link: u32) {
    // SAFETY: closes the shim's link, under its lock.
    unsafe { fc_usb_close(link) };
}

/// The last transfer error, and the bytes received so far that found no room.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Counters {
    pub failure: c_int,
    pub dropped: u32,
}

pub(crate) fn counters() -> Counters {
    let (mut failure, mut dropped) = (0, 0);
    // SAFETY: the shim writes both values.
    unsafe { fc_usb_counters(&raw mut failure, &raw mut dropped) };
    Counters { failure, dropped }
}
