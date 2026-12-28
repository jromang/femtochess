//! Double-click launch. Only open a port after the user picks it, and keep the open
//! link so a serial board does not reset a second time when the game starts.

use std::{cell::RefCell, rc::Rc};

use femtochess_i18n::{Language, message};
use femtochess_platform::{BoardKind, usb};
use femtochess_ui::{Chooser, ChooserText};
use slint::{ComponentHandle, SharedString};

use crate::{
    board::Board,
    diagnostics,
    links::{ESPRESSIF_SERIAL, OSA_RATES, PcBoard},
};

mod discovery;
mod web;

type Device = (String, u16, u16);

fn labels(lang: Language) -> ChooserText {
    ChooserText {
        heading: message!(lang, "desktop-title").into(),
        play: message!(lang, "desktop-virtual").into(),
        usb: message!(lang, "desktop-usb").into(),
        refresh: message!(lang, "desktop-refresh").into(),
        automatic: message!(lang, "desktop-automatic").into(),
        connect: message!(lang, "desktop-connect").into(),
        trace: message!(lang, "desktop-trace").into(),
        logs: message!(lang, "desktop-logs").into(),
        privacy: message!(lang, "desktop-privacy").into(),
        open_web: message!(lang, "desktop-open").into(),
        searching: message!(lang, "desktop-searching").into(),
    }
}

fn label((path, vid, pid): &Device, lang: Language) -> SharedString {
    if (*vid, *pid) == ESPRESSIF_SERIAL {
        return format!("{path} · {}", message!(lang, "desktop-esp")).into();
    }
    match usb::known(*vid, *pid) {
        Some(board) if board.transport.serial().is_none() => {
            format!("{} ({vid:04x}:{pid:04x})", board.name).into()
        }
        Some(board) => format!("{path} · {}", board.name).into(),
        None => format!("{path} · USB {vid:04x}:{pid:04x}").into(),
    }
}

fn scan(window: &Chooser, lang: Language) -> Vec<Device> {
    let ports = PcBoard::candidates();
    window.set_devices(slint::ModelRc::new(
        ports
            .iter()
            .map(|p| label(p, lang))
            .collect::<slint::VecModel<_>>(),
    ));
    window.set_message(
        if ports.is_empty() {
            message!(lang, "desktop-no-usb")
        } else {
            message!(lang, "desktop-port")
        }
        .into(),
    );
    ports
}

fn board((path, vid, pid): &Device, protocol: i32, rate: i32) -> PcBoard {
    let kind = if path.starts_with("hid:") || path.starts_with("/dev/hidraw") {
        None
    } else {
        match protocol {
            1 => Some(BoardKind::EBoard),
            2 => Some(BoardKind::Certabo),
            3 => Some(BoardKind::ChessLink),
            4 => Some(BoardKind::SaitekOsa),
            _ => None,
        }
    };
    let board = PcBoard::from_ids(path, kind, Some((*vid, *pid)));
    match (kind, OSA_RATES.get(rate as usize)) {
        (Some(BoardKind::SaitekOsa), Some(&baud)) => board.with_osa_baud(baud),
        _ => board,
    }
}

