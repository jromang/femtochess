use femtochess_retro::chesster::{Machine, Model};
use femtochess_retro::follow::Hands;
use femtochess_retro::rom;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Position};

fn main() {
    let set = std::env::args().nth(1).unwrap_or_else(|| "chesster".into());
    let game = std::env::args().nth(2).unwrap_or_default();
    let model = Model::of_set(&set).expect("a set");
    let dir = std::path::PathBuf::from(std::env::var("HOME").expect("HOME"))
        .join(".local/share/femtochess/sd/engines/retro");
    let zip = std::fs::read(dir.join(format!("{set}.zip"))).expect("the set");
    let bytes = rom::load_set(&zip, &set).expect("the ROMs");
    let never = || false;
    let mut m = Machine::new(model, &bytes);
    m.new_game(&never).expect("runs");
    let mut position = Chess::default();
    let trace = |m: &mut Machine, n: usize| {
        for _ in 0..n {
            m.leds();
            m.run(0.25, &never).expect("runs");
            let glow = m.leds();
            println!(
                "{:8.2} ranks {:08b} files {:08b} {:?}",
                m.seconds(),
                Machine::rank_bits(&glow),
                Machine::file_bits(&glow),
                Machine::square(&glow)
            );
        }
    };
    let last = game.split_whitespace().count();
    for (ply, text) in game.split_whitespace().enumerate() {
        let mv = UciMove::from_ascii(text.as_bytes())
            .expect("UCI")
            .to_move(&position)
            .expect("legal");
        if ply % 2 == 0 {
            m.play(&position, mv, &never).expect("runs");
        } else if ply + 1 == last {
            // The machine's last move, step by step: its squares pressed as they are shown.
            trace(&mut m, 40);
            let shown = m.answer(&position, &never);
            println!("{ply}: {text} shown {shown:?}");
        } else {
            let shown = m.answer(&position, &never);
            println!("{ply}: {text} shown {shown:?}");
        }
        position.play_unchecked(mv);
    }
    trace(&mut m, 40);
}
