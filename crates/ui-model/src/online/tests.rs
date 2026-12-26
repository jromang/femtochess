use super::*;
use crate::{Command, LichessEvent, OnlineRequest, View, view};
use femtochess_core::board::Orientation;
use femtochess_core::board::codes_from_board;
use femtochess_core::preferences::{Opponent, Preferences};
use femtochess_core::session::Settings;
use femtochess_core::shakmaty::{Board, Square};
use femtochess_lichess::board::{AiChallenge, Seek};

const EN: Language = Language::En;

const FULL: &str = r#"{"type":"gameFull","id":"g1","rated":false,"speed":"rapid","white":{"aiLevel":2},"black":{"id":"jromang","name":"jromang","rating":1700},"initialFen":"startpos","clock":{"initial":600000,"increment":5000},"state":{"type":"gameState","moves":"","wtime":600000,"btime":600000,"winc":5000,"binc":5000,"status":"started"}}"#;

fn state(moves: &str, status: &str, extra: &str) -> GameMessage {
    serde_json::from_str(&format!(
        r#"{{"type":"gameState","moves":"{moves}","wtime":590000,"btime":600000,"winc":5000,"binc":5000,"status":"{status}"{extra}}}"#
    ))
    .expect("gameState")
}

fn game(message: GameMessage) -> Event {
    Event::Game {
        id: "g1".into(),
        message,
    }
}

