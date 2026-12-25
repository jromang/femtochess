//! What the device can do: the screens grey what needs a part it lacks, with the reason, and
//! leave the commands that would need it without effect.

use femtochess_platform::{Capabilities, Part, Presence};

use crate::settings::SettingsScreen;
use crate::{Command, Language, Ui, text};

/// Every part: the screens' assumption until the host tells them what the device has.
pub(crate) fn everything() -> Capabilities {
    Capabilities {
        screen: None,
        eboard: true,
        card: true,
        ble: true,
        wifi: true,
        audio_out: true,
        microphone: true,
        engine_memory: usize::MAX,
        maia_and_gaia: true,
        cores: 1,
        failed: Vec::new(),
    }
}

/// Why what needs `part` cannot be done: none when the device has it.
pub(crate) fn missing(lang: Language, capabilities: &Capabilities, part: Part) -> Option<String> {
    match capabilities.presence(part) {
        Presence::Present => None,
        Presence::Absent => Some(text::part_absent(lang, part)),
        Presence::Failed => Some(text::part_failed(lang, part)),
    }
}

/// The same, short enough for a tile of Home.
pub(crate) fn missing_short(
    lang: Language,
    capabilities: &Capabilities,
    part: Part,
) -> Option<String> {
    match capabilities.presence(part) {
        Presence::Present => None,
        Presence::Absent => Some(text::part_absent_short(lang, part)),
        Presence::Failed => Some(text::part_failed_short(lang, part)),
    }
}

/// The part a command needs: the network for Lichess, the Wi-Fi set-up and the computers of the
/// network; the loudspeaker for the sounds and the voice; the card for the recorded games.
pub(crate) fn needs(command: Command) -> Option<Part> {
    match command {
        Command::OpenLichess
        | Command::OpenLichessAccount
        | Command::LichessAction
        | Command::Seek(_)
        | Command::OpenAi
        | Command::StartAi
        | Command::AcceptChallenge
        | Command::OpenWeb
        | Command::ToggleWeb
        | Command::OpenWifi
        | Command::WifiSetup
        | Command::WifiForget
        | Command::OpenComputers
        | Command::FindComputers
        | Command::UseComputer(_)
        | Command::CheckUpdates
        | Command::DownloadUpdate => Some(Part::Wifi),
        Command::OpenSoundSettings
        | Command::SetSound(_)
        | Command::OpenVoices
        | Command::SetVoice(_)
        | Command::SetSpeak(_)
        | Command::TryVoice => Some(Part::AudioOut),
        Command::OpenGames | Command::OpenPuzzles | Command::OpenOpenings => Some(Part::Card),
        _ => None,
    }
}

impl Ui {
    /// What the device has (all until the host tells, then as the host says when it changes):
    /// what needs a part it lacks is greyed, with the reason, or hidden; the screens that need a
    /// part it no longer has close. The preferences are left as they are.
    pub fn set_capabilities(&mut self, capabilities: Capabilities) {
        self.capabilities = capabilities;
        if self.missing(Part::Wifi).is_some() {
            self.lichess_screen = None;
            self.seeking = false;
            self.starting = false;
            self.pairing = None;
            if matches!(
                self.settings,
                Some(SettingsScreen::Wifi | SettingsScreen::Web | SettingsScreen::Computers)
            ) {
                self.settings = Some(SettingsScreen::List);
            }
        }
        if self.missing(Part::AudioOut).is_some()
            && matches!(
                self.settings,
                Some(SettingsScreen::Sound | SettingsScreen::Voices)
            )
        {
            self.settings = Some(SettingsScreen::List);
        }
    }

    /// What the device has, as the screens show it.
    pub fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{OnlineRequest, View, view};
    use femtochess_core::preferences::{Opponent, Preferences, SoundLevel};
    use femtochess_core::session::{Session, Settings};
    use std::time::Duration;

    const T: Duration = Duration::ZERO;
    const EN: Language = Language::En;

    /// Everything but `lacking`, which the device has none of, or which failed at its start.
    fn without(lacking: &[Part], failed: bool) -> Capabilities {
        let mut capabilities = everything();
        for &part in lacking {
            capabilities.set(part, false);
        }
        if failed {
            capabilities.failed = lacking.to_vec();
        }
        capabilities
    }

    /// The row of the settings list that opens a page: its value, and whether it is enabled.
    fn row(ui: &Ui, s: &Session, opens: Command) -> (String, bool) {
        let View::Settings(list) = view(s, ui, "Maia", T) else {
            panic!("the settings")
        };
        list.rows
            .into_iter()
            .find(|r| r.command == opens)
            .map(|r| (r.value, r.enabled))
            .expect("the row")
    }

