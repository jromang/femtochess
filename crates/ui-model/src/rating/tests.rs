use super::*;
use crate::{Account, Found, LichessEvent, View, view};
use femtochess_core::clock::{Cadence, TimeControl};
use femtochess_core::estimate::Uncounted;
use femtochess_core::game::{Game, GameEnd};
use femtochess_core::session::{Aids, Effect, Settings};
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{Color, Position};
use std::time::Duration;

const T: Duration = Duration::from_secs(1);
const EN: Language = Language::En;

fn ui(prefs: Preferences) -> Ui {
    let available = vec![Opponent::HumanLike, Opponent::Strong, Opponent::Vintage];
    let mut ui = Ui::new(prefs, available, 1);
    ui.found(Found::Maia(true));
    ui
}

/// A game over, that `winner` won, the player White.
fn over(id: u64, winner: Color) -> FinishedGame {
    let mut game = Game::new();
    for _ in 0..12 {
        let m = game.current().legal_moves()[0];
        game.play(m);
    }
    FinishedGame {
        id,
        game,
        human: Color::White,
        switches: Vec::new(),
        aids: Aids::default(),
        recorded: false,
        end: Some(GameEnd::Resignation { loser: !winner }),
        online: false,
        two_players: false,
    }
}

fn page(s: &Session, ui: &Ui) -> RatingView {
    let View::Rating(v) = view(s, ui, "Maia 1500", T) else {
        panic!("the rating's page")
    };
    v
}

fn new_game(s: &Session, ui: &Ui) -> crate::NewGameView {
    let View::NewGame(v) = view(s, ui, "Maia 1500", T) else {
        panic!("New game")
    };
    v
}

#[test]
fn games_against_maia_move_it() {
    let s = Session::new(Settings::default());
    let mut ui = ui(Preferences::default());
    assert_eq!(ui.rating_row(), text::rating_none(EN));
    assert!(ui.game_over(&s, &over(1, Color::White)));
    let first = ui.estimate().elo().expect("a rating");
    assert!(first > 1600, "{first}");
    assert_eq!(ui.rating_row(), format!("{first}?"));
    // Too doubtful for the rest: Maia's level stands in.
    assert_eq!(ui.player_rating().source, RatingSource::Maia);
    // The same game over again, taken back since: its first end no longer counts.
    let mut again = over(1, Color::White);
    again.aids.taken_back = true;
    assert!(ui.game_over(&s, &again));
    assert_eq!(ui.estimate().games, 0);
    // Not Gaia's, nor an online one's, nor an unfinished one.
    let mut online = over(2, Color::White);
    online.online = true;
    let mut left = over(3, Color::White);
    left.end = None;
    for game in [online, left] {
        assert!(!ui.game_over(&s, &game));
    }
    ui.prefs.opponent = Opponent::Strong;
    assert!(!ui.game_over(&s, &over(4, Color::White)));
    assert_eq!(ui.estimate().games, 0);
}

#[test]
fn a_guests_games_do_not_count() {
    let mut s = Session::new(Settings::default());
    let mut ui = ui(Preferences::default());
    ui.apply(&mut s, Command::ToggleGuest, T);
    assert!(!ui.game_over(&s, &over(1, Color::Black)));
    assert_eq!(ui.signed(1), (GUEST, None));
    // It was the player after all, then not.
    let applied = ui.apply(&mut s, Command::WhoPlayed(false), T);
    assert!(applied.estimate_changed && applied.save_again);
    assert_eq!(ui.estimate().games, 1);
    assert_eq!(ui.signed(1), (PLAYER, None));
    assert_eq!(ui.signed(2).0, GUEST, "the next one");
    let applied = ui.apply(&mut s, Command::WhoPlayed(true), T);
    assert!(applied.estimate_changed);
    assert_eq!(ui.estimate().games, 0);
    assert!(!ui.apply(&mut s, Command::WhoPlayed(true), T).save_again);
    // A game with a hint does not count, whoever played it.
    ui.apply(&mut s, Command::ToggleGuest, T);
    let mut hinted = over(2, Color::White);
    hinted.aids.hint = true;
    ui.game_over(&s, &hinted);
    assert!(!ui.apply(&mut s, Command::WhoPlayed(false), T).save_again);
    assert_eq!(ui.estimate().games, 0);
}

/// A vintage program the catalogue rates counts, unless it was hurried.
#[test]
fn games_against_the_vintage_machines() {
    let s = Session::new(Settings::default());
    let program = femtochess_core::vintage::PROGRAMS
        .iter()
        .find(|p| p.elo.is_some())
        .expect("one with a rating");
    let mut ui = ui(Preferences {
        opponent: Opponent::Vintage,
        vintage: program.set.into(),
        ..Preferences::default()
    });
    ui.found(Found::Vintages(vec![program.set.to_string()]));
    let mut hurried = over(1, Color::White);
    hurried.aids.moved_now = true;
    assert!(!ui.game_over(&s, &hurried));
    assert!(ui.game_over(&s, &over(2, Color::White)));
    assert!(ui.estimate().elo() > program.elo.map(u32::from));
    ui.prefs.vintage = "turochamp".into();
    assert!(!ui.game_over(&s, &over(3, Color::White)), "no rating");
}

