use super::*;
use crate::{Command, Found, Language, TreeNews, View, view};
use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::preferences::{Opponent, Preferences};
use femtochess_core::session::{Effect, FinishedGame, Settings};
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{Chess, Color, Move, Position};
use femtochess_engines::{Analysis, Line, Score};
use femtochess_test_support::position;

const T: Duration = Duration::from_secs(1);

const EN: Language = Language::En;

/// The mock-up's position: the Ruy Lopez, White to play its fifth move.
const RUY: &str = "r1bqkb1r/1ppp1ppp/p1n2n2/4p3/B3P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 2 5";

/// What Maia expects in the position at `ply`.
fn policy(ui: &mut Ui, ply: usize, position: &Chess, moves: Vec<(Move, f32)>) {
    ui.tutor.hear(News {
        ply,
        position: position.clone(),
        heard: Heard::Policy(moves),
    });
}

fn uci(position: &Chess, text: &str) -> Move {
    text.parse::<UciMove>()
        .expect("uci")
        .to_move(position)
        .expect("legal")
}

/// A line from `position`: its score for the side to move, its moves.
fn line(position: &Chess, cp: i32, moves: &[&str]) -> Line {
    let mut p = position.clone();
    let moves = moves
        .iter()
        .map(|m| {
            let m = uci(&p, m);
            p.play_unchecked(m);
            m
        })
        .collect();
    Line {
        score: Some(Score::Centipawns(cp)),
        moves,
    }
}

fn analysis(depth: u32, lines: Vec<Line>) -> Analysis {
    Analysis { depth, lines }
}

/// A game from `fen` against Maia, the player White, the tutor at `level`; Gaia's network on the
/// card (the strong opponent offered).
fn game(fen: &str, level: TutorLevel) -> (Session, Ui) {
    let start = position(fen);
    let mut s = Session::new(Settings::default());
    s.on_board(
        &codes_from_board(start.board(), Orientation::WhiteBottom),
        Duration::ZERO,
    );
    s.new_game_from(start, Orientation::WhiteBottom, Duration::ZERO);
    let prefs = Preferences {
        tutor: level,
        ..Preferences::default()
    };
    let ui = Ui::new(prefs, vec![Opponent::HumanLike, Opponent::Strong], 1);
    (s, ui)
}

/// The player plays `text` on the board: the effects, and the tutor follows.
fn play(s: &mut Session, ui: &mut Ui, text: &str, now: Duration) -> Vec<Effect> {
    let mut after = s.game().current().clone();
    after.play_unchecked(uci(&after, text));
    let effects = s.on_board(
        &codes_from_board(after.board(), Orientation::WhiteBottom),
        now,
    );
    ui.tutor_follow(s, now);
    effects
}

/// The judge's three lines of the Ruy Lopez at depth 12, and its first sight at depth 5.
fn judged_ruy(ui: &mut Ui, ruy: &Chess) {
    let shallow = analysis(
        5,
        vec![
            line(ruy, 40, &["e1g1"]),
            line(ruy, 35, &["f3e5"]),
            line(ruy, 20, &["b1c3"]),
        ],
    );
    ui.tutor.hear(News {
        ply: 0,
        position: ruy.clone(),
        heard: Heard::Lines(Lines::Many, shallow),
    });
    let deep = analysis(
        12,
        vec![
            line(ruy, 30, &["e1g1", "f8e7", "f1e1"]),
            line(ruy, 20, &["b1c3", "f8b4"]),
            line(ruy, -140, &["a4c6", "d7c6", "f3e5"]),
        ],
    );
    ui.tutor.hear(News {
        ply: 0,
        position: ruy.clone(),
        heard: Heard::Lines(Lines::Many, deep),
    });
}

/// "20% of players at 1500 play it".
fn players(percent: f64, places: usize, rating: &str) -> String {
    text::tutor_players(EN, &text::percent_of(EN, percent, places), rating)
}

/// The tutor's screen, if it shows.
fn tutor_screen(s: &Session, ui: &Ui) -> Option<TutorView> {
    match view(s, ui, "Maia 1500", T) {
        View::Tutor(v) => Some(v),
        _ => None,
    }
}

