//! Compare the manual copy with the engine held at the guided position.
use crate::support::{
    play::{Find, engine_at},
    roms,
};
use femtochess_engines::panel::{Display, Failure, Input};
use shakmaty::{Chess, Position};

#[test]
#[ignore = "needs the Primo and Diablo ROMs"]
fn levels_held_keys_and_reset_leave_the_guided_reply_alone() {
    for (set, level) in [("nprimo", "10"), ("diablo68", "a1")] {
        let rom = roms::load(set);
        let mut engine = engine_at(&rom, level);
        let start = Chess::default();
        let mut panel = engine.open_panel(&start).expect("a control panel");
        let first = panel.step(Input::Refresh).expect("initial LCD");
        let index = first
            .keys
            .iter()
            .position(|&id| id == "key-level")
            .expect("level key");
        assert_eq!(
            panel.step(Input::Up).expect_err("no key down"),
            Failure::Key
        );
        panel.step(Input::Down(index)).expect("press level");
        assert_eq!(
            panel.step(Input::Down(index)).expect_err("key held"),
            Failure::Key
        );
        panel.step(Input::Refresh).expect("hold");
        let shown = panel.step(Input::Up).expect("release").display;
        assert_ne!(shown, first.display, "{set}");
        assert!(matches!(
            (&shown, set),
            (Display::Digits(_), "nprimo") | (Display::Lines(_), "diablo68")
        ));
        panel.step(Input::Level(2)).expect("second level");
        panel.step(Input::Reset).expect("new game on the copy");
        panel.step(Input::Down(0)).expect("information key");
        panel.step(Input::Up).expect("release");
        drop(panel);
        let mut position = start.clone();
        let e4 = "e2e4"
            .parse::<shakmaty::uci::UciMove>()
            .expect("UCI")
            .to_move(&position)
            .expect("legal");
        position.play_unchecked(e4);
        let history = [start, position.clone()];
        let reply = engine.find(&position, &history).expect("guided reply");
        assert_eq!(
            Some(reply),
            engine_at(&rom, level).find(&position, &history)
        );
        position.play_unchecked(reply);
        assert!(engine.open_panel(&position).is_ok());
    }
}
