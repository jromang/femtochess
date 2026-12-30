//! What the player asks for. A front-end sends one [`Command`]; the model sorts it into the type
//! of the screen, or of the part of the model, that carries it out ([`Command::of`]). Each of
//! these types is matched in full where it is carried out: a new command does not compile before
//! something is done with it.

use femtochess_core::commands::Mode;
use femtochess_core::preferences::{
    ColorChoice, Opponent, SoundLevel, Speak, TutorLevel, VoiceCommands,
};
use femtochess_core::shakmaty::Color;
use femtochess_core::zones::Region;
use femtochess_platform::Part;

use crate::{GamesTab, Language, RepertoireTab, TimeField, VintageTab, VoiceTouch};

/// The part of the device that a command needs, if it says one.
macro_rules! needed {
    () => {
        None
    };
    ($part:ident) => {
        Some(Part::$part)
    };
}

/// Declares the commands once, by who carries them out: [`Command`] holds them all, each group is
/// a type of its own, and [`Of`] tells which one a command is of. A command that `needs` a part
/// of the device does nothing on a device without it (its entry is greyed).
macro_rules! commands {
    ($(
        $(#[$group_doc:meta])*
        $of:ident: $group:ident {
            $(
                $(#[$doc:meta])*
                $name:ident $(($($value:ident: $type:ty),+))? $(needs $part:ident)?,
            )+
        }
    )+) => {
        /// What the player asks for from the screen.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Command {
            $($(
                $(#[$doc])*
                $name $(($($type),+))?,
            )+)+
        }

        $(
            $(#[$group_doc])*
            #[derive(Clone, Copy, Debug, PartialEq, Eq)]
            pub(crate) enum $group {
                $($name $(($($type),+))?,)+
            }
        )+

        /// A command, as the type of what carries it out.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum Of {
            $($of($group),)+
        }

        impl Command {
            /// Every command's name: the tests see that none is forgotten.
            #[cfg(feature = "samples")]
            pub const NAMES: &[&str] = &[$($(stringify!($name),)+)+];

            pub(crate) fn of(self) -> Of {
                match self {
                    $($(
                        Command::$name $(($($value),+))? => {
                            Of::$of($group::$name $(($($value),+))?)
                        }
                    )+)+
                }
            }

            /// The part of the device it needs: the network for Lichess, the Wi-Fi set-up and the
            /// computers of the network; the loudspeaker for the sounds and the voice; the card
            /// for the recorded games.
            pub(crate) fn needs(self) -> Option<Part> {
                match self {
                    $($(Command::$name { .. } => needed!($($part)?),)+)+
                }
            }
        }
    };
}

commands! {
    /// Opens a screen, from wherever the player is.
    Open: OpenCommand {
        /// Opens the New game screen with the last choices.
        OpenNewGame,
        /// Opens the position setup screen (the game is suspended).
        OpenSetup,
        /// Opens Lichess: the lobby, or (signed out) a sign-in at once.
        OpenLichess needs Wifi,
        /// The account's screen, from the lobby.
        OpenLichessAccount needs Wifi,
        OpenAi needs Wifi,
        /// The settings, from the New game screen.
        OpenSettings,
        OpenProfiles,
        OpenPlayers,
        OpenSharing needs Wifi,
        /// The languages of the screens.
        OpenLanguages,
        OpenSoundSettings needs AudioOut,
        OpenBattery,
        /// The card's voices of the screens' language.
        OpenVoices needs AudioOut,
        /// The opening book screen, on the chosen book's page.
        OpenBooks,
        BooksPage(page: usize),
        /// The Wi-Fi screen.
        OpenWifi needs Wifi,
        OpenWeb needs Wifi,
        /// The computers of the network, for their engines.
        OpenComputers needs Wifi,
        /// The player's rating, from the settings.
        OpenRating,
        /// Settings › Date and time.
        OpenDateTime,
        /// The time zones, on the chosen zone's region.
        OpenTimeZones,
        /// Sets the time by hand: from Date and time, or from the clock at rest.
        OpenSetTime,
        /// Settings › Tutor: its levels.
        OpenTutor,
        /// Settings › Updates (#58).
        OpenUpdates,
        /// Settings › Voice commands (#104), and what to say, over it.
        OpenVoiceCommands,
        OpenWhatToSay,
        /// Settings › Lend your voice (#104); its blue button restarts the board in the recorder,
        /// whose touches are the others.
        OpenVoiceRecorder,
        /// The recorded games of the card (#91).
        OpenGames needs Card,
        /// The puzzles (#100).
        OpenPuzzles needs Card,
        /// The openings (#101).
        OpenOpenings needs Card,
    }

    /// Home and its set-up screen, and the ways back to the game under the screens.
    Root: RootCommand {
        /// Back to Home (#176): from the set-up screen, from a game no longer in progress (none
        /// played yet, or over), from Gaia's analysis.
        Home,
        /// Home's "or set up the pieces": the set-up screen.
        SetUpPieces,
        /// Home's Analyse: Gaia watches the board's position, for once: the mode goes back to the
        /// preferences' on Home (the board's white queen on c5 and the settings' Mode row choose
        /// the analysis mode for good).
        Analyse,
        /// Leaves the position setup, if it is open: the game suspended goes on.
        CloseSetup,
    }

    /// The game on the board, against an engine or under Gaia's eye.
    Game: GameCommand {
        Undo,
        /// Takes up the game a power cut interrupted, whatever the board shows.
        ResumeInterrupted,
        /// Leaves the game a power cut interrupted.
        ForgetInterrupted,
        /// Gaia's move for the player, on their turn.
        Hint,
        /// The opponent plays at once, with what it found so far.
        MoveNow,
        /// A different eligible reply from the same opening book position.
        AnotherReply,
        /// The game's other actions, in a menu.
        OpenMore,
        ShowBroadcast,
        CloseMore,
        /// The opponent takes the player's side, and plays.
        SwitchSides,
        /// The player takes their side back, the opponent's move not being on the board yet.
        SwitchBack,
        /// Against the engine, or Gaia watching.
        SetMode(mode: Mode),
        /// Someone else plays, whose games do not count; or the player again.
        ToggleGuest,
        /// The game just over: who played it is asked.
        AskWho,
        CloseWho,
        /// It was a guest, or the player.
        WhoPlayed(guest: bool),
        /// Observing: Gaia's analysis, on request.
        ShowAnalysis,
        CloseAnalysis,
        /// The tutor's screen: the move stays as it is (its Take back is [`Command::Undo`]).
        KeepMove,
    }

    /// The voice commands, on the game's screen.
    Talk: TalkCommand {
        /// The microphone's button: it listens for a move or an order.
        Speak needs Microphone,
        /// It stops, and what was asked is left without an answer.
        StopSpeaking,
        /// The move played is not the one said: it is taken back.
        NotWhatISaid,
        /// Which of the two moves asked about was said.
        PickSaid(which: usize),
        /// Yes, the game ends.
        SureOfIt,
    }

    /// The New game screen, while it is open.
    NewGame: NewGameCommand {
        /// Leaves the New game screen without starting.
        CloseNewGame,
        TwoPlayers,
        ToggleBroadcast needs Wifi,
        Opponent(opponent: Opponent),
        Weaker,
        Stronger,
        /// An Elo picked on the slider (rounded to 50).
        SetElo(elo: u32),
        WebLevel(level: u8, module: &'static str),
        /// Cycle through installed cartridges for the selected machine, including the empty slot.
        NextVintageModule,
        Color(color: ColorChoice),
        /// The vintage machines' picker, from New game's machine card.
        OpenVintagePicker,
        /// The clock screen, from the New game screen.
        OpenClock,
        /// A mode of the clock screen: game, tournament, per move, depth, nodes.
        ClockMode(mode: usize),
        /// Starts the game set on the New game screen.
        Start,
    }

    /// The vintage machines' picker, over the New game screen.
    Picker: PickerCommand {
        /// Back in the picker: from a program's versions, from a maker's programs, else to New game.
        CloseVintagePicker,
        VintageTab(tab: VintageTab),
        /// The picker's Strength tab: the machines near an Elo a step weaker or stronger.
        VintageWeaker,
        VintageStronger,
        /// The vintage opponent: a program of [`femtochess_core::vintage::PROGRAMS`], by its place.
        PickVintage(program: usize),
        /// A program's versions on the card: its family's parent, by its place in `PROGRAMS`.
        OpenVintageVersions(parent: usize),
        /// A maker's programs: the maker's place in the picker's Maker tab.
        OpenVintageMaker(maker: usize),
    }

    /// The clock screen, over the New game screen.
    Clock: ClockCommand {
        CloseClock,
        /// A value of the clock screen's mode.
        PickClock(value: usize),
        /// The player's own time control of the mode shown.
        OpenCustom,
    }

    /// The player's own time control, over the clock screen.
    Custom: CustomCommand {
        CloseCustom,
        /// The field that − and + change.
        CustomField(field: usize),
        /// A time a move on average, or never overrun.
        CustomAverage(average: bool),
        CustomDown,
        CustomUp,
        /// Kept, and chosen for the new game.
        UseCustom,
    }

    /// The position setup, while it is open.
    Setup: SetupCommand {
        SetupTurn(turn: Color),
        /// Castling right: 0 White O-O, 1 White O-O-O, 2 Black O-O, 3 Black O-O-O.
        ToggleCastling(right: usize),
        /// Turns the board round: the other side faces the player.
        FlipBoard,
        /// Starts a game from the position on the board.
        StartFromSetup,
    }

    /// Lichess: the account, and the games looked for.
    Lichess: LichessCommand {
        /// Back from a Lichess screen.
        CloseLichess,
        /// The account screen's button: sign out, or sign in again.
        LichessAction needs Wifi,
        /// A quick pairing of the lobby, by its number.
        Seek(time: usize) needs Wifi,
        CancelSeek,
        /// Casual or rated games.
        ToggleRated,
        AiLevel(level: u8),
        AiColor(color: ColorChoice),
        NextAiTime,
        StartAi needs Wifi,
        /// The challenge on screen.
        AcceptChallenge needs Wifi,
        DeclineChallenge,
    }

    /// The online game in progress.
    Online: OnlineCommand {
        /// An online game: offer or accept a draw.
        OfferDraw,
        /// An online game: the first tap asks to confirm, the second resigns.
        Resign,
        /// An online game, before both sides moved.
        Abort,
        /// An online game: the opponent has been gone long enough.
        ClaimVictory,
    }

    /// The settings' page that is open.
    Page: PageCommand {
        /// Back from a settings screen.
        CloseSettings,
        PickProfile(profile: usize),
        Profile(touch: crate::ProfileTouch),
        PickPlayer(player: usize),
        ChooseSharing(mode: crate::ShareMode),
        AuthoriseBroadcast needs Wifi,
        PickWebTheme(index: usize),
        AskDirectAccess needs Wifi,
        SetWebAccess(access: crate::WebAccess) needs Wifi,
        /// A book of the page shown.
        PickBook(book: usize),
        TimeZoneRegion(region: Region),
        Voice(touch: VoiceTouch),
    }

    /// The time set by hand, while it is.
    SetTime: SetTimeCommand {
        /// The field of the time set by hand that − and + change.
        TimeField(field: TimeField),
        TimeDown,
        TimeUp,
        /// The time set by hand, kept.
        SaveTime,
    }

    /// The preferences, which the settings' pages and the browser's change alike.
    Preference: PreferenceCommand {
        /// The screens' language; the voice follows it.
        SetLanguage(language: Language),
        SetSound(level: SoundLevel) needs AudioOut,
        /// The voice: the language's voice at this place on its page, or none.
        SetVoice(voice: Option<usize>) needs AudioOut,
        SetSpeak(speak: Speak) needs AudioOut,
        /// Says a sample move with the voice chosen.
        TryVoice needs AudioOut,
        SetTutor(level: TutorLevel),
        SetVoiceCommands(when: VoiceCommands),
        /// The settings' row: the next mode.
        NextMode,
        /// Maia takes a human's time, or answers at once.
        ToggleHumanTime,
        /// The vintage machines' next speed: live, real time, as fast as possible.
        NextVintageSpeed,
        /// Stars a program of `PROGRAMS`, or takes its star away: the Recent tab keeps the starred.
        ToggleFavourite(program: usize),
        /// The zone of `femtochess_core::zones::ZONES` at this place.
        PickTimeZone(zone: usize),
        NextTimeFormat,
        NextClockAtRest,
        NextScreenOff,
        NextBatteryIdle,
        ToggleGameLight,
        ToggleTimeInBar,
    }

    /// The player's rating.
    Rating: RatingCommand {
        /// Set by hand, or automatic: their Lichess rating, else by their games.
        RatingByHand(by_hand: bool),
        RatingDown,
        RatingUp,
        /// Maia's level follows the player's rating, or is as set.
        MaiaFollows(follows: bool),
        /// Forgets the estimate; asked for twice.
        StartRatingOver,
    }

    /// The Wi-Fi and the computers of the network.
    Network: NetworkCommand {
        /// Open the board's own network for a phone.
        WifiSetup needs Wifi,
        WifiCancel,
        AllowConnection(since: std::time::Duration) needs Wifi,
        /// Forget the network the board is on.
        WifiForget needs Wifi,
        /// Their engine: none, the board's own; else the computer found in that place, paired with
        /// first if need be.
        UseComputer(computer: Option<usize>) needs Wifi,
        CancelPairing,
        FindComputers needs Wifi,
    }

    /// The updates.
    Update: UpdateCommand {
        /// Looks for a release, now.
        CheckUpdates needs Wifi,
        /// An item a release offers, by its place among them: taken, or left.
        ToggleOffer(item: usize),
        /// Downloads what the release brings, with the items taken.
        DownloadUpdate needs Wifi,
        CancelUpdate,
        /// Downloaded: the board restarts to install the firmware, or to use the card's new files.
        RestartToUpdate,
    }

    /// The card's games, while their screens are open.
    Games: GamesCommand {
        GamesTab(tab: GamesTab),
        /// The next rows of the list.
        MoreGames,
        /// A row of the list, by its place.
        PickGame(row: usize),
        ShareGame needs Wifi,
        /// The previous move of the game on the screen, and the next one.
        StepBack,
        StepForward,
        /// The game on the screen replayed on the board, from the position shown.
        ReplayOnBoard,
        /// Gaia analyses the position shown.
        AnalyseFromHere,
    }

    /// A game replayed on the board, from the card's or from a browser.
    Replay: ReplayCommand {
        /// Back, from any of the games' screens; from the board to the screen.
        CloseGames,
        /// The player goes on with the game replayed on the board, against their opponent.
        TakeOver,
    }

    /// The puzzles, while their screens are open.
    Puzzle: PuzzleCommand {
        /// Back, from any of their screens.
        ClosePuzzles,
        OpenThemes,
        /// A theme, by its place in the card's; none for all.
        PickTheme(theme: Option<usize>),
        /// Easier, the player's level, harder.
        PuzzleLevel(level: usize),
        /// Few pieces on the board only.
        PuzzleFew(few: bool),
        /// The first puzzle, the next one, or another in its place.
        NextPuzzle,
        PuzzleHint,
        PuzzleSolution,
        AnalysePuzzle,
    }

    /// The openings, while their screens are open.
    Opening: OpeningCommand {
        /// Back, from any of their screens.
        CloseOpenings,
        /// The list of repertoires.
        ChooseRepertoire,
        RepertoireTab(tab: RepertoireTab),
        /// A row of the list, by its place in the card's.
        PickRepertoire(row: usize),
        /// The side the player trains.
        OpeningSide(side: Color),
        /// The player's moves are shown, not asked for.
        OpeningShown(shown: bool),
        /// The first line, or the next one.
        NextLine,
        OpeningHint,
        /// The move to find, shown.
        OpeningMove,
        /// The game goes on from the line's end, against the player's opponent.
        PlayOn,
    }

    /// What the application does: the model changes nothing.
    Host: HostCommand {
        SaveProfile,
        ToggleWeb needs Wifi,
        OpenPanel,
        Panel(action: crate::PanelAction),
        /// A touch on the clock at rest: it only wakes the screen.
        Wake,
    }
}