/// The engines the tutor uses, by what the device has: both (the PC and the CoreP4X, whose Maia
/// is in int8, #155), Maia only (a device where Gaia does not fit beside it, or no Gaia on the
/// card), Gaia only (no Maia's weights), and a computer of the network paired; the engine
/// watching in Observe.
#[test]
fn the_engines_the_tutor_uses() {
    let both = |plays| Have {
        plays,
        maia: true,
        gaia: true,
        computer: false,
        together: true,
        watching: false,
    };
    let of = |have: Have| {
        let s = sources(have);
        (s.judge, s.share)
    };
    // The PC and the CoreP4X: the whole tutor. Against Maia, Gaia's verdict beside it and Maia's
    // share; against Gaia or a vintage machine, Gaia's verdict and a Maia of the tutor's own.
    assert_eq!(
        of(both(Opponent::HumanLike)),
        (Judge::Beside, ShareFrom::Opponent)
    );
    assert_eq!(
        of(both(Opponent::Strong)),
        (Judge::Opponent, ShareFrom::Beside)
    );
    assert_eq!(
        of(both(Opponent::Vintage)),
        (Judge::Beside, ShareFrom::Beside)
    );
    // A device where Maia and Gaia do not fit together (the CoreP4X while Maia was in f32; other
    // boards may be so): against Maia, its share but no verdict; against Gaia, a vintage machine
    // or the provisional engine, Gaia's verdict, the share from the tree.
    let apart = |plays| Have {
        together: false,
        ..both(plays)
    };
    assert_eq!(
        of(apart(Opponent::HumanLike)),
        (Judge::Missing(Missing::Room), ShareFrom::Opponent)
    );
    assert_eq!(
        of(apart(Opponent::Strong)),
        (Judge::Opponent, ShareFrom::Tree)
    );
    assert_eq!(
        of(apart(Opponent::Vintage)),
        (Judge::Beside, ShareFrom::Tree)
    );
    // A computer of the network paired there: its verdict against Maia.
    let paired = |plays| Have {
        computer: true,
        ..apart(plays)
    };
    assert_eq!(
        of(paired(Opponent::HumanLike)),
        (Judge::Computer, ShareFrom::Opponent)
    );
    assert_eq!(
        of(paired(Opponent::Strong)),
        (Judge::Opponent, ShareFrom::Tree)
    );
    // Together, a computer paired: Gaia's place is the computer's, beside Maia.
    assert_eq!(
        of(Have {
            computer: true,
            ..both(Opponent::HumanLike)
        }),
        (Judge::Beside, ShareFrom::Opponent)
    );
    // Gaia only (no Maia's weights: the provisional engine plays the human-like opponent).
    let gaia_only = |plays| Have {
        maia: false,
        ..both(plays)
    };
    assert_eq!(
        of(gaia_only(Opponent::HumanLike)),
        (Judge::Beside, ShareFrom::Tree)
    );
    // Maia only (no Gaia's network, no computer): no verdict anywhere.
    let maia_only = |plays| Have {
        gaia: false,
        ..both(plays)
    };
    assert_eq!(
        of(maia_only(Opponent::HumanLike)),
        (Judge::Missing(Missing::Gaia), ShareFrom::Opponent)
    );
    assert_eq!(
        of(maia_only(Opponent::Vintage)),
        (Judge::Missing(Missing::Gaia), ShareFrom::Beside)
    );
    // Observe: the engine watching judges, Maia beside it; where they do not fit together, Maia
    // goes for it (the tree's share).
    let observe = Have {
        watching: true,
        ..both(Opponent::HumanLike)
    };
    assert_eq!(of(observe), (Judge::Watching, ShareFrom::Opponent));
    let observe_apart = Have {
        together: false,
        ..observe
    };
    assert_eq!(of(observe_apart), (Judge::Watching, ShareFrom::Tree));
}

