//! What a phone sends to set the device up: to the Wi-Fi portal, to its name server, to the Lichess
//! sign-in; and the installer's page over USB. The first byte says which.
#![no_main]

use std::net::Ipv4Addr;

use femtochess_http_server::fields;
use femtochess_lichess::signin;
use femtochess_wifi::dns;
use femtochess_wifi::improv::{DeviceInfo, Improv};
use femtochess_wifi::portal::Request;
use femtochess_wifi::service::State;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((&which, data)) = data.split_first() else {
        return;
    };
    match which {
        b'0' => {
            if let Ok(request) = Request::read(data) {
                request.form();
            }
        }
        b'1' => {
            if let Ok((target, _)) = signin::request_target(data) {
                fields(target.as_bytes());
            }
        }
        b'2' => {
            dns::answer(data, Ipv4Addr::LOCALHOST);
        }
        b'3' => {
            let info = DeviceInfo {
                firmware: "FemtoChess".into(),
                version: "0.2.0".into(),
                chip: "ESP32-P4".into(),
                name: "FemtoChess".into(),
            };
            Improv::new(info, &State::NotSetUp).receive(data);
        }
        _ => {}
    }
});
