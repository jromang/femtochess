//! NimBLE's host and the C6 module's controller, through `components/femtochess_ble/shim.c`.
//!
//! The controller and the host start once, in that order ([`start_controller`], [`Host::start`]):
//! what the shim does before its buffers are there is only behind a [`Host`].

use std::ffi::{CStr, c_char, c_int};
use std::time::Duration;

use esp_idf_svc::sys::{EspError, esp_err_t};

/// The controller (`fc_ble_info_t`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Info {
    pub address: [u8; 6],
    pub address_type: u8,
    pub hci_version: u8,
    pub hci_revision: u16,
    pub lmp_version: u8,
    pub manufacturer: u16,
    pub lmp_subversion: u16,
    pub preferred_mtu: u16,
}

unsafe extern "C" {
    fn fc_ble_controller_start(step: *mut c_int) -> esp_err_t;
    fn fc_ble_host_start(
        name: *const c_char,
        service: *const c_char,
        rx: *const c_char,
        tx: *const c_char,
        sync_ms: u32,
        step: *mut c_int,
        resets: *mut c_int,
        reason: *mut c_int,
    ) -> esp_err_t;
    fn fc_ble_info(info: *mut Info) -> esp_err_t;
    fn fc_ble_dropped() -> u32;
    fn fc_ble_uart_advertise(rc: *mut c_int) -> esp_err_t;
    fn fc_ble_uart_poll(buf: *mut u8, cap: usize) -> usize;
    fn fc_ble_uart_notify(data: *const u8, len: usize, mtu: *mut u16, rc: *mut c_int) -> esp_err_t;
    fn fc_ble_board_find(
        name_part: *const c_char,
        scan_ms: u32,
        name: *mut c_char,
        name_len: usize,
        address: *mut u8,
        rssi: *mut i8,
        rc: *mut c_int,
    ) -> esp_err_t;
    fn fc_ble_board_connect(
        data: *const c_char,
        write: *const c_char,
        replies: *const c_char,
        timeout_ms: u32,
        step: *mut c_int,
        status: *mut c_int,
        mtu: *mut u16,
    ) -> esp_err_t;
    fn fc_ble_board_write(
        data: *const u8,
        len: usize,
        timeout_ms: u32,
        status: *mut c_int,
    ) -> esp_err_t;
    fn fc_ble_board_read(
        buf: *mut u8,
        cap: usize,
        timeout_ms: u32,
        len: *mut usize,
        reason: *mut c_int,
    ) -> esp_err_t;
    fn fc_ble_board_close();
}

/// ESP-IDF's error, with NimBLE's or the link's own code beside it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Error {
    pub error: EspError,
    pub detail: c_int,
}

fn check(code: esp_err_t, detail: c_int) -> Result<(), Error> {
    EspError::convert(code).map_err(|error| Error { error, detail })
}

/// Has the module initialise and enable its controller: the step that failed, else.
pub(crate) fn start_controller() -> Result<(), Error> {
    let mut step = 0;
    // SAFETY: ESP-Hosted's requests to the module, which fail without its link; they block this
    // thread only (5 s at most each).
    let code = unsafe { fc_ble_controller_start(&raw mut step) };
    check(code, step)
}

/// NimBLE's host not started or not in sync: at which of the shim's steps, after how many resets,
/// the last for which reason.
#[derive(Clone, Copy, Debug)]
pub(crate) struct NotInSync {
    pub error: EspError,
    pub step: c_int,
    pub resets: c_int,
    pub reason: c_int,
}

/// The peripheral's name and the UUIDs of its service and its characteristics.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Service<'a> {
    pub name: &'a CStr,
    pub uuid: &'a CStr,
    pub rx: &'a CStr,
    pub tx: &'a CStr,
}

/// NimBLE's host, in sync with the controller.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Host(());

impl Host {
    /// Starts it, once, with `service`, and waits for its sync, `sync` at most.
    pub(crate) fn start(service: Service<'_>, sync: Duration) -> Result<Host, NotInSync> {
        let (mut step, mut resets, mut reason) = (0, 0, 0);
        // SAFETY: the strings are zero-ended and outlive the call (the shim copies the name and
        // parses the UUIDs); the shim writes the three numbers, and refuses a second call.
        let code = unsafe {
            fc_ble_host_start(
                service.name.as_ptr(),
                service.uuid.as_ptr(),
                service.rx.as_ptr(),
                service.tx.as_ptr(),
                sync.as_millis() as u32,
                &raw mut step,
                &raw mut resets,
                &raw mut reason,
            )
        };
        EspError::convert(code)
            .map(|()| Host(()))
            .map_err(|error| NotInSync {
                error,
                step,
                resets,
                reason,
            })
    }

    /// Our address and the controller's version.
    pub(crate) fn info(self) -> Result<Info, EspError> {
        let mut info = Info::default();
        // SAFETY: the shim writes `info`. It sends an HCI command and waits for its answer
        // (NimBLE's lock), from this thread.
        EspError::convert(unsafe { fc_ble_info(&raw mut info) }).map(|()| info)
    }

    /// The bytes received so far, from the phone or the board, that found no room.
    pub(crate) fn dropped(self) -> u32 {
        // SAFETY: a counter's read.
        unsafe { fc_ble_dropped() }
    }

