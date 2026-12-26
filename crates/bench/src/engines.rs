//! The two networks as they play, with their real weights (`cargo xtask data` fetches them).

use std::fs::File;
use std::hint::black_box;
use std::io::BufReader;

use anyhow::Context as _;
use femtochess_gaia::kernels::POSITIONS;
use femtochess_gaia::{Gaia, NETWORK};
use femtochess_maia3::encode::{PLANES, SQUARES, encode};
use femtochess_maia3::model::Model;
use femtochess_test_support::data;
use shakmaty::Chess;

use crate::{Case, Needs};

/// Deep enough for every part of the search, and a minute or so under Valgrind.
const DEPTH: u32 = 6;

pub(crate) fn cases() -> Vec<Case> {
    let maia = |name: &str, file: &'static str| {
        Case::new(name, Needs::Data, move || {
            let path = data(file);
            let model = Model::read_from(&mut BufReader::new(File::open(path)?))?;
            let mut workspace = model.workspace();
            let history = model.config().history;
            let mut tokens = vec![0.0; SQUARES * PLANES * history];
            encode(&[Chess::default()], history, &mut tokens);
            Ok(Box::new(move || {
                model.forward(black_box(&tokens), 1500.0, 1500.0, &mut workspace);
                black_box(&workspace);
                Ok(())
            }))
        })
    };
    vec![
        maia("maia/position f32", "engines/maia3/maia3-5m.safetensors"),
        maia(
            "maia/position int8",
            "engines/maia3/maia3-5m-int8.safetensors",
        ),
        Case::new("gaia/12 searches", Needs::Data, || {
            let mut gaia = Gaia::new(&data(NETWORK))?;
            Ok(Box::new(move || {
                for fen in POSITIONS {
                    black_box(gaia.nodes_to_depth(fen, DEPTH).context("no search")?);
                }
                Ok(())
            }))
        }),
    ]
}
