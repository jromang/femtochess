//! FemtoChess Web on the live game: what the paired browser and a spectator see, and what they may
//! do.

use std::io::{Read as _, Write as _};
use std::net::{SocketAddr, TcpListener, TcpStream};

use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::reader::{BoardEvent, BoardRequest, Lost};
use femtochess_core::shakmaty::Board;
use femtochess_lichess::TOKEN_KEY;
use femtochess_platform::Secrets;
use femtochess_ui_model::{Command, Language, View, WifiView};
use serde_json::{Value, json};

use crate::support::{Card, Device, Lichess, Setup, Silent, network_of};

#[test]
fn web_diagrams_need_a_legal_confirmed_position_and_the_same_game() {
    let card = Card::new("web-diagram");
    let mut device = Setup::on(&card).start();
    let codes = codes_from_board(&Board::new(), Orientation::WhiteBottom);
    device.send(BoardEvent::Occupancy(codes.map(|p| !p.is_empty())));
    device.send(BoardEvent::Pieces(codes));
    device.tick();
    let state = device.state();
    assert!(state.get("actual").is_none());
    assert_eq!(
        state["occupied"],
        format!("{}{}{}", "1".repeat(16), "0".repeat(32), "1".repeat(16))
    );
    let guest = device.guest(&json!({"op":"state"}));
    assert!(guest.is_object() && guest.get("occupied").is_none());
    let id = device.session().game_id();
    let legal = "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 2";
    let mut play = device.request("position");
    play["value"] = json!(legal);
    play["paused"] = json!(false);
    assert!(device.web(&play).is_null());
    play["confirmed"] = json!(true);
    assert!(device.guest(&play).is_null());
    for bad in [
        "4k3/8/8/8/8/8/8/8 w - - 0 1",
        "4k3/4K3/8/8/8/8/8/8 w - - 0 1",
        "4k3/8/8/8/8/8/4P3/4K3 w K - 0 1",
        "4k3/8/8/8/8/8/4P3/4K3 w - e6 0 1",
        "4k3/8/8/8/8/8/4R3/4K3 w - - 0 1",
    ] {
        play["value"] = json!(bad);
        assert_eq!(
            device.web(&json!({"op":"validatePosition","value":bad})),
            json!(false),
            "{bad}"
        );
        assert!(device.web(&play).is_null());
    }
    assert_eq!(device.session().game_id(), id);
    let follows = |device: &Device| {
        device
            .requests
            .try_iter()
            .filter_map(|request| match request {
                BoardRequest::Follow(position) => Some(*position),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert!(follows(&device).is_empty());
    assert_eq!(
        device.web(&json!({"op":"validatePosition","value":legal})),
        json!(true)
    );
    device.touch(Command::OpenSetup);
    play["value"] = json!(legal);
    assert!(device.web(&play).is_null(), "changed pause state");
    play["paused"] = json!(true);
    assert_eq!(device.web(&play), json!(true));
    assert!(!device.session().suspended());
    assert!(device.web(&play).is_null(), "stale game");
    assert_eq!(device.state()["fen"], legal);
    let current = device.session().game().current().clone();
    assert_eq!(follows(&device), [current]);
    device.send(BoardEvent::Disconnected(Lost::Unplugged));
    device.tick();
    let lost = device.state();
    assert!(lost.get("occupied").is_none() && lost.get("actual").is_none());
}

#[test]
fn web_practice_never_plays_a_trial_move_or_stops_a_live_game() {
    let card = Card::new("web-practice");
    card.add_engines();
    let mut device = Setup::on(&card).together(true).play();
    let practice = |device: &mut Device| {
        let mut request = device.request("practice");
        request["paused"] = device.state()["paused"].clone();
        request["confirmed"] = json!(true);
        request
    };
    let original = device.game_pgn();
    let state = device.state();
    assert_eq!(state["practiceReady"], true);
    let mut request = practice(&mut device);
    assert!(device.guest(&request).is_null());
    request["confirmed"] = json!(false);
    assert!(device.web(&request).is_null());
    request["confirmed"] = json!(true);
    assert_eq!(device.web(&request), json!(true));
    assert!(device.session().suspended());
    assert!(device.web(&request).is_null());
    device.play("d2d4");
    device.tick();
    let reading = device.state();
    assert_ne!(reading["actual"], state["actual"]);
    assert_eq!(reading["fen"], state["fen"]);
    assert_eq!(reading["practiceReady"], true);
    assert_eq!(original, device.game_pgn());
    device.touch(Command::CloseSetup);
    assert_eq!(original, device.game_pgn());
    device.show(&Board::new());
    device.tick();
    device.play("e2e4");
    device.tick();
    assert_eq!(device.state()["practiceReady"], false);
    let live = practice(&mut device);
    assert!(device.web(&live).is_null());
    assert!(!device.session().suspended());
}

#[test]
fn web_reads_piece_sensors_in_the_sessions_orientation() {
    let card = Card::new("web-flipped");
    let mut device = Setup::on(&card).start();
    device.show_from(&Board::new(), Orientation::BlackBottom);
    device.tick();
    assert_eq!(device.session().orientation(), Orientation::BlackBottom);
    device.touch(Command::OpenSetup);
    let placement = "4k3/8/8/8/4P3/8/8/4K3";
    let diagram: Board = placement.parse().expect("a diagram");
    device.show_from(&diagram, Orientation::BlackBottom);
    device.tick();
    let live = device.state();
    assert_eq!(live["actual"], placement);
    assert!(live.get("occupied").is_none());
}

#[test]
fn web_observers_stale_commands_and_online_games_are_read_only() {
    let card = Card::new("web-safety");
    let mut setup = Setup::without_board(&card);
    setup.capabilities.wifi = true;
    setup.secrets.set(TOKEN_KEY, "token").expect("kept");
    let lichess = Lichess::default();
    setup.network = Some(network_of(Silent, lichess.clone()));
    let mut device = setup.start();
    let guest = device.guest(&json!({"op":"state"}));
    assert_eq!(guest["guest"], true);
    for key in ["actual", "lines", "expected", "pending", "switchSides"] {
        assert!(guest.get(key).is_none());
    }
    let french = |device: &mut Device| {
        let mut change = device.request("language");
        change["value"] = json!("fr");
        change
    };
    let valid = french(&mut device);
    assert!(device.guest(&valid).is_null());
    let mut stale = valid.clone();
    stale["ply"] = json!(30);
    assert!(device.web(&stale).is_null());
    assert_eq!(device.ui().language(), Language::En);
    assert_eq!(device.web(&valid), json!(true));
    assert_eq!(device.ui().language(), Language::Fr);

    device.play_online();
    let online = device.state();
    assert_eq!(online["online"], true);
    assert!(device.web(&json!({"op":"progress"})).is_null());
    assert!(online.get("lines").is_none());
    let change = french(&mut device);
    assert!(device.web(&change).is_null());
    let mut trial = change;
    trial["confirmed"] = json!(true);
    trial["paused"] = online["paused"].clone();
    trial["value"] = online["fen"].clone();
    for op in ["explore", "reviewPosition", "practice", "pgn"] {
        trial["op"] = json!(op);
        assert!(device.web(&trial).is_null(), "{op}");
    }
}

/// The pairing screen.
fn page(device: &Device) -> WifiView {
    let View::Wifi(view) = device.view() else {
        panic!("expected pairing screen")
    };
    view
}

/// A browser pairs with the code: the token it is given.
fn pair(address: SocketAddr, code: &str) -> Value {
    let mut stream = TcpStream::connect(address).expect("the page's server");
    write!(
        stream,
        "POST /api/v1/pair HTTP/1.1\r\nHost: {address}\r\nX-Femto: pair\r\n\
         Content-Length: {}\r\n\r\n{code}",
        code.len()
    )
    .expect("sent");
    let mut answer = String::new();
    stream.read_to_string(&mut answer).expect("answered");
    let (head, body) = answer.split_once("\r\n\r\n").expect("a head and a body");
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    serde_json::from_str(body).expect("JSON")
}

#[test]
fn web_settings_open_pair_and_revoke() {
    let card = Card::new("web-settings");
    // Something else listens on the page's port.
    let taken = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let port = taken.local_addr().expect("its address").port();
    let on_port = |port| {
        let mut setup = Setup::without_board(&card);
        setup.capabilities.wifi = true;
        setup.config.web_port = Some(port);
        let mut device = setup.start();
        device.touch(Command::OpenSettings);
        device.touch(Command::OpenWeb);
        device
    };
    let mut device = on_port(port);
    assert_eq!(page(&device).actions[0].command, Command::ToggleWeb);
    assert!(page(&device).qr.is_none());
    device.touch(Command::ToggleWeb);
    let failure = page(&device);
    assert!(failure.problem && failure.qr.is_none());
    assert!(
        failure.text.starts_with(&format!("TCP {port} ")),
        "{}",
        failure.text
    );
    assert_eq!(failure.detail, "127.0.0.1");
    assert_eq!(failure.actions[0].command, Command::ToggleWeb);
    assert!(device.web_server().is_none());

    let mut device = on_port(0);
    device.touch(Command::ToggleWeb);
    let server = device.web_server().expect("started");
    let url = server.address.clone();
    let code = server.pairing_code().expect("a code").to_string();
    let open = page(&device);
    assert!(open.qr.is_some() && !open.problem);
    assert_eq!(open.text, url);
    assert!(open.detail.ends_with(&code));
    let address = url
        .trim_start_matches("http://")
        .trim_end_matches('/')
        .parse()
        .expect("an address");
    assert!(pair(address, &code)["token"].is_string());
    device.tick();
    let paired = page(&device);
    assert!(paired.qr.is_none());
    assert!(paired.detail.is_empty());
    assert_eq!(paired.text, url);
    device.touch(Command::ToggleWeb);
    assert!(device.web_server().is_none());
    assert_ne!(page(&device).text, url);
}
