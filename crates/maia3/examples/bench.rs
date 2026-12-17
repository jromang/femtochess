//! Times the forward pass: `cargo run --release -p femtochess-maia3 --example bench -- FILE [N]
//! [--int8]`. An int8 weights file runs in int8; `--int8` quantizes an f32 file at load (#155).

use std::time::Instant;

use femtochess_maia3::encode::{PLANES, SQUARES, encode};
use femtochess_maia3::model::{Int8, Model};
use shakmaty::Chess;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let int8 = args.iter().any(|a| a == "--int8");
    let mut args = args.into_iter().filter(|a| a != "--int8");
    let path = args
        .next()
        .ok_or("usage: bench FILE.safetensors [N] [--int8]")?;
    let n: u32 = args.next().map_or(Ok(50), |s| s.parse())?;
    let mut file = std::io::BufReader::new(std::fs::File::open(&path)?);
    let read = Instant::now();
    let model = if int8 {
        Model::read_quantized(&mut file, Int8::ALL)?
    } else {
        Model::read_from(&mut file)?
    };
    let read = read.elapsed().as_secs_f64() * 1000.0;
    let mut ws = model.workspace();
    let mut tokens = vec![0.0; SQUARES * PLANES * model.config().history];
    encode(&[Chess::default()], model.config().history, &mut tokens);
    model.forward(&tokens, 1500.0, 1500.0, &mut ws);
    let start = Instant::now();
    for _ in 0..n {
        model.forward(&tokens, 1500.0, 1500.0, &mut ws);
    }
    let ms = start.elapsed().as_secs_f64() * 1000.0 / f64::from(n);
    let precision = if model.int8().any() { "int8" } else { "f32" };
    println!(
        "{path}: read in {read:.1} ms, {ms:.1} ms per forward pass in {precision} (one thread)"
    );
    Ok(())
}
