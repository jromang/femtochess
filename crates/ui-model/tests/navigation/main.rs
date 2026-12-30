//! Where each touch leads, from each screen: pinned as it is, by the commands' and the screens'
//! names, never by a wording. A change meant: look at the difference, then `INSTA_UPDATE=always
//! cargo test -p femtochess-ui-model --test navigation`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::time::Duration;

use femtochess_core::commands::Mode;
use femtochess_core::preferences::{
    ColorChoice, Opponent, SoundLevel, Speak, TutorLevel, VoiceCommands,
};
use femtochess_core::shakmaty::{Board, Color, Square};
use femtochess_lichess::service::{Account, Event as LichessEvent, Failure};
use femtochess_platform::Part;
use femtochess_ui_model::samples::{self, Table, lichess_game};
use femtochess_ui_model::{
    Command, Found, GamesTab, HostEffect, HostEvent, Language, Listening, PhoneNews, Region,
    RepertoireTab, TalkView, TimeField, View, VintageTab, VoiceTouch, WebNews,
};

mod any_order;
mod offered;

use offered::offered;

/// Every command, with the values that differ.
const COMMANDS: &[Command] = {
    use Command as C;
    &[
        C::Undo,
        C::ResumeInterrupted,
        C::ForgetInterrupted,
        C::OpenNewGame,
        C::TwoPlayers,
        C::ToggleBroadcast,
        C::CloseNewGame,
        C::Opponent(Opponent::HumanLike),
        C::Opponent(Opponent::Strong),
        C::Opponent(Opponent::Vintage),
        C::Weaker,
        C::Stronger,
        C::SetElo(1900),
        C::OpenVintagePicker,
        C::CloseVintagePicker,
        C::VintageTab(VintageTab::Recent),
        C::VintageTab(VintageTab::Strength),
        C::VintageTab(VintageTab::Maker),
        C::VintageWeaker,
        C::VintageStronger,
        C::NextVintageModule,
        C::PickVintage(0),
        C::PickVintage(9999),
        C::OpenVintageVersions(0),
        C::OpenVintageMaker(0),
        C::ToggleFavourite(0),
        C::Color(ColorChoice::Black),
        C::OpenClock,
        C::CloseClock,
        C::ClockMode(1),
        C::ClockMode(9),
        C::PickClock(1),
        C::PickClock(99),
        C::OpenCustom,
        C::CloseCustom,
        C::CustomField(1),
        C::CustomAverage(true),
        C::CustomDown,
        C::CustomUp,
        C::UseCustom,
        C::ToggleHumanTime,
        C::NextVintageSpeed,
        C::Start,
        C::OpenSetup,
        C::CloseSetup,
        C::SetupTurn(Color::Black),
        C::ToggleCastling(0),
        C::ToggleCastling(9),
        C::FlipBoard,
        C::StartFromSetup,
        C::OpenLichess,
        C::CloseLichess,
        C::OpenLichessAccount,
        C::LichessAction,
        C::Seek(0),
        C::Seek(99),
        C::CancelSeek,
        C::ToggleRated,
        C::OpenAi,
        C::AiLevel(3),
        C::AiLevel(99),
        C::AiColor(ColorChoice::Black),
        C::NextAiTime,
        C::StartAi,
        C::OfferDraw,
        C::Resign,
        C::Abort,
        C::ClaimVictory,
        C::AcceptChallenge,
        C::DeclineChallenge,
        C::OpenSettings,
        C::OpenProfiles,
        C::OpenPlayers,
        C::OpenSharing,
        C::AuthoriseBroadcast,
        C::ChooseSharing(femtochess_ui_model::ShareMode::Ask),
        C::ShareGame,
        C::PickPlayer(0),
        C::PickProfile(0),
        C::Profile(femtochess_ui_model::ProfileTouch::New),
        C::Profile(femtochess_ui_model::ProfileTouch::Key(0)),
        C::SaveProfile,
        C::CloseSettings,
        C::OpenLanguages,
        C::SetLanguage(Language::Fr),
        C::OpenSoundSettings,
        C::OpenBattery,
        C::SetSound(SoundLevel::All),
        C::OpenVoices,
        C::SetVoice(None),
        C::SetVoice(Some(0)),
        C::SetSpeak(Speak::Both),
        C::OpenBooks,
        C::BooksPage(0),
        C::BooksPage(9),
        C::PickBook(1),
        C::OpenWifi,
        C::OpenWeb,
        C::ToggleWeb,
        C::AskDirectAccess,
        C::SetWebAccess(femtochess_ui_model::WebAccess::Pin),
        C::SetWebAccess(femtochess_ui_model::WebAccess::Direct),
        C::OpenPanel,
        C::Panel(femtochess_ui_model::PanelAction::Close),
        C::PickWebTheme(1),
        C::WebLevel(2, "none"),
        C::OpenComputers,
        C::UseComputer(None),
        C::UseComputer(Some(0)),
        C::CancelPairing,
        C::FindComputers,
        C::WifiSetup,
        C::WifiCancel,
        C::AllowConnection(std::time::Duration::ZERO),
        C::WifiForget,
        C::TryVoice,
        C::Hint,
        C::MoveNow,
        C::AnotherReply,
        C::OpenMore,
        C::ShowBroadcast,
        C::CloseMore,
        C::SwitchSides,
        C::SwitchBack,
        C::SetMode(Mode::Normal),
        C::SetMode(Mode::Analysis),
        C::SetMode(Mode::Observe),
        C::NextMode,
        C::OpenRating,
        C::RatingByHand(true),
        C::RatingByHand(false),
        C::RatingDown,
        C::RatingUp,
        C::MaiaFollows(true),
        C::StartRatingOver,
        C::ToggleGuest,
        C::AskWho,
        C::CloseWho,
        C::WhoPlayed(true),
        C::ShowAnalysis,
        C::CloseAnalysis,
        C::OpenDateTime,
        C::OpenTimeZones,
        C::TimeZoneRegion(Region::Asia),
        C::PickTimeZone(3),
        C::PickTimeZone(9999),
        C::NextTimeFormat,
        C::NextClockAtRest,
        C::NextScreenOff,
        C::NextBatteryIdle,
        C::ToggleGameLight,
        C::ToggleTimeInBar,
        C::OpenSetTime,
        C::TimeField(TimeField::Day),
        C::TimeDown,
        C::TimeUp,
        C::SaveTime,
        C::Wake,
        C::Home,
        C::SetUpPieces,
        C::Analyse,
        C::OpenTutor,
        C::SetTutor(TutorLevel::Mistakes),
        C::KeepMove,
        C::Speak,
        C::StopSpeaking,
        C::NotWhatISaid,
        C::PickSaid(0),
        C::PickSaid(9),
        C::SureOfIt,
        C::OpenVoiceCommands,
        C::OpenWhatToSay,
        C::SetVoiceCommands(VoiceCommands::Off),
        C::OpenUpdates,
        C::OpenVoiceRecorder,
        C::Voice(VoiceTouch::Back),
        C::Voice(VoiceTouch::Main),
        C::Voice(VoiceTouch::Switch),
        C::CheckUpdates,
        C::ToggleOffer(0),
        C::DownloadUpdate,
        C::CancelUpdate,
        C::RestartToUpdate,
        C::OpenGames,
        C::CloseGames,
        C::GamesTab(GamesTab::Files),
        C::MoreGames,
        C::PickGame(0),
        C::PickGame(99),
        C::StepBack,
        C::StepForward,
        C::ReplayOnBoard,
        C::AnalyseFromHere,
        C::TakeOver,
        C::OpenPuzzles,
        C::ClosePuzzles,
        C::OpenThemes,
        C::PickTheme(None),
        C::PickTheme(Some(0)),
        C::PuzzleLevel(2),
        C::PuzzleFew(true),
        C::NextPuzzle,
        C::PuzzleHint,
        C::PuzzleSolution,
        C::AnalysePuzzle,
        C::OpenOpenings,
        C::CloseOpenings,
        C::ChooseRepertoire,
        C::RepertoireTab(RepertoireTab::Books),
        C::PickRepertoire(0),
        C::OpeningSide(Color::Black),
        C::OpeningShown(true),
        C::NextLine,
        C::OpeningHint,
        C::OpeningMove,
        C::PlayOn,
    ]
};