    /// The preferences of a player who chose a computer of the network, in Gaia's place.
    fn with_computer() -> Preferences {
        Preferences {
            computer: Some(("b1d9e".into(), "Study PC".into())),
            opponent: Opponent::Strong,
            ..Preferences::default()
        }
    }

    /// Without Wi-Fi: Wi-Fi, Lichess and the computer engine greyed with the reason (the computer
    /// chosen named), New game without its way to Lichess, their commands without effect, no
    /// question for Lichess's analysis; all back with Wi-Fi.
    #[test]
    fn without_wifi_its_entries_are_greyed_with_the_reason() {
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(with_computer(), vec![Opponent::HumanLike], 1);
        for (failed, why) in [
            (false, text::part_absent(EN, Part::Wifi)),
            (true, text::part_failed(EN, Part::Wifi)),
        ] {
            ui.set_capabilities(without(&[Part::Wifi], failed));
            ui.apply(&mut s, Command::OpenNewGame, T);
            let View::NewGame(new_game) = view(&s, &ui, "Maia", T) else {
                panic!("New game")
            };
            assert_eq!(new_game.online, "", "no way to Lichess");
            assert!(
                !new_game.opponents[1].enabled,
                "no computer in Gaia's place"
            );
            assert!(new_game.opponents[0].selected, "Maia plays");
            let applied = ui.apply(&mut s, Command::OpenLichess, T);
            assert!(applied.online.is_empty());
            assert!(matches!(view(&s, &ui, "Maia", T), View::NewGame(_)));

            ui.apply(&mut s, Command::OpenSettings, T);
            assert_eq!(row(&ui, &s, Command::OpenWifi), (why.clone(), false));
            assert_eq!(
                row(&ui, &s, Command::OpenLichessAccount),
                (why.clone(), false)
            );
            assert_eq!(
                row(&ui, &s, Command::OpenComputers),
                (text::kept_unused(EN, "Study PC", &why), false)
            );
            assert!(row(&ui, &s, Command::OpenSoundSettings).1);
            for command in [
                Command::OpenWifi,
                Command::OpenLichessAccount,
                Command::OpenComputers,
            ] {
                let applied = ui.apply(&mut s, command, T);
                assert!(applied.computers.is_empty() && applied.online.is_empty());
                assert!(matches!(view(&s, &ui, "Maia", T), View::Settings(_)));
            }
            let applied = ui.apply(&mut s, Command::UseComputer(None), T);
            assert!(!applied.preferences_changed, "the computer stays chosen");
            ui.apply(&mut s, Command::CloseSettings, T);
            ui.apply(&mut s, Command::CloseNewGame, T);
        }
        assert_eq!(ui.preferences(), &with_computer());

        ui.set_capabilities(everything());
        ui.apply(&mut s, Command::OpenNewGame, T);
        let View::NewGame(new_game) = view(&s, &ui, "Maia", T) else {
            panic!("New game")
        };
        assert_eq!(new_game.online, "Lichess");
        assert!(new_game.opponents[1].enabled && new_game.opponents[1].selected);
        ui.apply(&mut s, Command::OpenSettings, T);
        assert!(row(&ui, &s, Command::OpenWifi).1 && row(&ui, &s, Command::OpenLichessAccount).1);
        assert_eq!(
            row(&ui, &s, Command::OpenComputers),
            ("Study PC".to_string(), true)
        );
        let applied = ui.apply(&mut s, Command::OpenComputers, T);
        assert!(!applied.computers.is_empty());
        assert!(matches!(view(&s, &ui, "Maia", T), View::Settings(_)));
    }

    /// Without a loudspeaker: the sound and the voice greyed, the level and the voice kept.
    #[test]
    fn without_sound_its_settings_are_greyed() {
        let mut s = Session::new(Settings::default());
        let prefs = Preferences {
            voice: Some("en-al".into()),
            ..Preferences::default()
        };
        let mut ui = Ui::new(prefs.clone(), vec![Opponent::HumanLike], 1);
        ui.set_voices(vec![crate::CardVoice {
            pack: "en-al".into(),
            language: "en".into(),
            name: "Al".into(),
            woman: Some(false),
        }]);
        ui.apply(&mut s, Command::OpenNewGame, T);
        ui.apply(&mut s, Command::OpenSettings, T);
        ui.apply(&mut s, Command::OpenSoundSettings, T);
        assert!(matches!(view(&s, &ui, "Maia", T), View::Sound(_)));
        // Lost while its page is open: back to the list.
        ui.set_capabilities(without(&[Part::AudioOut], true));
        assert_eq!(
            row(&ui, &s, Command::OpenSoundSettings),
            (text::part_failed(EN, Part::AudioOut), false)
        );
        ui.set_capabilities(without(&[Part::AudioOut], false));
        assert_eq!(
            row(&ui, &s, Command::OpenSoundSettings),
            (text::part_absent(EN, Part::AudioOut), false)
        );
        for command in [
            Command::OpenSoundSettings,
            Command::SetSound(SoundLevel::All),
            Command::OpenVoices,
            Command::SetVoice(None),
            Command::TryVoice,
        ] {
            let applied = ui.apply(&mut s, command, T);
            assert!(!applied.preferences_changed && !applied.try_voice);
        }
        assert!(matches!(view(&s, &ui, "Maia", T), View::Settings(_)));
        assert_eq!(ui.preferences(), &prefs);
        ui.set_capabilities(everything());
        assert_eq!(
            row(&ui, &s, Command::OpenSoundSettings),
            (format!("{} · Al", text::essential(EN)), true)
        );
        ui.apply(&mut s, Command::OpenSoundSettings, T);
        assert!(matches!(view(&s, &ui, "Maia", T), View::Sound(_)));
    }