/// A blunder outside the judge's lines: waiting for the score after it, which the opponent's
/// search gives; then the tutor's screen (mock-up "Tutor"), and Take back: the move taken back,
/// the board to set back, the screen gone.
#[test]
fn a_blunder_then_take_back() {
    let (mut s, mut ui) = game(RUY, TutorLevel::Mistakes);
    let ruy = s.game().current().clone();
    // The judge works on the player's position while they think; Maia its policy.
    ui.tutor_follow(&s, T);
    let work = ui.tutor_work(&s);
    assert!(matches!(
        work.judge,
        Some(JudgeWork::Lines {
            ply: 0,
            lines: 3,
            infinite: false,
            depth: 14,
            ..
        })
    ));
    assert_eq!(
        work.share.as_ref().map(|w| (w.ply, w.ratings)),
        Some((0, (1500, 1500)))
    );
    judged_ruy(&mut ui, &ruy);
    let nxe5 = uci(&ruy, "f3e5");
    policy(
        &mut ui,
        0,
        &ruy,
        vec![(uci(&ruy, "e1g1"), 0.5), (nxe5, 0.06)],
    );
    let effects = play(&mut s, &mut ui, "f3e5", T);
    assert!(effects.iter().any(|e| matches!(e, Effect::Search { .. })));
    assert!(
        tutor_screen(&s, &ui).is_none(),
        "waiting for the score after it"
    );
    assert!(ui.tutor_verdict(0).is_none());
    // While the opponent searches, the tutor asks the judge for nothing but that score (the
    // opponent is not the judge: Gaia beside it on the PC).
    assert!(matches!(
        ui.tutor_work(&s).judge,
        Some(JudgeWork::After {
            ply: 1,
            depth: 10,
            ..
        })
    ));
    // Its score: Black's knight takes back, +2.6 for Black at depth 12.
    let after = s.game().current().clone();
    let reply = analysis(12, vec![line(&after, 260, &["c6e5", "d2d4"])]);
    ui.tutor.hear(News {
        ply: 1,
        position: after.clone(),
        heard: Heard::Lines(Lines::One, reply),
    });
    ui.tutor_follow(&s, T);
    let verdict = ui.tutor_verdict(0).expect("a verdict");
    assert_eq!(verdict.mark, Some(Mark::Blunder));
    let screen = tutor_screen(&s, &ui).expect("the tutor's screen");
    assert_eq!(
        (
            screen.mark.as_str(),
            screen.name,
            screen.eval.as_str(),
            screen.san.as_str(),
            screen.reason,
            screen.line,
            screen.players,
        ),
        (
            "??",
            text::tutor_mark(EN, Mark::Blunder),
            "+0.3 → \u{2212}2.6",
            "♘xe5",
            text::tutor_reason(EN, Reason::LosesPiece),
            text::tutor_threat(EN, "…♞xe5"),
            text::tutor_players(EN, &text::percent(EN, 6.0), "1500"),
        )
    );
    assert!(screen.threat);
    let actions: Vec<_> = screen.actions.iter().map(|a| a.command).collect();
    assert_eq!(actions, [Command::Undo, Command::KeepMove]);
    // The voice: its mark, the threat, the better move.
    let said = ui.tutor.take_said();
    assert_eq!(said.len(), 1);
    assert_eq!(said[0].mark, Mark::Blunder);
    assert_eq!(
        said[0].threat.as_ref().map(|t| t.1),
        Some(uci(&after, "c6e5"))
    );
    assert_eq!(
        said[0].better.as_ref().map(|b| b.1),
        Some(uci(&ruy, "e1g1"))
    );
    // Take back: the session's takeback; the board must be set back.
    ui.apply(&mut s, Command::Undo, T);
    ui.tutor_follow(&s, T);
    assert_eq!(s.game().ply_count(), 0);
    assert!(matches!(view(&s, &ui, "Maia 1500", T), View::FixBoard(_)));
    assert!(ui.tutor_verdict(0).is_none(), "forgotten with the move");
}

/// A mistake among the judge's lines: its verdict at once, the screen; Keep it, and the game
/// goes on; the saved game has its mark, its comment and the better line.
#[test]
fn a_mistake_then_keep_it() {
    let (mut s, mut ui) = game(RUY, TutorLevel::Mistakes);
    let ruy = s.game().current().clone();
    judged_ruy(&mut ui, &ruy);
    play(&mut s, &mut ui, "a4c6", T);
    let verdict = ui.tutor_verdict(0).expect("at once");
    assert_eq!(verdict.mark, Some(Mark::Mistake));
    let screen = tutor_screen(&s, &ui).expect("the tutor's screen");
    assert_eq!(
        (screen.mark.as_str(), screen.eval.as_str(), screen.line),
        ("?", "+0.3 → \u{2212}1.4", text::tutor_threat(EN, "…dxc6"))
    );
    ui.apply(&mut s, Command::KeepMove, T);
    assert!(tutor_screen(&s, &ui).is_none());
    assert!(matches!(view(&s, &ui, "Maia 1500", T), View::Game(_)));
    assert_eq!(s.game().ply_count(), 1, "the move kept");
    // The saved game.
    let finished = FinishedGame {
        aids: femtochess_core::session::Aids::default(),
        recorded: false,
        switches: Vec::new(),
        id: s.game_id(),
        game: s.game().clone(),
        human: Color::White,
        end: None,
        online: false,
        two_players: false,
    };
    let annotations = ui.tutor_annotations(&finished);
    assert_eq!(annotations.len(), 1);
    let annotation = annotations[0].clone().expect("annotated");
    assert_eq!(annotation.nag, Some(2));
    assert_eq!(
        annotation.comment.as_deref(),
        Some(
            format!(
                "+0.3 → \u{2212}1.4. {}.",
                text::tutor_pgn_better(EN, "O-O", "+0.3")
            )
            .as_str()
        )
    );
    assert_eq!(
        annotation.variation.len(),
        3,
        "the better line: O-O Be7 Re1"
    );
}

