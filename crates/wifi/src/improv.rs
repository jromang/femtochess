//! Improv Serial: right after flashing, the installer's page (ESP Web Tools) offers to set up
//! Wi-Fi over the same USB cable. Its packets travel on the board's serial console, among the
//! logs: `IMPROV`, version 1, a type, a length, the data, a checksum (the low byte of the sum of
//! every byte before it) and a newline. See improv-wifi.com and improv-wifi/sdk-serial-js.
//!
//! [`Improv`] is the board's side: bytes in, bytes out, and what the board must do
//! ([`Action`]), which the Wi-Fi [`crate::service`] carries out.

use femtochess_platform::WifiNetwork;

use crate::service::State;

const HEADER: &[u8; 6] = b"IMPROV";
const VERSION: u8 = 1;

// Packet types.
const CURRENT_STATE: u8 = 0x01;
const ERROR_STATE: u8 = 0x02;
const RPC: u8 = 0x03;
const RPC_RESULT: u8 = 0x04;

// The board's states.
const READY: u8 = 0x02;
const PROVISIONING: u8 = 0x03;
const PROVISIONED: u8 = 0x04;

// Errors.
const INVALID_RPC: u8 = 0x01;
const UNKNOWN_COMMAND: u8 = 0x02;
const UNABLE_TO_CONNECT: u8 = 0x03;

// Commands.
const SEND_WIFI_SETTINGS: u8 = 0x01;
const REQUEST_STATE: u8 = 0x02;
const REQUEST_INFO: u8 = 0x03;
const REQUEST_NETWORKS: u8 = 0x04;

/// What the installer's page shows about the board; `firmware` is compared with the name in
/// its manifest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceInfo {
    pub firmware: String,
    pub version: String,
    pub chip: String,
    pub name: String,
}

/// What the board must do for the installer.
#[derive(Clone, PartialEq, Eq)]
pub enum Action {
    Join { ssid: String, password: String },
    Scan,
}

impl std::fmt::Debug for Action {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Action::Join { ssid, .. } => f
                .debug_struct("Join")
                .field("ssid", ssid)
                .finish_non_exhaustive(),
            Action::Scan => write!(f, "Scan"),
        }
    }
}

/// The reply to some bytes from the installer, and what the board must do.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Output {
    /// To write to the serial port.
    pub reply: Vec<u8>,
    pub actions: Vec<Action>,
}

/// Where the reader is in the byte stream.
#[derive(Clone, Copy, Debug)]
enum Reading {
    /// At the start of a line: a packet or a log line.
    Line,
    /// In a packet of this many bytes.
    Packet(usize),
    /// In a line that is not a packet, until its newline.
    Skip,
}

/// The board's side of Improv Serial.
#[derive(Debug)]
pub struct Improv {
    info: DeviceInfo,
    line: Vec<u8>,
    reading: Reading,
    state: u8,
    /// The installer waits for a network to be joined.
    joining: bool,
    /// The installer waits for a scan.
    scanning: bool,
}

impl Improv {
    pub fn new(info: DeviceInfo, wifi: &State) -> Improv {
        Improv {
            info,
            line: Vec::new(),
            reading: Reading::Line,
            state: if matches!(wifi, State::Connected { .. }) {
                PROVISIONED
            } else {
                READY
            },
            joining: false,
            scanning: false,
        }
    }

    /// Bytes read from the serial port; anything that is not a packet is skipped.
    pub fn receive(&mut self, bytes: &[u8]) -> Output {
        let mut out = Output::default();
        for &byte in bytes {
            match self.reading {
                Reading::Skip => {
                    if byte == b'\n' {
                        self.reading = Reading::Line;
                    }
                }
                Reading::Packet(len) => {
                    self.line.push(byte);
                    if self.line.len() == len {
                        let packet = std::mem::take(&mut self.line);
                        self.handle(&packet, &mut out);
                        self.reading = Reading::Line;
                    }
                }
                Reading::Line => {
                    if byte == b'\n' {
                        self.line.clear();
                        continue;
                    }
                    self.line.push(byte);
                    if self.line.len() == 9 {
                        if &self.line[..6] == HEADER {
                            self.reading = Reading::Packet(9 + self.line[8] as usize + 1);
                        } else {
                            self.line.clear();
                            self.reading = Reading::Skip;
                        }
                    }
                }
            }
        }
        out
    }