#[test]
fn maps_the_ends() {
    let end = |status: &str, winner: &str| {
        let extra = if winner.is_empty() {
            String::new()
        } else {
            format!(r#","winner":"{winner}""#)
        };
        let GameMessage::GameState(s) = state("", status, &extra) else {
            panic!()
        };
        game_end(&s)
    };
    assert_eq!(end("started", ""), None);
    assert_eq!(
        end("mate", "white"),
        Some(GameEnd::Checkmate {
            winner: Color::White
        })
    );
    assert_eq!(
        end("resign", "white"),
        Some(GameEnd::Resignation {
            loser: Color::Black
        })
    );
    assert_eq!(
        end("outoftime", "black"),
        Some(GameEnd::Timeout {
            loser: Color::White
        })
    );
    assert_eq!(end("outoftime", ""), Some(GameEnd::Draw));
    assert_eq!(end("draw", ""), Some(GameEnd::Draw));
    assert_eq!(end("aborted", ""), Some(GameEnd::Aborted));
    assert_eq!(
        end("timeout", "black"),
        Some(GameEnd::Abandoned {
            loser: Color::White
        })
    );
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one scenario, told from start to end"
)]
fn plays_the_lichess_ai_from_the_lobby() {
    let mut s = Session::new(Settings::default());
    let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
    let t = Duration::from_millis;
    s.on_board(
        &codes_from_board(&Board::new(), Orientation::WhiteBottom),
        t(0),
    );
    ui.on_lichess(
        &mut s,
        Event::Account(Account::SignedIn {
            user: "jromang".into(),
        }),
        t(0),
    );

    // The lobby opens the event stream; casual by default.
    let applied = ui.apply(&mut s, Command::OpenLichess, t(10));
    assert_eq!(applied.online, [Request::Listen(true)]);
    let View::Lobby(lobby) = view(&s, &ui, "Maia", t(10)) else {
        panic!("lobby")
    };
    assert_eq!(lobby.user, "jromang");
    assert_eq!(lobby.times.len(), 5);
    assert_eq!(lobby.times[2].label, "15+10");
    assert!(lobby.modes[0].selected, "casual");

    // A seek, cancelled.
    let applied = ui.apply(&mut s, Command::Seek(1), t(20));
    assert_eq!(
        applied.online,
        [Request::Seek(Seek {
            minutes: 10,
            increment: 5,
            rated: false
        })]
    );
    assert!(matches!(view(&s, &ui, "Maia", t(20)), View::Seeking(_)));
    assert_eq!(
        ui.apply(&mut s, Command::CancelSeek, t(30)).online,
        [Request::CancelSeek]
    );

    // The AI, level 2, as Black.
    ui.apply(&mut s, Command::OpenAi, t(40));
    assert!(matches!(view(&s, &ui, "Maia", t(40)), View::Ai(_)));
    assert!(
        ui.apply(&mut s, Command::AiLevel(2), t(41))
            .preferences_changed
    );
    ui.apply(&mut s, Command::AiColor(ColorChoice::Black), t(42));
    let applied = ui.apply(&mut s, Command::StartAi, t(43));
    assert_eq!(
        applied.online,
        [Request::ChallengeAi(AiChallenge {
            level: 2,
            minutes: 15,
            increment: 10,
            color: ColorWish::Black
        })]
    );
    let View::Seeking(seeking) = view(&s, &ui, "Maia", t(43)) else {
        panic!("seeking")
    };
    assert_eq!(seeking.cancel, None);

    // The game starts: White (the AI) to move, no engine of ours.
    let full: GameMessage = serde_json::from_str(FULL).expect("gameFull");
    let applied = ui.on_lichess(&mut s, game(full), t(100));
    assert!(
        applied
            .effects
            .iter()
            .all(|e| !matches!(e, Effect::Search { .. }))
    );
    assert_eq!((s.remote(), s.human()), (true, Color::Black));
    let View::Game(g) = view(&s, &ui, "Maia", t(100)) else {
        panic!("game")
    };
    assert_eq!(g.opponent.name, text::ai_short(EN, 2));
    assert_eq!(g.you.detail, "1700");
    let commands: Vec<Command> = g.actions.iter().map(|a| a.command).collect();
    assert_eq!(
        commands,
        [Command::OfferDraw, Command::Resign, Command::Abort]
    );

    // The AI's move, played on the board; ours goes to the server.
    ui.on_lichess(&mut s, game(state("e2e4", "started", "")), t(200));
    let View::EngineMove(e) = view(&s, &ui, "Maia", t(200)) else {
        panic!("the opponent's move")
    };
    assert_eq!(e.undo, None, "no takeback online");
    let mut board = Board::new();
    for (from, to) in [(Square::E2, Square::E4), (Square::C7, Square::C5)] {
        let piece = board.remove_piece_at(from).expect("pawn");
        board.set_piece_at(to, piece);
        let effects = s.on_board(&codes_from_board(&board, Orientation::WhiteBottom), t(300));
        if let Some(Effect::SendMove(m)) = effects.iter().find(|e| matches!(e, Effect::SendMove(_)))
        {
            assert_eq!(
                ui.send_move(*m),
                Some(Request::Play {
                    game: "g1".into(),
                    uci: "c7c5".into()
                })
            );
        }
    }
    assert_eq!(s.game().ply_count(), 2);

    // The opponent offers a draw; resigning takes two taps.
    ui.on_lichess(
        &mut s,
        game(state("e2e4 c7c5", "started", r#","wdraw":true"#)),
        t(400),
    );
    let View::Game(g) = view(&s, &ui, "Maia", t(400)) else {
        panic!("game")
    };
    assert_eq!(g.actions[0].label, text::accept_draw(EN));
    assert_eq!(g.actions.len(), 2, "no abort after both sides moved");
    assert!(ui.apply(&mut s, Command::Resign, t(500)).online.is_empty());
    assert_eq!(
        ui.apply(&mut s, Command::Resign, t(600)).online,
        [Request::Resign("g1".into())]
    );

    // The server ends it; the PGN tags name the players.
    let applied = ui.on_lichess(
        &mut s,
        game(state("e2e4 c7c5", "resign", r#","winner":"white""#)),
        t(700),
    );
    assert!(applied
        .effects
        .iter()
        .any(|e| matches!(e, Effect::GameFinished(f) if f.end == Some(GameEnd::Resignation { loser: Color::Black }))));
    let tags = ui.online_tags(&s).expect("tags");
    assert_eq!(
        (tags.white, tags.black.as_str(), tags.site.as_str()),
        (text::ai_name(EN, 2), "jromang", "https://lichess.org/g1")
    );
    assert_eq!(tags.event, "Casual rapid game");
    let View::Game(g) = view(&s, &ui, "Maia", t(700)) else {
        panic!("game")
    };
    assert!(g.game_over);
    let commands: Vec<Command> = g.actions.iter().map(|a| a.command).collect();
    assert_eq!(
        commands,
        [Command::Home, Command::OpenLichess, Command::OpenNewGame]
    );
}

const CHALLENGE: &str = r#"{"id":"c1","challenger":{"id":"friend","name":"Friend","rating":1600},"destUser":{"id":"jromang","name":"jromang"},"variant":{"key":"standard"},"rated":false,"speed":"rapid","timeControl":{"type":"clock","limit":600,"increment":5},"color":"white"}"#;

fn signed_in_lobby() -> (Session, Ui) {
    let mut s = Session::new(Settings::default());
    let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
    s.on_board(
        &codes_from_board(&Board::new(), Orientation::WhiteBottom),
        Duration::ZERO,
    );
    ui.on_lichess(
        &mut s,
        Event::Account(Account::SignedIn {
            user: "jromang".into(),
        }),
        Duration::ZERO,
    );
    ui.apply(&mut s, Command::OpenLichess, Duration::ZERO);
    (s, ui)
}

#[test]
fn answers_a_friends_challenge() {
    let (mut s, mut ui) = signed_in_lobby();
    let t = Duration::from_millis;
    let challenge: Challenge = serde_json::from_str(CHALLENGE).expect("challenge");
    ui.on_lichess(&mut s, Event::Challenge(challenge.clone()), t(10));
    let View::Challenge(c) = view(&s, &ui, "Maia", t(10)) else {
        panic!("challenge")
    };
    assert_eq!(
        (
            c.name.as_str(),
            c.rating.as_str(),
            c.detail.as_str(),
            c.color.as_str()
        ),
        (
            "Friend",
            "1600",
            text::online_caption(EN, false, TimeControl::fischer(10, 5)).as_str(),
            text::you_play_black(EN).as_str()
        )
    );
    // Declined: back to the lobby.
    assert_eq!(
        ui.apply(&mut s, Command::DeclineChallenge, t(20)).online,
        [Request::DeclineChallenge("c1".into())]
    );
    assert!(matches!(view(&s, &ui, "Maia", t(20)), View::Lobby(_)));
    // Another one, accepted: the game is awaited.
    ui.on_lichess(&mut s, Event::Challenge(challenge), t(30));
    assert_eq!(
        ui.apply(&mut s, Command::AcceptChallenge, t(40)).online,
        [Request::AcceptChallenge("c1".into())]
    );
    let View::Seeking(w) = view(&s, &ui, "Maia", t(40)) else {
        panic!("waiting")
    };
    assert_eq!(w.detail, "Friend · 10+5");
    // A cancelled challenge disappears.
    ui.on_lichess(&mut s, Event::ChallengeGone("c1".into()), t(50));
    assert!(ui.lichess.challenges.is_empty());
}

#[test]
fn survives_the_network_and_claims_a_win() {
    let (mut s, mut ui) = signed_in_lobby();
    let t = Duration::from_millis;
    let full: GameMessage = serde_json::from_str(FULL).expect("gameFull");
    ui.on_lichess(&mut s, game(full.clone()), t(0));
    ui.on_lichess(&mut s, game(state("e2e4", "started", "")), t(100));
    let mut board = Board::new();
    let pawn = board.remove_piece_at(Square::E2).expect("pawn");
    board.set_piece_at(Square::E4, pawn);
    s.on_board(&codes_from_board(&board, Orientation::WhiteBottom), t(200));
    assert_eq!(s.game().ply_count(), 1);

    // The connection drops and comes back: the full game sent again changes nothing.
    ui.on_lichess(&mut s, Event::Connection(false), t(300));
    let View::Game(g) = view(&s, &ui, "Maia", t(300)) else {
        panic!("game")
    };
    assert_eq!(g.detail, text::reconnecting(EN));
    let GameMessage::GameFull(mut again) = full else {
        panic!()
    };
    again.state.moves = "e2e4".into();
    let applied = ui.on_lichess(&mut s, game(GameMessage::GameFull(again)), t(400));
    assert!(
        applied
            .effects
            .iter()
            .all(|e| !matches!(e, Effect::GameFinished(_)))
    );
    assert_eq!(s.game().ply_count(), 1, "the same game goes on");
    assert!(!ui.lichess.connection_lost);

    // The opponent leaves; the win can be claimed after the delay.
    let gone = GameMessage::OpponentGone {
        gone: true,
        claim_win_in_seconds: Some(30),
    };
    ui.on_lichess(&mut s, game(gone), t(1000));
    let View::Game(g) = view(&s, &ui, "Maia", t(2000)) else {
        panic!("game")
    };
    assert!(g.actions.iter().all(|a| a.command != Command::ClaimVictory));
    let View::Game(g) = view(&s, &ui, "Maia", t(31_000)) else {
        panic!("game")
    };
    assert_eq!(g.actions[0].command, Command::ClaimVictory);
    assert_eq!(
        ui.apply(&mut s, Command::ClaimVictory, t(31_000)).online,
        [Request::ClaimVictory("g1".into())]
    );
}

#[test]
fn signs_in_to_lichess_from_the_new_game_screen() {
    let mut s = Session::new(Settings::default());
    let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 9);
    let t = Duration::ZERO;
    let account = |ui: &mut Ui, s: &mut Session, a: Account| {
        ui.on_lichess(s, LichessEvent::Account(a), t).online
    };
    account(&mut ui, &mut s, Account::SignedOut);
    ui.apply(&mut s, Command::OpenNewGame, t);
    let View::NewGame(n) = view(&s, &ui, "Maia", t) else {
        panic!("new game")
    };
    assert_eq!(n.online, "Lichess");

    // Signed out, the screen starts a sign-in at once.
    let applied = ui.apply(&mut s, Command::OpenLichess, t);
    assert_eq!(applied.online, [OnlineRequest::SignIn(EN)]);
    account(
        &mut ui,
        &mut s,
        Account::Waiting {
            qr_text: "HTTP://192.168.1.20:8645/K7QX2M".into(),
            address: "http://192.168.1.20:8645/K7QX2M".into(),
        },
    );
    let View::Lichess(l) = view(&s, &ui, "Maia", t) else {
        panic!("lichess")
    };
    let qr = l.qr.expect("a QR code");
    assert_eq!(
        qr.size, 25,
        "a version 2 code: big modules on a small screen"
    );
    assert_eq!(qr.dark.len(), 25 * 25);
    assert_eq!(l.address, text::or_open(EN, "192.168.1.20:8645/K7QX2M"));
    assert_eq!(l.action, None);
    assert!(
        ui.apply(&mut s, Command::LichessAction, t)
            .online
            .is_empty()
    );

    // Leaving while waiting cancels; back on the New game screen.
    let applied = ui.apply(&mut s, Command::CloseLichess, t);
    assert_eq!(
        applied.online,
        [OnlineRequest::CancelSignIn, OnlineRequest::Listen(false)]
    );
    assert!(matches!(view(&s, &ui, "Maia", t), View::NewGame(_)));

    // Signed in on that screen: on to the lobby.
    ui.apply(&mut s, Command::OpenLichess, t);
    let online = account(
        &mut ui,
        &mut s,
        Account::SignedIn {
            user: "Tester".into(),
        },
    );
    assert_eq!(online, [OnlineRequest::Listen(true)]);
    assert!(matches!(view(&s, &ui, "Maia", t), View::Lobby(_)));

    // The account, from the lobby: the button signs out.
    ui.apply(&mut s, Command::OpenLichessAccount, t);
    let View::Lichess(l) = view(&s, &ui, "Maia", t) else {
        panic!("lichess")
    };
    assert_eq!(
        (l.status, l.headline.as_str()),
        (text::signed_in(EN), "Tester")
    );
    assert_eq!(
        ui.apply(&mut s, Command::LichessAction, t).online,
        [OnlineRequest::SignOut]
    );
    assert_eq!(
        ui.apply(&mut s, Command::CloseLichess, t).online,
        [OnlineRequest::Listen(false)]
    );
}
