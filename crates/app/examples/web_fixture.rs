//! A device in memory that serves FemtoChess Web to a real browser: the tests' device, on real
//! time. `tools/web/smoke.py` runs it.
//!
//! ```text
//! web_fixture CARD [SCENARIO]
//! ```
//!
//! `CARD` is the folder of its card, emptied first. It prints `WEB_FIXTURE` and the address that
//! pairs a browser, and stops after three minutes. The scenarios:
//!
//! - `progress`: a player who has solved puzzles and played rated games;
//! - `personal`: a card with everything a backup takes, and something it must leave;
//! - `practice`: the e-board follows the standard input, a move (`e2e4`) or a position (`fen …`)
//!   a line;
//! - `speech`: the same board with a synthetic Ogg Opus voice on the card;
//! - `variation`: Maia and Gaia (stand-ins), and an opening tree;
//! - `occupancy`: an e-board that knows where pieces stand, not which;
//! - `updates`: release 0.2.0 to download.
//! - `inventory`: an installed item from the current signed test release.
//! - `books`: both local engines and a choice of two opening books.
//! - `direct`: a local choice to disable the PIN, until `protect` on standard input.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use femtochess_app::TICK;
use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::eboard::BoardEvent;
use femtochess_core::preferences::Preferences;
use femtochess_core::shakmaty::Board;
use femtochess_core::{estimate, puzzle, repertoire};
use femtochess_ui_model::{Command, WebAccess};

#[expect(
    dead_code,
    unused_imports,
    reason = "the tests' device: they use the rest of it"
)]
#[path = "../tests/it/support/mod.rs"]
mod support;

use support::{Card, Device, FakeUpdate, Releases, Setup, connected, updating};

/// How long it serves: a guard, should nobody stop it.
const SERVES: Duration = Duration::from_mins(3);

fn main() {
    let mut arguments = std::env::args().skip(1);
    let folder = arguments.next().expect("the card's folder");
    let card = Card::at(PathBuf::from(folder));
    let scenario = arguments.next();
    let mut lines = None;
    let mut device = match scenario.as_deref() {
        None => real_time(Setup::on(&card)).play(),
        Some("direct") => {
            lines = Some(standard_input());
            direct_access(&card)
        }
        Some("books") => {
            card.add_engines();
            card.prefer(&with_time_odds());
            card.write(
                "books/engine/books.ini",
                "[a.bin]\nlarge = A\n[b.bin]\nlarge = B\n",
            );
            real_time(Setup::on(&card)).play()
        }
        Some("diagnostics") => {
            use femtochess_app::diagnostics;
            diagnostics::start();
            for index in 1..=140 {
                diagnostics::memory(index, index, index);
            }
            card.write("logs/diagnostics.json", br#"[{"seconds":1,"event":{"site":{"severity":"warning","line":145,"subsystem":"network"}},"private":"private-net"}]"#);
            real_time(Setup::on(&card)).start()
        }
        Some("progress") => {
            add_progress(&card);
            real_time(Setup::on(&card)).play()
        }
        Some("personal") => {
            add_personal(&card);
            real_time(Setup::on(&card)).play()
        }
        Some("practice" | "speech") => {
            if scenario.as_deref() == Some("speech") {
                add_voice(&card).expect("the fixture can encode a mono Opus stream");
            }
            lines = Some(standard_input());
            real_time(Setup::on(&card)).play()
        }
        Some(set @ ("nprimo" | "diablo68")) => {
            card.manual_machine(set);
            real_time(Setup::on(&card)).play()
        }
        Some("broadcast") => {
            lines = Some(standard_input());
            card.add_engines();
            support::Lichess::default().signed_in(real_time(Setup::on(&card)))
        }
        Some("variation") => {
            card.add_engines();
            card.add_tree();
            real_time(Setup::on(&card).together(true)).play()
        }
        Some("engines") => {
            card.add_engines();
            support::bridges::Bridges::default().play(real_time(Setup::on(&card)))
        }
        Some("occupancy") => {
            let device = real_time(Setup::on(&card)).start();
            let codes = codes_from_board(&Board::new(), Orientation::WhiteBottom);
            device.send(BoardEvent::Occupancy(codes.map(|p| !p.is_empty())));
            device.show(&Board::new());
            device
        }
        Some(scenario @ ("updates" | "inventory")) => {
            let releases = Releases::publish();
            let running = if scenario == "inventory" {
                card.write("books/notes.txt", support::NOTES);
                "0.2.0"
            } else {
                "0.1.0"
            };
            let mut setup = updating(&card, &releases, &FakeUpdate::of(running));
            setup.config.updates.automatic = false;
            connected(real_time(setup), &releases)
        }
        Some(other) => panic!("no scenario {other}"),
    };
    enable_web(&mut device);
    let start = Instant::now();
    while start.elapsed() < SERVES {
        if let Some(line) = lines.as_ref().and_then(|lines| lines.try_recv().ok()) {
            match line.trim() {
                "protect" => device.touch(Command::SetWebAccess(WebAccess::Pin)),
                "confirm" => device.touch(Command::LichessAction),
                "dismiss" => device.touch(Command::CloseLichess),
                input => follow(&device, input),
            }
        }
        device.tick();
        std::thread::sleep(TICK);
    }
}

fn enable_web(device: &mut Device) {
    device.touch(Command::ToggleWeb);
    let server = device.web_server().expect("the page is served");
    if server.direct() {
        println!("WEB_FIXTURE {}", server.address);
    } else {
        let code = server.pairing_code().expect("a code to pair with");
        println!("WEB_FIXTURE {}#pair={code}", server.address);
    }
}

fn direct_access(card: &Card) -> Device {
    let mut setup = real_time(Setup::on(card));
    setup.capabilities.wifi = true;
    let mut device = setup.play();
    device.touch(Command::OpenSettings);
    device.touch(Command::OpenWeb);
    device.touch(Command::AskDirectAccess);
    device.touch(Command::SetWebAccess(WebAccess::Direct));
    device
}

fn with_time_odds() -> Preferences {
    let mut prefs = Preferences::default();
    let odds = femtochess_core::clock::Cadence::tournament(40, 75, 15, 30).with_black_minutes(70);
    prefs.custom_times[odds.mode()] = Some(odds);
    prefs
}

/// On this PC's clock, its page on any free port.
fn real_time(mut setup: Setup<'_>) -> Setup<'_> {
    setup.uptime = Some(Box::new(Instant::now()));
    setup.config.web_port = Some(0);
    setup
}

/// A line of the standard input: what the e-board shows next.
fn follow(device: &Device, line: &str) {
    match line.strip_prefix("fen ") {
        Some(fen) => {
            let placement = fen.split_whitespace().next().unwrap_or_default();
            device.show(&placement.parse().expect("a position"));
        }
        None => device.play(line),
    }
}

/// The lines of the standard input, as they come.
fn standard_input() -> Receiver<String> {
    // One at a time: the board shows each before the next.
    let (sender, lines) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        for line in std::io::stdin().lines() {
            if sender.send(line.expect("text")).is_err() {
                break;
            }
        }
    });
    lines
}

