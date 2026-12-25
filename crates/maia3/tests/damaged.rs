//! Weights that are not what they say: refused, whatever they claim, before any memory is asked
//! for. The network is a made-up one.

use femtochess_maia3::model::{Int8, LoadError, Model};
use femtochess_test_support::maia_weights;

/// Loads the weights, and passes through the network once if they are taken.
fn pass(weights: &[u8]) -> Result<[f32; 3], LoadError> {
    let model = Model::from_safetensors(weights)?;
    let mut workspace = model.workspace();
    let tokens = vec![1.0; 64 * 12 * model.config().history];
    model.forward(&tokens, 1500.0, 1500.0, &mut workspace);
    Ok(workspace.value)
}

fn int8() -> Vec<u8> {
    let mut f32 = std::io::Cursor::new(maia_weights(&[]));
    let model = Model::read_quantized(&mut f32, Int8::ALL).expect("a network");
    let mut file = Vec::new();
    model.write_safetensors(&mut file).expect("written");
    file
}

/// The weights with `from` replaced by `to`, of the same length, in their header.
fn with(weights: &[u8], from: &str, to: &str) -> Vec<u8> {
    assert_eq!(from.len(), to.len());
    let at = weights
        .windows(from.len())
        .position(|w| w == from.as_bytes())
        .expect("in the header");
    let mut weights = weights.to_vec();
    weights[at..at + to.len()].copy_from_slice(to.as_bytes());
    weights
}

#[test]
fn the_small_network_passes_in_f32_and_in_int8() {
    assert!(pass(&maia_weights(&[])).is_ok_and(|value| value.iter().all(|v| v.is_finite())));
    assert!(pass(&int8()).is_ok_and(|value| value.iter().all(|v| v.is_finite())));
}

#[test]
fn an_architecture_no_network_has() {
    let sizes = [
        "history",
        "dim_emb",
        "dim_vit",
        "head_hid_dim",
        "num_blocks",
        "num_heads",
        "gab_gen_size",
        "gab_intermediate_dim",
    ];
    for size in sizes {
        for value in ["0", "4294967295", "18446744073709551615"] {
            let refused = pass(&maia_weights(&[(size, value)]));
            assert!(
                matches!(refused, Err(LoadError::Size { .. })),
                "{size} {value}: {refused:?}"
            );
        }
        assert!(pass(&maia_weights(&[(size, "-1")])).is_err());
    }
    for ratio in ["0", "-1", "NaN", "inf", "1e30"] {
        let refused = pass(&maia_weights(&[("mlp_ratio", ratio)]));
        assert!(matches!(refused, Err(LoadError::Size { .. })), "{ratio}");
    }
    assert!(matches!(
        pass(&maia_weights(&[("num_heads", "3")])),
        Err(LoadError::Heads { dim: 4, heads: 3 })
    ));
}

#[test]
fn a_header_longer_than_the_file_or_than_any() {
    let good = maia_weights(&[]);
    for length in [u64::MAX, u64::from(u32::MAX), good.len() as u64, 300_000] {
        let mut weights = good.clone();
        weights[..8].copy_from_slice(&length.to_le_bytes());
        assert!(
            matches!(pass(&weights), Err(LoadError::Read(_))),
            "{length}"
        );
    }
}

#[test]
fn tensors_that_are_not_there() {
    let good = maia_weights(&[]);
    assert!(matches!(
        pass(&good[..good.len() - 1]),
        Err(LoadError::Longer)
    ));
    // The Elo embeddings are the first two tensors, of 8 bytes each.
    let wrong = with(&good, "[8,16]", "[8,17]");
    assert!(matches!(pass(&wrong), Err(LoadError::Format(_))));
    let backwards = with(&good, "[8,16]", "[16,8]");
    assert!(matches!(pass(&backwards), Err(LoadError::Format(_))));
}

/// A tensor in int8 where the metadata does not say so: the scratch memory would lack its part.
#[test]
fn a_part_in_int8_that_the_metadata_does_not_say() {
    let good = int8();
    for part in ["blocks", "token", "gab", "policy", "value"] {
        let all = Int8::ALL.to_names();
        let left: Vec<&str> = all.split(',').filter(|&name| name != part).collect();
        // As long, a name unknown to no one.
        let mut names = left.join(",");
        names.push_str(&" ".repeat(all.len() - names.len()));
        let refused = pass(&with(&good, &all, &names));
        assert!(matches!(refused, Err(LoadError::Format(_))), "{part}");
    }
}