/// None is left out of the list above.
#[test]
fn every_command_is_in_the_list() {
    let listed: BTreeSet<String> = COMMANDS.iter().map(name).collect();
    let all: BTreeSet<String> = Command::NAMES.iter().map(ToString::to_string).collect();
    assert_eq!(listed, all);
}

/// The name of a value: its variant's.
fn name(value: &impl std::fmt::Debug) -> String {
    let text = format!("{value:?}");
    let end = text.find([' ', '(', '{']).unwrap_or(text.len());
    text[..end].into()
}

/// The screen a view is, told apart from the others of its kind by its commands.
fn screen(view: &View) -> String {
    let kind = name(view);
    let part = match view {
        View::Settings(v) => v.rows.first().map(|row| name(&row.command)),
        View::ProfileName(v) => v.actions.first().map(|action| name(&action.command)),
        View::Games(v) => Some(name(&v.back)),
        View::Replay(v) => Some(name(&v.back)),
        View::Training(v) => Some(name(&v.back)),
        View::Wifi(v) => v.actions.first().map(|action| name(&action.command)),
        View::Vintage(v) => Some(name(&v.screen)),
        View::Game(v) if !v.menu.is_empty() => Some("menu".into()),
        View::Game(v) if v.who.is_some() => Some("who played".into()),
        View::Game(v) if v.game_over => Some("over".into()),
        View::Game(v) => match &v.talk {
            TalkView::Absent | TalkView::Button | TalkView::Offer(_) => None,
            asking => Some(name(asking)),
        },
        _ => None,
    };
    part.map_or(kind.clone(), |part| format!("{kind} · {part}"))
}