/// The players' level: after the move, in the game's news, the share of players of the player's
/// rating who play it; the opening tree would go first, Maia's policy here.
#[test]
fn the_players_share_in_the_news() {
    let (mut s, mut ui) = game(RUY, TutorLevel::Players);
    let ruy = s.game().current().clone();
    judged_ruy(&mut ui, &ruy);
    policy(
        &mut ui,
        0,
        &ruy,
        vec![(uci(&ruy, "e1g1"), 0.42), (uci(&ruy, "b1c3"), 0.2)],
    );
    play(&mut s, &mut ui, "b1c3", T);
    assert_eq!(ui.tutor_verdict(0).map(|v| v.mark), Some(None));
    assert_eq!(ui.notice(T), Some(players(20.0, 0, "1500").as_str()));
    assert!(tutor_screen(&s, &ui).is_none(), "a good move stops nothing");
}

/// Never online, nor while a phone app uses the board, nor while Gaia shows its own view (the
/// analysis mode): the judge is asked for nothing, no move is judged.
#[test]
fn never_online_nor_with_the_phone_app_nor_in_analysis() {
    // Online.
    let mut s = Session::new(Settings::default());
    s.on_board(
        &codes_from_board(
            &femtochess_core::shakmaty::Board::new(),
            Orientation::WhiteBottom,
        ),
        Duration::ZERO,
    );
    s.start_remote(
        Chess::default(),
        &[],
        Color::White,
        femtochess_core::clock::TimeControl::fischer(15, 10),
        Duration::ZERO,
    );
    let prefs = Preferences {
        tutor: TutorLevel::Players,
        ..Preferences::default()
    };
    let mut ui = Ui::new(
        prefs.clone(),
        vec![Opponent::HumanLike, Opponent::Strong],
        1,
    );
    assert!(!ui.tutor_on(&s));
    assert_eq!(ui.tutor_work(&s), TutorWork::default());
    ui.tutor.hear(News {
        ply: 0,
        position: Chess::default().clone(),
        heard: Heard::Lines(
            Lines::Many,
            analysis(12, vec![line(&Chess::default(), 30, &["d2d4"])]),
        ),
    });
    play(&mut s, &mut ui, "f2f3", T);
    assert!(ui.tutor_verdict(0).is_none());
    assert!(!ui.tutor_hears_opponent(&s));

    // A phone app on the board.
    let (mut s, mut ui) = game(RUY, TutorLevel::Players);
    ui.phone_connected(&mut s, T);
    assert!(!ui.tutor_on(&s));
    assert_eq!(ui.tutor_work(&s), TutorWork::default());
    ui.phone_disconnected(&mut s, T);
    assert!(ui.tutor_on(&s));

    // The analysis mode.
    let (mut s, mut ui) = game(RUY, TutorLevel::Players);
    s.set_mode(Mode::Analysis, T);
    assert!(!ui.tutor_on(&s));
    let ruy = s.game().current().clone();
    judged_ruy(&mut ui, &ruy);
    play(&mut s, &mut ui, "a4c6", T);
    assert!(ui.tutor_verdict(0).is_none());
}

/// Off by default: nothing asked, nothing judged.
#[test]
fn off_by_default() {
    let (mut s, mut ui) = game(RUY, TutorLevel::Off);
    assert_eq!(Preferences::default().tutor, TutorLevel::Off);
    assert_eq!(ui.tutor_work(&s), TutorWork::default());
    let ruy = s.game().current().clone();
    judged_ruy(&mut ui, &ruy);
    play(&mut s, &mut ui, "a4c6", T);
    assert!(ui.tutor_verdict(0).is_none());
    assert!(tutor_screen(&s, &ui).is_none());
}