    /// A whole packet: header, version, type, length, data, checksum.
    fn handle(&mut self, packet: &[u8], out: &mut Output) {
        let (body, checksum) = packet.split_at(packet.len() - 1);
        if packet[6] != VERSION || sum(body) != checksum[0] || packet[7] != RPC {
            return;
        }
        let data = &packet[9..packet.len() - 1];
        let (Some(&command), Some(&len)) = (data.first(), data.get(1)) else {
            out.reply.extend(error(INVALID_RPC));
            return;
        };
        let Some(args) = data.get(2..2 + len as usize) else {
            out.reply.extend(error(INVALID_RPC));
            return;
        };
        match command {
            SEND_WIFI_SETTINGS => match settings(args) {
                Some((ssid, password)) => {
                    self.state = PROVISIONING;
                    self.joining = true;
                    out.reply.extend(packet_of(CURRENT_STATE, &[PROVISIONING]));
                    out.actions.push(Action::Join { ssid, password });
                }
                None => out.reply.extend(error(INVALID_RPC)),
            },
            REQUEST_STATE => {
                out.reply.extend(packet_of(CURRENT_STATE, &[self.state]));
                if self.state == PROVISIONED {
                    out.reply.extend(rpc_result(REQUEST_STATE, &[]));
                }
            }
            REQUEST_INFO => {
                let info = &self.info;
                out.reply.extend(rpc_result(
                    REQUEST_INFO,
                    &[&info.firmware, &info.version, &info.chip, &info.name],
                ));
            }
            REQUEST_NETWORKS => {
                self.scanning = true;
                out.actions.push(Action::Scan);
            }
            _ => out.reply.extend(error(UNKNOWN_COMMAND)),
        }
    }

    /// The Wi-Fi's news: how joining went, for an installer waiting for it.
    pub fn on_wifi(&mut self, state: &State) -> Vec<u8> {
        let mut reply = Vec::new();
        match state {
            State::Connected { .. } => {
                if self.state != PROVISIONED {
                    self.state = PROVISIONED;
                    reply.extend(packet_of(CURRENT_STATE, &[PROVISIONED]));
                }
                if std::mem::take(&mut self.joining) {
                    reply.extend(rpc_result(SEND_WIFI_SETTINGS, &[]));
                }
            }
            State::Connecting { .. } | State::Starting | State::SettingUp(_) => {}
            State::NotSetUp | State::Offline { .. } => {
                if std::mem::take(&mut self.joining) {
                    reply.extend(error(UNABLE_TO_CONNECT));
                }
                if self.state != READY {
                    self.state = READY;
                    reply.extend(packet_of(CURRENT_STATE, &[READY]));
                }
            }
        }
        reply
    }

    /// The networks a scan found, for an installer waiting for them: one result each (name,
    /// signal in dBm, whether a password is needed), then an empty one.
    pub fn on_networks(&mut self, networks: &[WifiNetwork]) -> Vec<u8> {
        if !std::mem::take(&mut self.scanning) {
            return Vec::new();
        }
        let mut reply = Vec::new();
        for network in networks {
            let dbm = (i32::from(network.signal) / 2 - 100).to_string();
            let secure = if network.secure { "YES" } else { "NO" };
            reply.extend(rpc_result(REQUEST_NETWORKS, &[&network.ssid, &dbm, secure]));
        }
        reply.extend(rpc_result(REQUEST_NETWORKS, &[]));
        reply
    }
}

/// The SSID and password of a Wi-Fi settings command.
fn settings(args: &[u8]) -> Option<(String, String)> {
    let ssid_len = *args.first()? as usize;
    let ssid = args.get(1..1 + ssid_len)?;
    let password_len = *args.get(1 + ssid_len)? as usize;
    let password = args.get(2 + ssid_len..2 + ssid_len + password_len)?;
    Some((
        String::from_utf8(ssid.to_vec()).ok()?,
        String::from_utf8(password.to_vec()).ok()?,
    ))
}

fn sum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |a, &b| a.wrapping_add(b))
}

/// A packet of `kind` with `data` (at most 255 bytes), checksum and newline.
pub fn packet_of(kind: u8, data: &[u8]) -> Vec<u8> {
    let data = &data[..data.len().min(255)];
    let mut packet = Vec::with_capacity(data.len() + 11);
    packet.extend_from_slice(HEADER);
    packet.extend_from_slice(&[VERSION, kind, data.len() as u8]);
    packet.extend_from_slice(data);
    packet.push(sum(&packet));
    packet.push(b'\n');
    packet
}

fn error(code: u8) -> Vec<u8> {
    packet_of(ERROR_STATE, &[code])
}