    /// Advertises from now on, whenever no phone is connected. The error has NimBLE's.
    pub(crate) fn advertise(self) -> Result<(), Error> {
        let mut rc = 0;
        // SAFETY: NimBLE is up; the shim writes NimBLE's error.
        let code = unsafe { fc_ble_uart_advertise(&raw mut rc) };
        check(code, rc)
    }

    /// The phone's next event in `buf`, without waiting: its length, 0 without one.
    pub(crate) fn poll(self, buf: &mut [u8]) -> usize {
        // SAFETY: the shim writes at most `buf.len()` bytes into `buf`.
        let n = unsafe { fc_ble_uart_poll(buf.as_mut_ptr(), buf.len()) };
        n.min(buf.len())
    }

    /// Sends `data` to the phone. The error has NimBLE's, and the connection's MTU.
    pub(crate) fn notify(self, data: &[u8]) -> Result<(), (Error, u16)> {
        let (mut mtu, mut rc) = (0, 0);
        // SAFETY: the shim reads `data`, valid for the call, and writes the two numbers.
        let code =
            unsafe { fc_ble_uart_notify(data.as_ptr(), data.len(), &raw mut mtu, &raw mut rc) };
        check(code, rc).map_err(|e| (e, mtu))
    }

    /// Looks for a board whose advertised name holds `name_part`, for `scan` at most. It blocks
    /// this thread. The error has NimBLE's.
    pub(crate) fn find_board(self, name_part: &CStr, scan: Duration) -> Result<Found, Error> {
        let mut found = Found {
            name: [0; 32],
            address: [0; 6],
            rssi: 0,
        };
        let mut rc = 0;
        // SAFETY: the shim reads the zero-ended `name_part` and writes at most `name.len()` bytes
        // of the name (zero-ended), the 6 bytes of `address` and the two numbers.
        let code = unsafe {
            fc_ble_board_find(
                name_part.as_ptr(),
                scan.as_millis() as u32,
                found.name.as_mut_ptr().cast::<c_char>(),
                found.name.len(),
                found.address.as_mut_ptr(),
                &raw mut found.rssi,
                &raw mut rc,
            )
        };
        check(code, rc).map(|()| found)
    }

    /// Connects to the board last found, its notifications subscribed to, for `timeout` at most:
    /// the connection's MTU. It blocks this thread.
    pub(crate) fn connect_board(
        self,
        characteristics: Characteristics<'_>,
        timeout: Duration,
    ) -> Result<u16, NotConnected> {
        let (mut step, mut status, mut mtu) = (0, 0, 0u16);
        // SAFETY: the strings are zero-ended and outlive the call; the shim writes the three
        // numbers.
        let code = unsafe {
            fc_ble_board_connect(
                characteristics.data.as_ptr(),
                characteristics.write.as_ptr(),
                characteristics.replies.as_ptr(),
                timeout.as_millis() as u32,
                &raw mut step,
                &raw mut status,
                &raw mut mtu,
            )
        };
        EspError::convert(code)
            .map(|()| mtu)
            .map_err(|error| NotConnected {
                error,
                step,
                status,
            })
    }

    /// Writes `data` to the board, waiting for its response `timeout` at most. The error has the
    /// link's status.
    pub(crate) fn write_board(self, data: &[u8], timeout: Duration) -> Result<(), Error> {
        let mut status = 0;
        // SAFETY: the shim reads `data`, valid for the call, and writes `status`.
        let code = unsafe {
            fc_ble_board_write(
                data.as_ptr(),
                data.len(),
                timeout.as_millis() as u32,
                &raw mut status,
            )
        };
        check(code, status)
    }

    /// Reads one notification of the board's into `buf`, waiting at most `timeout_ms`: its length,
    /// 0 when nothing came. The error has the reason of the disconnection.
    pub(crate) fn read_board(self, buf: &mut [u8], timeout_ms: u32) -> Result<usize, Error> {
        let (mut n, mut reason) = (0, 0);
        // SAFETY: the shim writes at most `buf.len()` bytes into `buf`, and the two numbers.
        let code = unsafe {
            fc_ble_board_read(
                buf.as_mut_ptr(),
                buf.len(),
                timeout_ms,
                &raw mut n,
                &raw mut reason,
            )
        };
        check(code, reason).map(|()| n.min(buf.len()))
    }

    /// Disconnects from the board, if still connected.
    pub(crate) fn close_board(self) {
        // SAFETY: the shim's buffers are there (`self`); it checks that a board is connected.
        unsafe { fc_ble_board_close() };
    }
}

/// A board that a scan found.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Found {
    /// Zero-ended.
    pub name: [u8; 32],
    pub address: [u8; 6],
    pub rssi: i8,
}

/// The UUIDs of a board's characteristics.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Characteristics<'a> {
    pub data: &'a CStr,
    pub write: &'a CStr,
    pub replies: &'a CStr,
}

/// A connection that failed, at which of the shim's steps, with the link's status.
#[derive(Clone, Copy, Debug)]
pub(crate) struct NotConnected {
    pub error: EspError,
    pub step: c_int,
    pub status: c_int,
}