fn add_voice(card: &Card) -> Result<(), Box<dyn std::error::Error>> {
    use femtochess_audio::voice;
    use opus_pure::{Application, OggOpusWriter, OpusEncoder, OpusHead};

    let pack = "en-test";
    let (sound, index) = voice::paths(pack);
    let mut encoder = OpusEncoder::new(16_000, 1, Application::Audio)?;
    let head = OpusHead::for_encoder(&encoder, 16_000);
    let mut writer = OggOpusWriter::new(Vec::new(), head)?;
    // WebKit can report a zero duration for a short clip with few Ogg pages.
    // Give its metadata reader several page timestamps before the end.
    writer.set_page_target(1024);
    let tone: Vec<f32> = (0..320)
        .map(|i| (i as f32 * std::f32::consts::TAU / 40.).sin() * 0.1)
        .collect();
    let mut packet = vec![0; opus_pure::MAX_PACKET_BYTES];
    for _ in 0..50 {
        let n = encoder.encode(&tone, tone.len(), &mut packet)?;
        writer.write_packet(&packet[..n])?;
    }
    let clips: std::collections::BTreeMap<_, _> = voice::all_clip_ids()
        .into_iter()
        .map(|id| (id, [100, 200]))
        .collect();
    let metadata =
        serde_json::json!({"version":1,"language":"en","voice":"test","name":"Test","clips":clips});
    card.write(&sound, writer.finish()?);
    card.write(&index, serde_json::to_vec(&metadata)?);
    card.prefer(&Preferences {
        voice: Some(pack.into()),
        ..Preferences::default()
    });
    Ok(())
}

fn add_progress(card: &Card) {
    card.add_puzzle();
    let mut training = puzzle::Progress::new(1500);
    let mut rating = estimate::Estimate::default();
    for solved in [true, false, true] {
        training.score("0000H", 916, solved);
        rating.count(&estimate::Result {
            opponent: "Maia".into(),
            rating: 1500,
            deviation: 80.,
            score: f64::from(solved),
        });
    }
    card.write(puzzle::PATH, training.to_toml());
    card.write(estimate::PATH, rating.to_toml());
}

fn add_personal(card: &Card) {
    card.prefer(&Preferences {
        language: "fr".into(),
        computer: Some(("private-bridge".into(), "Private study".into())),
        ..Preferences::default()
    });
    let mut training = puzzle::Progress::new(1520);
    training.solved = 12;
    card.write(puzzle::PATH, training.to_toml());
    card.write(estimate::PATH, estimate::Estimate::default().to_toml());
    card.write(repertoire::PATH, repertoire::Progress::default().to_toml());
    card.write("config/private.toml", "never-export");
}
