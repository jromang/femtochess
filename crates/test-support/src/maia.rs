use serde_json::{Map, Value, json};

/// The architecture of [`maia_weights`], as `tools/maia3/convert.py` writes it.
const METADATA: [(&str, &str); 15] = [
    ("format", "femtochess-maia3"),
    ("version", "1"),
    ("history", "1"),
    ("dim_emb", "2"),
    ("dim_vit", "4"),
    ("head_hid_dim", "4"),
    ("num_blocks", "1"),
    ("num_heads", "2"),
    ("mlp_ratio", "2.0"),
    ("gab_gen_size", "1"),
    ("gab_per_square_dim", "0"),
    ("gab_intermediate_dim", "2"),
    ("use_rms_norm", "true"),
    ("activation", "gelu"),
    ("include_time_info", "false"),
];

/// The tensors that architecture has, and their shapes.
const TENSORS: [(&str, &[usize]); 32] = [
    ("elo_embedding_low.weight", &[1, 2]),
    ("elo_embedding_high.weight", &[1, 2]),
    ("token_projection.weight", &[4, 16]),
    ("token_projection.bias", &[4]),
    ("gab_shared_weight", &[4096, 1]),
    (
        "transformer.layers.0.self_attn.mha.in_proj_weight",
        &[12, 4],
    ),
    (
        "transformer.layers.0.self_attn.mha.out_proj.weight",
        &[4, 4],
    ),
    ("transformer.layers.0.self_attn.sm2.weight", &[2, 4]),
    ("transformer.layers.0.self_attn.sm2.bias", &[2]),
    ("transformer.layers.0.self_attn.ln1.weight", &[2]),
    ("transformer.layers.0.self_attn.ln1.bias", &[2]),
    ("transformer.layers.0.self_attn.sm3.weight", &[2, 2]),
    ("transformer.layers.0.self_attn.sm3.bias", &[2]),
    ("transformer.layers.0.self_attn.ln2.weight", &[2]),
    ("transformer.layers.0.self_attn.ln2.bias", &[2]),
    ("transformer.layers.0.linear1.weight", &[8, 4]),
    ("transformer.layers.0.linear1.bias", &[8]),
    ("transformer.layers.0.linear2.weight", &[4, 8]),
    ("transformer.layers.0.linear2.bias", &[4]),
    ("transformer.layers.0.norm1.weight", &[4]),
    ("transformer.layers.0.norm2.weight", &[4]),
    ("transformer.norm.weight", &[4]),
    ("transformer.norm.bias", &[4]),
    ("last_ln.weight", &[4]),
    ("last_ln.bias", &[4]),
    ("fc_value_hid.weight", &[4, 4]),
    ("fc_value_hid.bias", &[4]),
    ("fc_value.weight", &[3, 4]),
    ("fc_value.bias", &[3]),
    ("proj_sq_from.weight", &[4, 4]),
    ("proj_sq_to.weight", &[4, 4]),
    ("promo_bias_proj.weight", &[4, 4]),
];

/// The weights of a network of Maia-3's kind, of 17 KB: small enough for a test to make, with one
/// block, and values that mean nothing. `changed` replaces entries of its metadata, or adds some;
/// the tensors stay as they are.
pub fn maia_weights(changed: &[(&str, &str)]) -> Vec<u8> {
    let metadata: Map<String, Value> = METADATA
        .iter()
        .chain(changed)
        .map(|&(key, value)| (key.to_string(), value.into()))
        .collect();
    let mut header = Map::new();
    header.insert("__metadata__".into(), metadata.into());
    let mut data: Vec<u8> = Vec::new();
    for (name, shape) in TENSORS {
        let start = data.len();
        for n in 0..shape.iter().product::<usize>() {
            let value = ((start + n) * 37 % 101) as f32 / 101.0 - 0.4;
            data.extend(value.to_le_bytes());
        }
        let tensor = json!({
            "dtype": "F32",
            "shape": shape,
            "data_offsets": [start, data.len()],
        });
        header.insert(name.to_string(), tensor);
    }
    let header = Value::Object(header).to_string();
    let mut file = (header.len() as u64).to_le_bytes().to_vec();
    file.extend(header.as_bytes());
    file.extend(data);
    file
}