/// What a command asked of the host, with its place in the list.
fn asked_of_the_host(effect: &HostEffect) -> Option<(u8, String)> {
    Some(match effect {
        HostEffect::Session(effect) => (0, name(effect)),
        // What answers it is seen, not that it was asked.
        HostEffect::ReadBook(_) | HostEffect::ReadTree(_) | HostEffect::PickPuzzle(_) => {
            return None;
        }
        HostEffect::Online(request) => (1, name(request)),
        HostEffect::Wifi(request) => (2, format!("Wifi{}", name(request))),
        HostEffect::Computers(request) => (3, format!("Computers{}", name(request))),
        HostEffect::Update(request) => (4, format!("Update{}", name(request))),
        HostEffect::Games(request) => (5, format!("Games{}", name(request))),
        HostEffect::SelectPlayer(player) => (5, format!("Player{}", player.key())),
        HostEffect::KeepSharing(choice) => (5, format!("Sharing{:?}", choice.mode)),
        HostEffect::KeepWebAccess(access) => (5, format!("WebAccess{access:?}")),
        HostEffect::Repertoire(request) => (6, format!("Repertoire{}", name(request))),
        HostEffect::Power(power) => (7, name(power)),
        HostEffect::Preferences => (8, "preferences".into()),
        HostEffect::KeepPuzzles => (9, "puzzles".into()),
        HostEffect::KeepOpenings => (10, "repertoires".into()),
        HostEffect::KeepRating => (11, "estimate".into()),
        HostEffect::SaveAgain => (12, "save again".into()),
        HostEffect::TryVoice => (13, "try voice".into()),
        HostEffect::VoiceRecorder => (14, "voice recorder".into()),
        HostEffect::Install => (15, "install".into()),
        HostEffect::SetClock(_) => (16, "set clock".into()),
        HostEffect::Say(_) => (17, "say".into()),
        HostEffect::SayAloud(_) => (18, "say aloud".into()),
        HostEffect::Listen(Listening::To(_)) => (19, "listen".into()),
        HostEffect::Listen(Listening::Stop) => (19, "stop listening".into()),
    })
}

fn asked(effects: &[HostEffect]) -> String {
    let mut asked: Vec<_> = effects.iter().filter_map(asked_of_the_host).collect();
    asked.sort_by_key(|(place, _)| *place);
    let asked: Vec<String> = asked.into_iter().map(|(_, what)| what).collect();
    asked.join(", ")
}

