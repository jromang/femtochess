//! Chessnut over the platform HID stack, using the same report IDs as Linux hidraw.

use super::{BoardKind, BoardLink, Duration, LinkError, Transport, usb};
use hidapi::{HidApi, HidDevice};
use std::io;

pub(super) fn hid_devices() -> Vec<(String, u16, u16)> {
    let Ok(api) = HidApi::new() else {
        return Vec::new();
    };
    api.device_list()
        .filter_map(|device| {
            let (vid, pid) = (device.vendor_id(), device.product_id());
            let Transport::Hid { usage_page } = usb::known(vid, pid)?.transport else {
                return None;
            };
            if usage_page.is_some_and(|page| page != device.usage_page()) {
                return None;
            }
            Some((format!("hid:{}", device.path().to_str().ok()?), vid, pid))
        })
        .collect()
}

pub(super) struct Link {
    device: HidDevice,
    outputs: Vec<u8>,
    kind: BoardKind,
}

impl Link {
    pub(super) fn open(path: &str, kind: BoardKind) -> Result<Self, LinkError> {
        let path = path.strip_prefix("hid:").ok_or(LinkError::Disconnected)?;
        let path = std::ffi::CString::new(path).map_err(io::Error::other)?;
        let device = HidApi::new()
            .and_then(|api| api.open_path(&path))
            .map_err(io::Error::other)?;
        let mut descriptor = [0; 4096];
        let outputs = match device.get_report_descriptor(&mut descriptor) {
            Ok(n) => usb::hid_output_reports(&descriptor[..n]),
            Err(e) => {
                super::diagnostics::event(format_args!("HID descriptor unavailable: {e}"));
                Vec::new()
            }
        };
        Ok(Self {
            device,
            kind,
            outputs,
        })
    }
}

impl BoardLink for Link {
    fn hid_output_reports(&self) -> Option<&[u8]> {
        Some(&self.outputs)
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), LinkError> {
        // Windows pads a short report to the device’s output report length.
        if self.device.write(bytes).map_err(io::Error::other)? < bytes.len() {
            return Err(io::Error::other("a report cut short").into());
        }
        Ok(())
    }

    fn read(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, LinkError> {
        let ms = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
        Ok(self
            .device
            .read_timeout(buf, ms)
            .map_err(io::Error::other)?)
    }

    fn kind(&self) -> BoardKind {
        self.kind
    }
}