/// The end of a game on the board: the rating before and after, then who played.
#[test]
fn the_end_of_a_game_tells_it() {
    let mut s = Session::new(Settings::default());
    let mut ui = ui(Preferences::default());
    ui.prefs.color = femtochess_core::preferences::ColorChoice::White;
    ui.apply(&mut s, Command::OpenNewGame, T);
    ui.apply(&mut s, Command::Start, T);
    let start = femtochess_core::board::codes_from_board(
        &femtochess_core::shakmaty::Board::new(),
        femtochess_core::board::Orientation::WhiteBottom,
    );
    s.on_board(&start, T);
    let moves = [
        "e2e4", "e7e5", "f1c4", "b8c6", "d1h5", "a7a6", "a2a3", "a6a5", "b2b3", "a5a4", "h5f7",
    ];
    let mut ended = None;
    let mut effects = Vec::new();
    for (i, uci) in moves.iter().enumerate() {
        let uci: UciMove = uci.parse().expect("a move");
        let m = uci.to_move(s.game().current()).expect("legal");
        if i % 2 == 1 {
            let id = effects
                .iter()
                .find_map(|e| match e {
                    Effect::Search { id, .. } => Some(*id),
                    _ => None,
                })
                .expect("a search");
            s.on_engine_move(id, m, T);
        }
        let mut after = s.game().current().clone();
        after.play_unchecked(m);
        let codes = femtochess_core::board::codes_from_board(
            after.board(),
            femtochess_core::board::Orientation::WhiteBottom,
        );
        let at = Duration::from_secs(10 * (i as u64 + 1));
        effects = s.on_board(&codes, at);
        effects.extend(s.on_tick(at + Duration::from_secs(3)));
        for effect in &effects {
            if let Effect::GameFinished(finished) = effect {
                ended = Some(finished.clone());
            }
        }
    }
    let ended = ended.expect("checkmate");
    assert!(ui.game_over(&s, &ended));
    let shown = |s: &Session, ui: &Ui| {
        let View::Game(g) = view(s, ui, "Maia 1500", Duration::from_secs(200)) else {
            panic!("the game")
        };
        g
    };
    let g = shown(&s, &ui);
    let told = g.rating.expect("told");
    assert!(told.counted && told.open);
    assert_eq!(told.text, ui.rating_row());
    ui.apply(&mut s, Command::AskWho, T);
    assert!(shown(&s, &ui).who.is_some());
    ui.apply(&mut s, Command::WhoPlayed(true), T);
    let g = shown(&s, &ui);
    assert_eq!(g.who, None);
    assert_eq!(g.you.name, text::guest(EN));
    assert_eq!(
        g.rating.expect("told").text,
        text::not_counted(EN, Uncounted::Guest)
    );
}

#[test]
fn maia_follows_the_player() {
    let mut s = Session::new(Settings::default());
    let mut ui = ui(Preferences::default());
    ui.apply(&mut s, Command::OpenRating, T);
    ui.apply(&mut s, Command::MaiaFollows(true), T);
    ui.apply(&mut s, Command::CloseSettings, T);
    ui.apply(&mut s, Command::CloseSettings, T);
    // No rating yet: Maia as it was set.
    ui.apply(&mut s, Command::OpenNewGame, T);
    assert_eq!(new_game(&s, &ui).elo, "1500");
    assert_eq!(new_game(&s, &ui).player, "");
    ui.apply(&mut s, Command::CloseNewGame, T);
    ui.game_over(&s, &over(1, Color::White));
    let elo = ui.estimate().elo().expect("a rating");
    let level = (elo + 50) / 100 * 100;
    ui.apply(&mut s, Command::OpenNewGame, T);
    assert_eq!(new_game(&s, &ui).elo, level.to_string());
    assert_eq!(new_game(&s, &ui).player, text::your_level(EN));
    // − and +: how far from it, within bounds.
    for _ in 0..3 {
        ui.apply(&mut s, Command::Weaker, T);
    }
    let v = new_game(&s, &ui);
    assert_eq!(v.player, text::you_rated(EN, "−200"));
    assert!(v.elo.parse::<u32>().expect("a number") < level);
    ui.apply(&mut s, Command::Start, T);
    assert_eq!(ui.preferences().maia_follows, Some(-200));
    assert_eq!(ui.preferences().elo.to_string(), v.elo);
    assert!(!ui.follow_level(&s), "as New game showed it");
    // For a guest, as it was.
    ui.apply(&mut s, Command::ToggleGuest, T);
    assert_eq!(ui.next_level(), ui.preferences().elo);
}

