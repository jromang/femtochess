"""The reference's checkpoints, at the revisions FemtoChess's files were made from."""

import sys
from pathlib import Path

from maia3.model_registry import ModelSpec, resolve_checkpoint_path

sys.path.append(str(Path(__file__).resolve().parents[1]))
from femtotools import verify

# By model: the revision of its repository on Hugging Face, and the checkpoint's SHA-256.
PINNED = {
    "maia3-5m": (
        "b6559de2398d7140b985f28fd2c19fb5e47ddabe",
        "ba14208b2992d85502f5fb501934abf6aaaeb355e9f3fdf90e326911f562524f",
    ),
    "maia3-23m": (
        "51a0145a8178046f7de23119160b136672deeb2b",
        "bce6cd1af5f0399ac7eed33fabb7a6a2ef6193662c2740f262bf93af7bfb3569",
    ),
    "maia3-79m": (
        "a107d6ceb7b298cb04ae1da4edffe2939858b894",
        "3fc6181d5db789b45a15305732148757ae74efa3e0028e81ba335b462dac45c2",
    ),
}


def checkpoint(spec: ModelSpec) -> str:
    """The file of a model's checkpoint, downloaded once and checked."""
    if spec.name not in PINNED:
        raise SystemExit(f"{spec.name}: no pinned checkpoint (tools/maia3/checkpoints.py)")
    revision, sha256 = PINNED[spec.name]
    path = resolve_checkpoint_path(spec, revision=revision)
    verify(Path(path), sha256)
    return path