/// The settings: the tutor's row, its page of levels (the one in use said, the others what they
/// do), a level chosen; what the device lacks said on the row.
#[test]
fn the_tutors_settings() {
    let mut s = Session::new(Settings::default());
    let mut ui = Ui::new(
        Preferences::default(),
        vec![Opponent::HumanLike, Opponent::Strong],
        1,
    );
    ui.apply(&mut s, Command::OpenSettings, T);
    let row = |ui: &Ui, s: &Session| {
        let View::Settings(list) = view(s, ui, "Maia", T) else {
            panic!("the settings")
        };
        list.rows
            .into_iter()
            .find(|r| r.command == Command::OpenTutor)
            .map(|r| r.value)
            .expect("the tutor's row")
    };
    let level = |level| text::tutor_level(EN, level);
    assert_eq!(row(&ui, &s), level(TutorLevel::Off));
    ui.apply(&mut s, Command::OpenTutor, T);
    let View::Settings(page) = view(&s, &ui, "Maia", T) else {
        panic!("its page")
    };
    let rows: Vec<_> = page
        .rows
        .iter()
        .map(|r| (r.command, r.value.clone()))
        .collect();
    assert_eq!(page.title, text::tutor(EN));
    assert_eq!(
        rows,
        TutorLevel::ALL.map(|level| {
            let value = match level {
                TutorLevel::Off => text::tutor_in_use(EN),
                _ => text::tutor_about(EN, level),
            };
            (Command::SetTutor(level), value)
        })
    );
    let applied = ui.apply(&mut s, page.rows[1].command, T);
    assert!(applied.preferences_changed);
    assert_eq!(ui.preferences().tutor, TutorLevel::Mistakes);
    // Back on the list, the level in use; Maia and Gaia together (the PC, the CoreP4X): nothing
    // missing said on the row.
    assert_eq!(row(&ui, &s), level(TutorLevel::Mistakes));
    // A device where Gaia does not fit beside Maia: no verdict against Maia, said on the row.
    let mut apart = crate::device::everything();
    apart.maia_and_gaia = false;
    ui.set_capabilities(apart);
    let lacking = |chosen, why| {
        let why = text::tutor_row_missing(EN, Some(why));
        format!("{} · {why}", level(chosen))
    };
    assert_eq!(row(&ui, &s), lacking(TutorLevel::Mistakes, Missing::Room));
    // Without Gaia's network: none at all.
    let mut ui = Ui::new(
        Preferences {
            tutor: TutorLevel::Players,
            ..Preferences::default()
        },
        vec![Opponent::HumanLike],
        1,
    );
    ui.apply(&mut s, Command::OpenSettings, T);
    assert_eq!(row(&ui, &s), lacking(TutorLevel::Players, Missing::Gaia));
}

#[test]
fn extended_dos_keeps_the_opening_tree_when_neural_analysis_does_not_fit() {
    let mut checked = Vec::new();
    for program in &femtochess_core::vintage::PROGRAMS {
        if program.processor == Some("i386") {
            check_dos_tutor(program.set);
            checked.push(program.set);
        }
    }
    assert!(checked.contains(&"rebel12"));
}

fn check_dos_tutor(set: &str) {
    let session = Session::new(Settings::default());
    let mut ui = Ui::new(
        Preferences {
            opponent: Opponent::Vintage,
            vintage: set.into(),
            tutor: TutorLevel::Players,
            ..Preferences::default()
        },
        vec![Opponent::Vintage, Opponent::Strong],
        1,
    );
    let mut board = crate::device::everything();
    board.engine_memory = 24 * 1024 * 1024;
    ui.set_capabilities(board);
    let sources = ui.tutor_sources(&session);
    assert_eq!(sources.judge, Judge::Missing(Missing::Room));
    assert_eq!(sources.share, ShareFrom::Tree);
    ui.set_capabilities(crate::device::everything());
    assert_eq!(ui.tutor_sources(&session).judge, Judge::Beside);
}

/// Observe: two players on the board, both judged from the analysis of the engine watching, the
/// position after each move the next one's.
#[test]
fn observe_judges_both_sides() {
    let (mut s, mut ui) = game(RUY, TutorLevel::Mistakes);
    s.set_mode(Mode::Observe, T);
    assert!(ui.tutor_on(&s));
    assert_eq!(
        ui.tutor_work(&s).judge,
        None,
        "the engine watching analyses already"
    );
    let ruy = s.game().current().clone();
    judged_ruy(&mut ui, &ruy);
    play(&mut s, &mut ui, "f3e5", T);
    // The analysis of the next position, Black to move: its score is the move's.
    let after = s.game().current().clone();
    let id = s.analysis_id().expect("an analysis");
    ui.on_analysis(
        &s,
        id,
        analysis(
            12,
            vec![
                line(&after, 260, &["c6e5", "d2d4"]),
                line(&after, 40, &["d7d6"]),
                line(&after, 20, &["f8e7"]),
            ],
        ),
    );
    ui.tutor_follow(&s, T);
    assert_eq!(
        ui.tutor_verdict(0).and_then(|v| v.mark),
        Some(Mark::Blunder)
    );
    // Black's own move judged too: among the lines, the best.
    play(&mut s, &mut ui, "c6e5", T);
    assert_eq!(ui.tutor_verdict(1).map(|v| v.mark), Some(None));
}

