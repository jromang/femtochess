//! Times Gaia's searches: `cargo run --release -p femtochess-gaia --example searches -- NETWORK
//! [DEPTH]`. The same positions, depth and network always give the same nodes.

use std::path::Path;
use std::time::Instant;

use femtochess_gaia::Gaia;
use femtochess_gaia::kernels::POSITIONS;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let path = args.next().ok_or("usage: searches NETWORK [DEPTH]")?;
    let depth: u32 = args.next().map_or(Ok(12), |s| s.parse())?;
    let mut gaia = Gaia::new(Path::new(&path))?;
    let mut nodes = 0;
    let start = Instant::now();
    for fen in POSITIONS {
        let (_, searched) = gaia.nodes_to_depth(fen, depth).ok_or("no search")?;
        nodes += searched;
    }
    let seconds = start.elapsed().as_secs_f64();
    println!(
        "{nodes} nodes to depth {depth} in {seconds:.2} s: {:.0} nodes a second",
        nodes as f64 / seconds
    );
    Ok(())
}
