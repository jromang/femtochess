"""Converts a Maia-3 PyTorch checkpoint to safetensors for FemtoChess.

The architecture goes into the file's metadata, so the Rust side needs nothing else. The
attention-bias matrix shared by all blocks is stored once (the checkpoint repeats it in every
block); tensors keep PyTorch's names and layouts (Linear weights are (out, in), row-major).

    uv run python convert.py --model maia3-5m --out ~/.cache/femtochess/maia3-5m.safetensors
"""

import argparse
from pathlib import Path

import torch
from maia3.model_registry import resolve_checkpoint_path, resolve_model_spec
from safetensors.torch import save_file

# Architecture keys written to the metadata (all values are strings in safetensors).
CONFIG_KEYS = (
    "history",
    "dim_emb",
    "dim_vit",
    "head_hid_dim",
    "num_blocks",
    "num_heads",
    "mlp_ratio",
    "gab_gen_size",
    "gab_per_square_dim",
    "gab_intermediate_dim",
    "use_rms_norm",
    "omit_qkv_biases",
    "activation",
    "include_time_info",
)


def load_state_dict(path: str) -> dict[str, torch.Tensor]:
    ckpt = torch.load(path, map_location="cpu", weights_only=True)
    state = ckpt["model_state_dict"] if "model_state_dict" in ckpt else ckpt
    return {k.replace("smolgen", "gab"): v for k, v in state.items() if torch.is_tensor(v)}


def main() -> None:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument(
        "--model", default="maia3-5m", help="Maia-3 alias: maia3-5m, maia3-23m, maia3-79m"
    )
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()

    spec = resolve_model_spec(args.model)
    cfg = spec.config
    state = load_state_dict(resolve_checkpoint_path(spec))

    unsupported = [
        k for k in ("use_relative_bias", "use_absolute_pe", "include_time_info") if cfg.get(k)
    ]
    if unsupported or not cfg.get("use_gab") or cfg.get("activation") != "gelu":
        raise SystemExit(f"unsupported architecture options: {unsupported or cfg}")

    shared = state.pop("gab_shared_weight")
    for name in [k for k in state if k.endswith(".self_attn.gab_weight")]:
        if not torch.equal(state.pop(name), shared):
            raise SystemExit(f"{name} differs from the shared attention-bias matrix")
    state["gab_shared_weight"] = shared

    tensors = {k: v.to(torch.float32).contiguous() for k, v in sorted(state.items())}
    metadata = {"format": "femtochess-maia3", "version": "1", "model": spec.name}
    metadata.update(
        {k: str(cfg[k]).lower() if isinstance(cfg[k], bool) else str(cfg[k]) for k in CONFIG_KEYS}
    )

    args.out.parent.mkdir(parents=True, exist_ok=True)
    save_file(tensors, args.out, metadata=metadata)
    params = sum(t.numel() for t in tensors.values())
    print(f"{spec.name}: {len(tensors)} tensors, {params / 1e6:.2f} M parameters -> {args.out}")


if __name__ == "__main__":
    main()