fn sample(name: &str) -> Table {
    Table::sample(name, Language::En).expect("a sample")
}

fn snapshot(name: &str, text: &str) {
    let mut settings = insta::Settings::clone_current();
    settings.set_prepend_module_to_snapshot(false);
    settings.set_omit_expression(true);
    settings.bind(|| insta::assert_snapshot!(name, text));
}

/// From every sample, where the commands that `kept` keeps lead, and what they ask for. Those
/// that do neither are left out.
fn leads(kept: impl Fn(&str, &[String]) -> bool) -> String {
    let mut out = String::new();
    for sample_name in samples::names() {
        let table = sample(sample_name);
        let from = screen(&table.view());
        let offered: Vec<String> = offered(&table.view()).iter().map(name).collect();
        let mut leads: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for &command in COMMANDS {
            if !kept(&name(&command), &offered) {
                continue;
            }
            let mut table = table.clone();
            let effects = table.run(command);
            let to = screen(&table.view());
            let asked = asked(&effects);
            if to == from && asked.is_empty() {
                continue;
            }
            let to = if to == from { "stays" } else { &to };
            let result = if asked.is_empty() {
                to.to_string()
            } else {
                format!("{to} [{asked}]")
            };
            leads
                .entry(result)
                .or_default()
                .push(format!("{command:?}"));
        }
        writeln!(out, "{sample_name}: {from}").expect("written");
        for (result, commands) in leads {
            writeln!(out, "  → {result}: {}", commands.join(", ")).expect("written");
        }
    }
    out
}

/// The commands that each screen offers.
#[test]
fn every_command_that_a_screen_offers() {
    let leads = leads(|command, offered| offered.iter().any(|name| name == command));
    snapshot("navigation-offered", &leads);
}

/// The others: sent late, when the screen has changed meanwhile, or by a browser.
#[test]
fn every_command_that_a_screen_does_not_offer() {
    let leads = leads(|command, offered| !offered.iter().any(|name| name == command));
    snapshot("navigation-others", &leads);
}

/// New game opens on its own screen, whatever was open over it when another game took its place.
#[test]
fn new_game_opens_on_its_own_screen() {
    for name in ["clock", "clock-custom", "vintage-picker"] {
        let mut table = sample(name);
        table.tell(HostEvent::Web(WebNews::Game));
        assert!(matches!(table.view(), View::Home(_) | View::Game(_)));
        table.run(Command::OpenNewGame);
        assert!(matches!(table.view(), View::NewGame(_)), "after {name}");
    }
}

/// The way back that a screen draws: its title's arrow, or its button. None at the root.
fn way_back(view: &View) -> Option<Command> {
    Some(match view {
        View::Panel(_) => Command::Panel(femtochess_ui_model::PanelAction::Close),
        View::Home(_)
        | View::Game(_)
        | View::EngineMove(_)
        | View::FixBoard(_)
        | View::PhoneApp(_) => return None,
        View::Analysis(v) => {
            let back = |a: &&femtochess_ui_model::Action| {
                matches!(a.command, Command::Home | Command::CloseAnalysis)
            };
            return v.actions.iter().find(back).map(|a| a.command);
        }
        View::SetUp(_) => Command::Home,
        View::Interrupted(_) => Command::ForgetInterrupted,
        View::Tutor(_) => Command::KeepMove,
        View::Lichess(_) | View::Lobby(_) | View::Ai(_) | View::Challenge(_) => {
            Command::CloseLichess
        }
        View::Seeking(_) => Command::CloseLichess,
        View::Settings(_)
        | View::ProfileName(_)
        | View::Sayings(_)
        | View::Sound(_)
        | View::Books(_)
        | View::Wifi(_)
        | View::TimeZones(_)
        | View::SetTime(_)
        | View::Rating(_)
        | View::Updates(_) => Command::CloseSettings,
        View::Voice(_) => Command::Voice(VoiceTouch::Back),
        View::Clock(_) => Command::CloseClock,
        View::Custom(_) => Command::CloseCustom,
        View::Vintage(_) => Command::CloseVintagePicker,
        View::NewGame(_) => Command::CloseNewGame,
        View::Setup(_) => Command::CloseSetup,
        View::Games(v) => v.back,
        View::Replay(v) => v.back,
        View::Training(v) => v.back,
        View::Rest(_) => Command::Wake,
    })
}