#[test]
fn its_page() {
    let mut s = Session::new(Settings::default());
    let mut ui = ui(Preferences::default());
    ui.apply(&mut s, Command::OpenRating, T);
    let v = page(&s, &ui);
    assert_eq!((v.headline.as_str(), v.start_over.as_str()), ("–", ""));
    for (id, winner) in [(1, Color::White), (2, Color::Black)] {
        ui.game_over(&s, &over(id, winner));
    }
    let v = page(&s, &ui);
    assert_eq!(v.headline, ui.rating_row());
    assert_eq!(v.detail, text::rating_settling(EN, 2));
    assert_eq!(v.games.len(), 2);
    assert_eq!(
        (v.games[0].0.as_str(), &v.games[0].1),
        ("Maia 1500", &text::result_lost(EN))
    );
    assert!(v.games[0].2.starts_with('−') && v.games[1].2.starts_with('+'));
    // By hand, the games still count underneath.
    assert!(
        ui.apply(&mut s, Command::RatingByHand(true), T)
            .preferences_changed
    );
    assert!(page(&s, &ui).by_hand);
    let games = ui.estimate().elo().expect("a rating");
    assert!(page(&s, &ui).detail.contains(&games.to_string()));
    // Start over, asked for twice; another touch forgets the first.
    ui.apply(&mut s, Command::StartRatingOver, T);
    ui.apply(&mut s, Command::RatingByHand(false), T);
    assert!(
        !ui.apply(&mut s, Command::StartRatingOver, T)
            .estimate_changed
    );
    assert_eq!(page(&s, &ui).start_over, text::rating_sure(EN));
    assert!(
        ui.apply(&mut s, Command::StartRatingOver, T)
            .estimate_changed
    );
    assert_eq!(ui.estimate(), &Estimate::default());
}

#[test]
fn lichess_pools_by_time_control() {
    let game = |m, i| Cadence::Game(TimeControl::fischer(m, i));
    assert_eq!(lichess_pool(game(15, 10)), "rapid");
    assert_eq!(lichess_pool(game(5, 3)), "blitz");
    assert_eq!(lichess_pool(game(3, 0)), "blitz");
    assert_eq!(lichess_pool(game(1, 0)), "bullet");
    assert_eq!(lichess_pool(game(25, 0)), "classical");
    assert_eq!(
        lichess_pool(Cadence::MoveTime(Duration::from_secs(10))),
        "rapid"
    );
}

/// The player's rating: set by hand first, else their Lichess rating in the time
/// control's pool (not a provisional one), else Maia's level.
#[test]
fn the_players_rating() {
    use femtochess_lichess::Perf;
    let t = Duration::from_secs;
    let mut s = Session::new(Settings::default());
    let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
    assert_eq!(
        ui.player_rating(),
        PlayerRating {
            elo: 1500,
            source: RatingSource::Maia
        }
    );
    let perf = |rating, games, prov| Perf {
        games,
        rating: Some(rating),
        prov,
    };
    let ratings: femtochess_lichess::Ratings = [
        ("rapid".to_string(), perf(1720, 120, false)),
        ("blitz".to_string(), perf(1400, 3, true)),
    ]
    .into_iter()
    .collect();
    let applied = ui.on_lichess(&mut s, LichessEvent::Ratings(ratings), t(1));
    assert!(
        applied.preferences_changed,
        "Maia's opponent rating may change"
    );
    assert_eq!(ui.player_rating().source, RatingSource::Maia, "signed out");
    ui.on_lichess(
        &mut s,
        LichessEvent::Account(Account::SignedIn { user: "Me".into() }),
        t(2),
    );
    assert_eq!(
        ui.player_rating(),
        PlayerRating {
            elo: 1720,
            source: RatingSource::Lichess("rapid".into())
        }
    );
    // On the New game screen, under Maia's Elo.
    ui.apply(&mut s, Command::OpenNewGame, t(3));
    let View::NewGame(n) = view(&s, &ui, "Maia", t(3)) else {
        panic!("the New game screen")
    };
    assert_eq!(n.player, text::you_rated(EN, "1720"));
    ui.apply(&mut s, Command::CloseNewGame, t(3));
    // Set by hand, from where it is, then automatic again.
    ui.apply(&mut s, Command::RatingByHand(true), t(4));
    ui.apply(&mut s, Command::RatingUp, t(4));
    assert_eq!(ui.player_rating().elo, 1750);
    assert_eq!(ui.player_rating().source, RatingSource::Set);
    ui.apply(&mut s, Command::RatingByHand(false), t(4));
    assert_eq!(ui.preferences().player_elo, None);
}
