//! Maia's weights, and a pass through the network they make.
#![no_main]

use std::io::Cursor;

use femtochess_maia3::encode::{PLANES, SQUARES};
use femtochess_maia3::{Int8, LoadError, Model};
use libfuzzer_sys::fuzz_target;

fn pass(model: Result<Model, LoadError>) {
    let Ok(model) = model else {
        return;
    };
    let mut workspace = model.workspace();
    let tokens = vec![1.0; SQUARES * PLANES * model.config().history];
    model.forward(&tokens, 1500.0, 1500.0, &mut workspace);
}

fuzz_target!(|data: &[u8]| {
    pass(Model::from_safetensors(data));
    pass(Model::read_quantized(&mut Cursor::new(data), Int8::ALL));
});