/// Touches the way back until there is none: the screens on the way.
fn back_to_the_root(table: &mut Table) -> Vec<String> {
    let mut way = Vec::new();
    for _ in 0..12 {
        let Some(command) = way_back(&table.view()) else {
            return way;
        };
        table.run(command);
        // The host wakes the screen at any touch.
        table.tell(HostEvent::Activity);
        way.push(screen(&table.view()));
    }
    panic!("no way back: {way:?}")
}

/// From every sample, the way back to Home or to the game.
#[test]
fn the_way_back_from_every_screen() {
    let mut out = String::new();
    for name in samples::names() {
        let mut table = sample(name);
        let from = screen(&table.view());
        let way = back_to_the_root(&mut table);
        writeln!(out, "{name}: {from} → {}", way.join(" → ")).expect("written");
    }
    snapshot("navigation-back", &out);
}

/// Something that happens while a screen shows, not a touch of it.
type Happening = (&'static str, fn(&mut Table));

const HAPPENINGS: [Happening; 13] = [
    ("the pieces at the start", |t| {
        t.show(&Board::new());
    }),
    ("the board empty, then at the start", |t| {
        t.show(&Board::empty());
        t.show(&Board::new());
    }),
    ("a move from the start", |t| {
        t.show(&Board::new());
        let mut board = Board::new();
        let pawn = board.remove_piece_at(Square::E2).expect("a pawn");
        board.set_piece_at(Square::E4, pawn);
        t.show(&board);
    }),
    ("the board lost", |t| {
        let now = t.now;
        t.session.on_board_lost(now);
    }),
    ("a phone app", |t| {
        t.tell(HostEvent::Phone(PhoneNews::Connected));
    }),
    ("a phone app, come and gone", |t| {
        t.tell(HostEvent::Phone(PhoneNews::Connected));
        t.tell(HostEvent::Phone(PhoneNews::Disconnected));
    }),
    ("an hour", |t| {
        t.now += Duration::from_hours(1);
        let delay = Some(Duration::from_mins(2));
        t.tell(HostEvent::Found(Found::RestAfter(delay)));
        t.tell(HostEvent::Tick);
    }),
    ("an online game", |t| {
        let user = "Tester".into();
        t.lichess(LichessEvent::Account(Account::SignedIn { user }));
        t.lichess(lichess_game("", "started", ""));
    }),
    ("signed out of Lichess", |t| {
        t.lichess(LichessEvent::Account(Account::SignedOut));
    }),
    ("Lichess out of reach", |t| {
        t.lichess(LichessEvent::Problem(Failure::Unreachable));
    }),
    ("Wi-Fi lost for good", |t| lose(t, Part::Wifi)),
    ("the sound lost for good", |t| lose(t, Part::AudioOut)),
    ("the game shown to a browser", |t| {
        t.tell(HostEvent::Web(WebNews::Game));
    }),
];

fn lose(table: &mut Table, part: Part) {
    let mut capabilities = table.ui.capabilities().clone();
    capabilities.set(part, false);
    table.tell(HostEvent::Capabilities(capabilities));
}

/// What happens while each screen shows: the screen after it, and the way back from there.
#[test]
fn what_happens_over_every_screen() {
    let mut out = String::new();
    for name in samples::names() {
        let table = sample(name);
        let from = screen(&table.view());
        writeln!(out, "{name}: {from}").expect("written");
        for (what, happen) in HAPPENINGS {
            let mut table = table.clone();
            happen(&mut table);
            let to = screen(&table.view());
            let way = back_to_the_root(&mut table);
            if to != from || !way.is_empty() {
                let way = [vec![to], way].concat().join(" → ");
                writeln!(out, "  {what}: {way}").expect("written");
            }
        }
    }
    snapshot("navigation-events", &out);
}