/// The result of `command`: its strings, each with its length, those that fit.
fn rpc_result(command: u8, strings: &[&str]) -> Vec<u8> {
    let mut list = Vec::new();
    for s in strings {
        let bytes = &s.as_bytes()[..s.len().min(255)];
        if list.len() + 1 + bytes.len() > 253 {
            break;
        }
        list.push(bytes.len() as u8);
        list.extend_from_slice(bytes);
    }
    let mut data = vec![command, list.len() as u8];
    data.extend(list);
    packet_of(RPC_RESULT, &data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{IpAddr, Ipv4Addr};

    fn info() -> DeviceInfo {
        DeviceInfo {
            firmware: "FemtoChess".into(),
            version: "0.1.0".into(),
            chip: "ESP32-P4".into(),
            name: "FemtoChess".into(),
        }
    }

    /// What the installer's page sends: an RPC packet, as sdk-serial-js builds it.
    fn rpc(command: u8, args: &[u8]) -> Vec<u8> {
        let mut data = vec![command, args.len() as u8];
        data.extend_from_slice(args);
        packet_of(RPC, &data)
    }

    /// The packets in a reply, as (type, data).
    fn packets(mut bytes: &[u8]) -> Vec<(u8, Vec<u8>)> {
        let mut out = Vec::new();
        while !bytes.is_empty() {
            assert_eq!(&bytes[..7], b"IMPROV\x01");
            let len = bytes[8] as usize;
            let (packet, rest) = bytes.split_at(9 + len + 2);
            assert_eq!(packet[9 + len], sum(&packet[..9 + len]), "checksum");
            assert_eq!(packet[10 + len], b'\n');
            out.push((packet[7], packet[9..9 + len].to_vec()));
            bytes = rest;
        }
        out
    }

    #[test]
    fn frames_packets_as_the_sdk_does() {
        // The SDK's request for the current state: header, version 1, RPC, length 2, command 2,
        // no data, checksum, newline.
        let request = rpc(REQUEST_STATE, &[]);
        let expected_sum = b"IMPROV"
            .iter()
            .chain(&[1, 3, 2, 2, 0])
            .fold(0u8, |a, &b| a.wrapping_add(b));
        assert_eq!(
            request,
            [b"IMPROV".as_slice(), &[1, 3, 2, 2, 0, expected_sum, b'\n']].concat()
        );
    }

    #[test]
    fn answers_through_the_logs_and_sets_up_wifi() {
        let mut improv = Improv::new(info(), &State::NotSetUp);
        // Logs around the packets are skipped; a packet may come in pieces.
        let mut input = b"I (1234) boot: FemtoChess\n".to_vec();
        input.extend(rpc(REQUEST_STATE, &[]));
        input.extend(b"W (1250) wifi: no network\n");
        let (first, second) = input.split_at(30);
        let mut out = improv.receive(first);
        let more = improv.receive(second);
        out.reply.extend(more.reply);
        assert_eq!(packets(&out.reply), [(CURRENT_STATE, vec![READY])]);

        let out = improv.receive(&rpc(REQUEST_INFO, &[]));
        let (kind, data) = &packets(&out.reply)[0];
        assert_eq!(*kind, RPC_RESULT);
        assert_eq!(data[0], REQUEST_INFO);
        assert_eq!(&data[2..13], b"\x0aFemtoChess");

        // A scan: one result a network, then an empty one.
        let out = improv.receive(&rpc(REQUEST_NETWORKS, &[]));
        assert_eq!(out.actions, [Action::Scan]);
        let networks = [WifiNetwork {
            ssid: "Home".into(),
            signal: 80,
            secure: true,
        }];
        let results = packets(&improv.on_networks(&networks));
        assert_eq!(
            results[0].1,
            [&[REQUEST_NETWORKS, 13, 4][..], b"Home\x03-60\x03YES"].concat()
        );
        assert_eq!(results[1].1, [REQUEST_NETWORKS, 0]);
        assert!(improv.on_networks(&networks).is_empty(), "once");

        // Wi-Fi settings: provisioning, then an error and ready again, then provisioned.
        let args = [&[4][..], b"Home", &[6], b"secret"].concat();
        let out = improv.receive(&rpc(SEND_WIFI_SETTINGS, &args));
        assert_eq!(packets(&out.reply), [(CURRENT_STATE, vec![PROVISIONING])]);
        assert_eq!(
            out.actions,
            [Action::Join {
                ssid: "Home".into(),
                password: "secret".into()
            }]
        );
        assert!(!format!("{:?}", out.actions).contains("secret"));
        assert_eq!(
            packets(&improv.on_wifi(&State::Offline { failed: None })),
            [
                (ERROR_STATE, vec![UNABLE_TO_CONNECT]),
                (CURRENT_STATE, vec![READY])
            ]
        );
        improv.receive(&rpc(SEND_WIFI_SETTINGS, &args));
        let connected = State::Connected {
            ssid: "Home".into(),
            ip: IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20)),
        };
        assert_eq!(
            packets(&improv.on_wifi(&connected)),
            [
                (CURRENT_STATE, vec![PROVISIONED]),
                (RPC_RESULT, vec![SEND_WIFI_SETTINGS, 0])
            ]
        );
        let out = improv.receive(&rpc(REQUEST_STATE, &[]));
        assert_eq!(
            packets(&out.reply),
            [
                (CURRENT_STATE, vec![PROVISIONED]),
                (RPC_RESULT, vec![REQUEST_STATE, 0])
            ]
        );
    }

    #[test]
    fn refuses_what_it_does_not_understand() {
        let mut improv = Improv::new(info(), &State::NotSetUp);
        let out = improv.receive(&rpc(0x42, &[]));
        assert_eq!(packets(&out.reply), [(ERROR_STATE, vec![UNKNOWN_COMMAND])]);
        let out = improv.receive(&rpc(SEND_WIFI_SETTINGS, &[9, b'x']));
        assert_eq!(packets(&out.reply), [(ERROR_STATE, vec![INVALID_RPC])]);
        let mut corrupt = rpc(REQUEST_STATE, &[]);
        corrupt[11] ^= 1;
        assert!(
            improv.receive(&corrupt).reply.is_empty(),
            "a bad checksum is ignored"
        );
    }
}
