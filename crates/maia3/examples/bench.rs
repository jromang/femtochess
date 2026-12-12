//! Times the forward pass: `cargo run --release -p femtochess-maia3 --example bench -- FILE [N]`.

use std::time::Instant;

use femtochess_maia3::encode::{PLANES, SQUARES, encode};
use femtochess_maia3::model::Model;
use shakmaty::Chess;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let path = args.next().ok_or("usage: bench FILE.safetensors [N]")?;
    let n: u32 = args.next().map_or(Ok(50), |s| s.parse())?;
    let model = Model::read_from(&mut std::io::BufReader::new(std::fs::File::open(&path)?))?;
    let mut ws = model.workspace();
    let mut tokens = vec![0.0; SQUARES * PLANES * model.config().history];
    encode(&[Chess::default()], model.config().history, &mut tokens);
    model.forward(&tokens, 1500.0, 1500.0, &mut ws);
    let start = Instant::now();
    for _ in 0..n {
        model.forward(&tokens, 1500.0, 1500.0, &mut ws);
    }
    let ms = start.elapsed().as_secs_f64() * 1000.0 / f64::from(n);
    println!("{path}: {ms:.1} ms per forward pass (one thread)");
    Ok(())
}