pub(crate) fn choose(trace: bool) -> Result<Option<Board>, slint::PlatformError> {
    let window = Chooser::new()?;
    let lang = sys_locale::get_locales()
        .find_map(|locale| Language::from_accept_language(&locale))
        .unwrap_or_default();
    window.set_labels(labels(lang));
    web::connect(&window, lang);
    window.set_trace_board(trace);
    window.set_osa_rates(slint::ModelRc::new(
        OSA_RATES
            .iter()
            .map(|baud| SharedString::from(format!("{baud} baud")))
            .collect::<slint::VecModel<_>>(),
    ));
    let weak = window.as_weak();
    window.on_open_logs(move || {
        if let Some(window) = weak.upgrade()
            && let Err(e) = diagnostics::show_folder()
        {
            window.set_message(
                message!(lang, "desktop-folder-error", error = e.to_string().as_str()).into(),
            );
        }
    });
    let ports = Rc::new(RefCell::new(scan(&window, lang)));
    let devices = ports.clone();
    let weak = window.as_weak();
    window.on_refresh(move || {
        let Some(window) = weak.upgrade() else { return };
        *devices.borrow_mut() = scan(&window, lang);
    });
    let result = Rc::new(RefCell::new(None));
    let selected = result.clone();
    let weak = window.as_weak();
    window.on_play(move |index: i32, protocol, rate| {
        let Some(window) = weak.upgrade() else { return };
        let trace = index >= 0 && window.get_trace_board();
        if let Err(e) = diagnostics::start(trace) {
            if trace {
                window.set_message(
                    message!(lang, "desktop-trace-error", error = e.to_string().as_str()).into(),
                );
                return;
            }
            eprintln!("Cannot start diagnostics: {e}");
        }
        let chosen = if index == -1 {
            Board::Emulated
        } else {
            let ports = ports.borrow();
            let Some(port) = ports.get(index as usize) else {
                return;
            };
            let board = board(port, protocol, rate);
            match board.open() {
                Ok(link) => Board::Real(board, link),
                Err(error) => {
                    window.set_message(
                        message!(
                            lang,
                            "desktop-usb-error",
                            error = error.to_string().as_str()
                        )
                        .into(),
                    );
                    return;
                }
            }
        };
        *selected.borrow_mut() = Some(chosen);
        if let Err(error) = window.hide() {
            log::warn!("Cannot hide the chooser: {error}");
        }
    });
    window.run()?;
    Ok(result.take())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bauerino_listens_with_dtr_in_automatic_and_certabo_modes() {
        let port = ("COM7".into(), 0x303a, 0x1001);
        assert!(label(&port, Language::En).contains("Bauerino"));
        for protocol in [0, 2] {
            let candidate = board(&port, protocol, 0);
            assert_eq!(candidate.probe, [BoardKind::Bauerino]);
            let line = candidate.serial.expect("USB serial");
            assert_eq!((line.baud, line.dtr, line.rts), (38400, true, true));
        }
        let dgt = board(&port, 1, 0);
        assert_eq!(dgt.kind, BoardKind::EBoard);
        assert!(dgt.probe.is_empty());
        let cp210x = board(&("COM8".into(), 0x10c4, 0xea60), 2, 0);
        assert_eq!(cp210x.kind, BoardKind::Certabo);
        assert!(!cp210x.serial.expect("CP210x").dtr);
    }

    #[test]
    fn serial_choice_preserves_autodetection_or_forces_a_protocol() {
        let adapter = ("COM4".into(), 0x10c4, 0xea60);
        assert!(board(&adapter, 0, 3).probe.contains(&BoardKind::ChessLink));
        let osa = board(&adapter, 4, 0);
        assert!(osa.probe.is_empty());
        assert_eq!(osa.serial.map(|line| line.baud), Some(1200));
    }

    #[test]
    fn an_ftdi_osa_link_uses_the_selected_speed_only_in_manual_mode() {
        let adapter = ("COM4".into(), 0x0403, 0x6001);
        for (index, baud) in [1200, 2400, 4800, 9600].into_iter().enumerate() {
            let osa = board(&adapter, 4, index as i32);
            assert!(osa.probe.is_empty());
            let line = osa.serial.expect("OSA serial port");
            assert_eq!((line.baud, line.dtr, line.rts), (baud, false, true));
        }
        let auto = board(&adapter, 0, 3);
        assert!(auto.probe.contains(&BoardKind::SaitekOsa));
        // A DGT board is asked first, at its 9600 baud.
        assert_eq!(auto.serial.map(|line| line.baud), Some(9600));
        assert_eq!(
            board(&adapter, 3, 3).serial.map(|line| line.baud),
            Some(38400)
        );
    }

    #[test]
    fn chessnut_always_uses_hid_even_after_a_serial_choice() {
        let device = ("hid:test".into(), 0x2d80, 0x8002);
        let chessnut = board(&device, 4, 3);
        assert_eq!(chessnut.kind, BoardKind::Chessnut);
        assert!(chessnut.serial.is_none());
    }
}