    /// Wi-Fi lost while its screens are open: they close.
    #[test]
    fn the_screens_of_a_part_lost_close() {
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        ui.apply(&mut s, Command::OpenNewGame, T);
        ui.apply(&mut s, Command::OpenSettings, T);
        ui.apply(&mut s, Command::OpenWifi, T);
        assert!(matches!(view(&s, &ui, "Maia", T), View::Wifi(_)));
        ui.set_capabilities(without(&[Part::Wifi], false));
        assert!(matches!(view(&s, &ui, "Maia", T), View::Settings(_)));
        ui.set_capabilities(everything());
        ui.apply(&mut s, Command::CloseSettings, T);
        ui.apply(&mut s, Command::OpenLichess, T);
        assert!(matches!(view(&s, &ui, "Maia", T), View::Lichess(_)));
        ui.set_capabilities(without(&[Part::Wifi], true));
        assert!(matches!(view(&s, &ui, "Maia", T), View::NewGame(_)));
    }

    /// The opening books: greyed when the card has none, and saying so when there is no card.
    #[test]
    fn without_books_or_a_card_the_book_row_is_greyed() {
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        ui.apply(&mut s, Command::OpenSettings, T);
        assert_eq!(
            row(&ui, &s, Command::OpenBooks),
            (text::no_books_on_card(EN), false)
        );
        ui.set_capabilities(without(&[Part::Card], false));
        assert_eq!(
            row(&ui, &s, Command::OpenBooks),
            (text::part_absent(EN, Part::Card), false)
        );
    }

    /// Without an e-board link, Home's card and the set-up screen say so, rather than to plug
    /// the board in; Home has no way to the set-up screen then.
    #[test]
    fn without_an_eboard_link_home_and_the_set_up_screen_say_why() {
        let mut s = Session::new(Settings::default());
        s.on_board_lost(T);
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        let card = |ui: &Ui, s: &Session| {
            let View::Home(v) = view(s, ui, "Maia", T) else {
                panic!("Home")
            };
            assert!(!v.can_set_up);
            v.set_up
        };
        let hint = |ui: &mut Ui, s: &mut Session| {
            ui.apply(s, Command::SetUpPieces, T);
            let View::SetUp(v) = view(s, ui, "Maia", T) else {
                panic!("the set-up screen")
            };
            ui.apply(s, Command::Home, T);
            v.hint
        };
        assert_eq!(card(&ui, &s), text::board_disconnected(EN));
        assert_eq!(hint(&mut ui, &mut s), text::board_lost_set_up(EN));
        for (failed, why) in [
            (false, text::part_absent(EN, Part::Eboard)),
            (true, text::part_failed(EN, Part::Eboard)),
        ] {
            ui.set_capabilities(without(&[Part::Eboard], failed));
            assert_eq!(card(&ui, &s), why);
            assert_eq!(hint(&mut ui, &mut s), why);
        }
    }

    /// Lichess's help to the analysis is asked only with the network; the tree is read anyway.
    #[test]
    fn no_question_to_lichess_without_the_network() {
        use femtochess_core::board::{Orientation, codes_from_board};
        use femtochess_core::commands::Mode;
        use femtochess_core::shakmaty::{Board, Color};
        let mut s = Session::new(Settings {
            mode: Mode::Analysis,
            ..Settings::default()
        });
        s.on_board(
            &codes_from_board(&Board::new(), Orientation::WhiteBottom),
            T,
        );
        assert_eq!(s.human(), Color::White);
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        let id = s.analysis_id().expect("an analysis");
        assert!(matches!(
            ui.on_analyze(&s, id),
            Some(OnlineRequest::Analyse { .. })
        ));
        ui.set_capabilities(without(&[Part::Wifi], false));
        assert_eq!(ui.on_analyze(&s, id), None);
    }
}