/// The opening tree first: while it knows the position with enough games of the player's band,
/// its share, by the band; Maia's policy is not asked for there.
#[test]
fn the_opening_tree_goes_first() {
    use femtochess_otree::{Builder, Tree};
    let start = Chess::default();
    let mut builder = Builder::new(4, 1000);
    for (text, games) in [("e2e4", 30), ("d2d4", 10)] {
        for _ in 0..games {
            builder.add_game(&[uci(&start, text)], 1500, 1500, None);
        }
    }
    let mut file = Vec::new();
    builder.write(&mut file, 1, "tests").expect("written");
    let mut tree = Tree::open(std::io::Cursor::new(file)).expect("a tree");
    let (mut s, mut ui) = game(
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
        TutorLevel::Players,
    );
    ui.found(Found::Tree(tree.header().clone()));
    let request = ui.tutor_follow(&s, T).expect("the position to read");
    assert_eq!(ui.tutor_follow(&s, T), None, "asked once");
    let moves = tree.moves(&request.position).expect("read");
    ui.on_tree(&s, TreeNews { request, moves }, T);
    policy(
        &mut ui,
        0,
        &start,
        vec![(uci(&start, "d2d4"), 0.4), (uci(&start, "g2g4"), 0.02)],
    );
    play(&mut s, &mut ui, "d2d4", T);
    let share = ui.tutor_share(0).expect("the tree's share");
    assert_eq!((share.share, share.rating.as_str()), (0.25, "1400–1599"));
    // The news on one line, at the player's own rating; the band on the tutor's screen.
    assert_eq!(ui.notice(T), Some(players(25.0, 0, "1500").as_str()));
    assert_eq!(players_text(EN, share), players(25.0, 0, "1400–1599"));
    // A move played before the card's answer waits for it.
    let (mut s, mut ui) = game(
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
        TutorLevel::Players,
    );
    ui.found(Found::Tree(tree.header().clone()));
    let request = ui.tutor_follow(&s, T).expect("the position to read");
    play(&mut s, &mut ui, "d2d4", T);
    assert!(ui.tutor.moved(0).is_none());
    let moves = tree.moves(&request.position).expect("read");
    ui.on_tree(&s, TreeNews { request, moves }, T);
    assert_eq!(ui.tutor_share(0).map(|share| share.share), Some(0.25));
    // A move the tree leaves out: Maia's share.
    let (mut s, mut ui) = game(
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
        TutorLevel::Players,
    );
    let mut builder = Builder::new(4, 1000);
    for _ in 0..30 {
        builder.add_game(&[uci(&start, "e2e4")], 1500, 1500, None);
    }
    let mut file = Vec::new();
    builder.write(&mut file, 1, "tests").expect("written");
    let mut tree = Tree::open(std::io::Cursor::new(file)).expect("a tree");
    ui.found(Found::Tree(tree.header().clone()));
    let request = ui.tutor_follow(&s, T).expect("the position to read");
    assert_eq!(ui.tutor_follow(&s, T), None, "asked once");
    let moves = tree.moves(&request.position).expect("read");
    ui.on_tree(&s, TreeNews { request, moves }, T);
    policy(
        &mut ui,
        0,
        &start,
        vec![(uci(&start, "e2e4"), 0.4), (uci(&start, "g2g4"), 0.004)],
    );
    play(&mut s, &mut ui, "g2g4", T);
    assert_eq!(ui.notice(T), Some(players(0.4, 1, "1500").as_str()));
    let few = PlayersShare {
        share: 0.0003,
        rating: "1500".into(),
        near: 1500,
        maia: true,
    };
    assert_eq!(
        players_news(EN, &few),
        text::tutor_players(EN, &format!("<{}", text::percent_of(EN, 0.1, 1)), "1500")
    );
    assert_eq!(
        players_news(Language::Fr, &few),
        text::tutor_players(Language::Fr, "<0,1\u{a0}%", "1500")
    );
}
