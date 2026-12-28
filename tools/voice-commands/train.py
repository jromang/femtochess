# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy", "soundfile", "torch", "chess"]
# [[tool.uv.index]]
# name = "cpu"
# url = "https://download.pytorch.org/whl/cpu"
# explicit = true
# [tool.uv.sources]
# torch = { index = "cpu" }
# ///
"""Trains and tests the voice commands' model (#104) for a language, on a PC's processor.

    uv run train.py VOICES LANGUAGE MODEL.pt [--epochs N]     # trains
    uv run train.py VOICES LANGUAGE MODEL.pt --test ZIP…      # what it understands of real people
    uv run train.py VOICES LANGUAGE MODEL.pt --sounds FOLDER  # phrases for the device's code to hear
    uv run train.py VOICES LANGUAGE MODEL.pt --export FILE    # the device's file (crates/voice-commands)

What was heard of the sounds is kept beside MODEL.pt, for the next time.

VOICES is the private folder: synthetic/ (README.md says what it holds), open/ (open_sounds.py), and the
recordings of the page. The sounds are used as they are: no noise, echo or change of speed is ever added to them.

The network hears 40 bands every 10 ms and says, every 30 ms, which word has just ended (CTC, a
token a word). It only looks back: it can listen as the sound comes. Its answer is then the likeliest
of the phrases possible in the position: the legal moves, with letters or radio words, and the
commands. A few of the synthetic voices are never trained on, and tell when to stop.
"""

import argparse
import copy
import json
import os
import random
import re
import sys
import time
import zipfile
from collections import Counter, defaultdict
from collections.abc import Callable, Iterable, Iterator, Sequence
from pathlib import Path

# Threads that wait for each other by turning round are twenty times slower on a busy PC.
os.environ.setdefault("OMP_WAIT_POLICY", "PASSIVE")

import chess
import numpy as np
import soundfile
import torch
import torch.nn.functional as F
from torch import nn
from torch.nn.utils.fusion import fuse_conv_bn_eval

sys.path.insert(0, str(Path(__file__).parent))
import check

LINES = Path(__file__).parent.parent / "installer/voice/lines.json"
RATE, HOP, SIZE, BANDS = 16_000, 160, 512, 40
# What lies this far under the loudest of the phrase is not heard: the room, the microphone.
DEPTH = 3.5  # tens of dB
# Under this, on 1, the loudest of a synthetic file is silence: a voice's is over 0.1.
SILENT = 0.04
STRIDE = 3
# After the phrase, in frames of 10 ms: the network answers a little late.
TAIL = 30


# A phrase as tokens.
Phrase = tuple[int, ...]
# For each phrase, the positions where it is a legal move: every phrase possible there, and its move.
Where = dict[Phrase, list[dict[Phrase, tuple[int | None, int]]]]
# The bands of each sound, by name.
Heard = list[tuple[str, np.ndarray]]


def mel_bands() -> np.ndarray:
    top = 2595 * np.log10(1 + 7600 / 700)
    low = 2595 * np.log10(1 + 80 / 700)
    hz = 700 * (10 ** (np.linspace(low, top, BANDS + 2) / 2595) - 1)
    f = np.arange(SIZE // 2 + 1) * RATE / SIZE
    up = (f - hz[:-2, None]) / (hz[1:-1] - hz[:-2])[:, None]
    down = (hz[2:, None] - f) / (hz[2:] - hz[1:-1])[:, None]
    return np.maximum(0, np.minimum(up, down)).astype(np.float32)


MEL, WINDOW = mel_bands(), np.hanning(400).astype(np.float32)


def hear(sound: np.ndarray, rate: int) -> np.ndarray:
    """The bands of a phrase, from 0 (not heard) to 1 (the loudest)."""
    if rate != RATE:
        size = round(len(sound) * RATE / rate)
        sound = np.fft.irfft(np.fft.rfft(sound)[: size // 2 + 1], size) * size / len(sound)
    sound = np.pad(np.asarray(sound, np.float32), (200, 200))
    if len(sound) < 400:
        return np.zeros((1, BANDS), np.float32)
    frames = np.lib.stride_tricks.sliding_window_view(sound, 400)[::HOP] * WINDOW
    power = np.abs(np.fft.rfft(frames, SIZE)) ** 2 @ MEL.T
    level = np.log10(power + 1e-10)
    loudest = np.percentile(level.max(axis=1), 98)
    return np.clip((level - loudest) / DEPTH + 1, 0, 1.2).astype(np.float32)


class Words:
    """A language's words as tokens; 0 is CTC's blank."""

    def __init__(self, language: str) -> None:
        self.lines = json.loads(LINES.read_text())[language]
        self.numbers = {word: str(i + 1) for i, word in enumerate(self.lines["digits"])}
        phrases = self.lines["words"] + self.lines["commands"] + self.lines["femto"]
        self.names = ["-"] + sorted({w for p in phrases for w in self.split(p)})
        self.index = {w: i for i, w in enumerate(self.names)}
        # A knight is a chess.KNIGHT: in the order of the lines.
        self.pieces = dict(
            zip(
                (chess.KING, chess.QUEEN, chess.ROOK, chess.BISHOP, chess.KNIGHT, chess.PAWN),
                self.lines["words"][:6],
            )
        )
        self.radio, self.takes = self.lines["words"][14:22], self.lines["words"][30]

    def split(self, text: str) -> list[str]:
        text = re.sub(r"\b([a-h])([1-8])\b", r"\1 \2", text.lower())
        return [self.numbers.get(w, w) for w in re.findall(r"[^\W_]+(?:['’-][^\W_]+)*", text)]

    def tokens(self, text: str) -> list[int]:
        return [self.index[w] for w in self.split(text)]

    def square(self, square: chess.Square, radio: bool) -> str:
        file, rank = chess.square_file(square), chess.square_rank(square)
        return f"{self.radio[file] if radio else 'abcdefgh'[file]} {rank + 1}"

    def ways(self, board: chess.Board, move: chess.Move) -> list[str]:
        """The ways to say a move, that all mean it."""
        piece = board.piece_type_at(move.from_square)
        to = [self.square(move.to_square, radio) for radio in (False, True)]
        if piece == chess.PAWN and not board.is_capture(move):
            return to + [f"{self.pieces[piece]} {t}" for t in to]
        said = [f"{self.pieces[piece]} {t}" for t in to]
        if board.is_capture(move):
            said += [f"{self.pieces[piece]} {self.takes} {t}" for t in to]
            if piece == chess.PAWN:
                said += to
        return said


class Block(nn.Module):
    def __init__(self, width: int, kernel: int, dilation: int, drop: float) -> None:
        super().__init__()
        self.past = (kernel - 1) * dilation
        self.along = nn.Conv2d(
            width, width, (1, kernel), dilation=(1, dilation), groups=width, bias=False
        )
        self.across = nn.Conv1d(width, width, 1, bias=False)
        self.norms = nn.ModuleList([nn.BatchNorm1d(width), nn.BatchNorm1d(width)])
        self.drop = nn.Dropout(drop)

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        y = F.relu(self.norms[0](self.along(F.pad(x, (self.past, 0))[:, :, None])[:, :, 0]))
        return x + self.drop(F.relu(self.norms[1](self.across(y))))


class Net(nn.Module):
    def __init__(self, tokens: int, width: int = 192, drop: float = 0.15) -> None:
        super().__init__()
        self.first = nn.Conv1d(BANDS, width, 5, stride=STRIDE, bias=False)
        self.norm = nn.BatchNorm1d(width)
        self.blocks = nn.Sequential(*(Block(width, 9, d, drop) for d in (1, 1, 2, 2, 2, 2, 1, 1)))
        self.last = nn.Conv1d(width, tokens, 1)

    def forward(self, x: torch.Tensor) -> torch.Tensor:  # batch, time, bands
        x = F.pad(x.transpose(1, 2), (4, 0))
        x = self.blocks(F.relu(self.norm(self.first(x))))
        return self.last(x).transpose(1, 2).log_softmax(-1)


def length(bands: np.ndarray) -> int:
    return (len(bands) + TAIL - 1) // STRIDE + 1


def batch(sounds: Sequence[np.ndarray]) -> tuple[torch.Tensor, torch.Tensor]:
    longest = max(len(s) for s in sounds) + TAIL
    x = np.zeros((len(sounds), longest, BANDS), np.float32)
    for i, s in enumerate(sounds):
        x[i, : len(s)] = s
    return torch.from_numpy(x), torch.tensor([length(s) for s in sounds])


def voiced(bands: np.ndarray) -> float:
    """The seconds between the first and the last sound of a phrase."""
    heard = np.flatnonzero(bands.max(axis=1) > 0.3)
    return (heard[-1] - heard[0] + 1) / 100 if heard.size else 0


def remembered(path: Path, make: Callable[[], Heard]) -> Heard:
    """What make() gives, kept in a file for the next time."""
    if path.exists():
        with np.load(path, allow_pickle=False) as f:
            names, sizes, bands = f["names"], f["sizes"], f["bands"]
    else:
        found = make()
        names = np.array([n for n, _ in found])
        sizes = np.array([len(b) for _, b in found])
        bands = np.round(np.concatenate([b for _, b in found]) * 200).astype(np.uint8)
        np.savez(path, names=names, sizes=sizes, bands=bands)
    ends = np.cumsum(sizes)
    return [
        (str(n), bands[e - s : e].astype(np.float32) / 200) for n, s, e in zip(names, sizes, ends)
    ]


def hear_all(root: Path, files: Iterable[Path]) -> Heard:
    return [(str(p.relative_to(root)), hear(*soundfile.read(p, dtype="float32"))) for p in files]


def is_heard(path: Path) -> bool:
    """Not one of the silent files that a synthetic voice gives now and then: brought to the level
    of the others, its noise would be learnt as the word."""
    sound, _ = soundfile.read(path, dtype="float32")
    return np.abs(sound).max(initial=0) >= SILENT


def load_synthetic(root: Path, language: str, cache: Path) -> list[tuple[str, str, np.ndarray]]:
    """(voice, text, bands), without the words that came out cut."""
    synthetic = root / "synthetic"
    sources = [json.loads(line) for line in (synthetic / "sources.jsonl").read_text().splitlines()]
    sources = {s["file"]: s for s in sources if s["file"].startswith(language + "/")}
    heard = remembered(
        cache / f"synthetic-{language}.npz",
        lambda: hear_all(
            synthetic, [p for p in (synthetic / f for f in sources) if p.exists() and is_heard(p)]
        ),
    )
    found = [(sources[f]["voice"], sources[f]["text"], bands) for f, bands in heard]
    usual = defaultdict(list)
    for _, text, bands in found:
        usual[text].append(voiced(bands))
    kept = [f for f in found if voiced(f[2]) > 0.55 * np.median(usual[f[1]])]
    cut = Counter(f[1] for f in found if voiced(f[2]) <= 0.55 * np.median(usual[f[1]]))
    print(
        f"synthetic: {len(kept)} phrases, {len(found) - len(kept)} left out as cut: {dict(cut.most_common(8))}"
    )
    return kept


def load_open(
    root: Path, language: str, words: Words, cache: Path
) -> tuple[dict[int, list[np.ndarray]], list[np.ndarray]]:
    """Real people's words: {token: [bands]}, and other words, that are not for the board: [bands]."""
    folder = root / f"open/words/{language}"
    real, other = defaultdict(list), []
    for name, bands in remembered(
        cache / f"words-{language}.npz", lambda: hear_all(folder, sorted(folder.glob("*/*.flac")))
    ):
        word = name.split("/")[0]
        token = words.index.get(words.numbers.get(word, word))
        if token is not None:
            real[token].append(bands)
        elif word == "other":
            other.append(bands)
    return real, other


def load_talk(root: Path, language: str, part: str, cache: Path) -> list[np.ndarray]:
    folder = root / f"open/talk/{language}-{part}"
    return [
        bands
        for _, bands in remembered(
            cache / f"talk-{language}-{part}.npz",
            lambda: hear_all(folder, sorted(folder.glob("*.flac"))),
        )
    ]


def pieces(talk: list[np.ndarray], size: int = 300) -> list[np.ndarray]:
    return [t[i : i + size] for t in talk for i in range(0, max(1, len(t) - size // 2), size)]


def random_boards(count: int = 400, seed: int = 1) -> Iterator[chess.Board]:
    """The positions of games played at random."""
    chance = random.Random(seed)
    for _ in range(count):
        board = chess.Board()
        for _ in range(chance.randint(4, 90)):
            moves = list(board.legal_moves)
            if not moves:
                break
            # Captures are what a real game has more of than a random one.
            taking = [m for m in moves if board.is_capture(m)]
            board.push(chance.choice(taking if taking and chance.random() < 0.3 else moves))
        yield board


def positions(words: Words) -> Where:
    """For each phrase, some positions where it is a legal move."""
    where = defaultdict(list)
    for board in random_boards():
        possible = {}
        for move in board.legal_moves:
            for way in words.ways(board, move):
                possible.setdefault(tuple(words.tokens(way)), set()).add(
                    (board.piece_type_at(move.from_square), move.to_square)
                )
        for way in possible:
            where[way].append(possible)
    return where


def score(told: torch.Tensor, phrases: Sequence[Phrase]) -> torch.Tensor:
    """How likely each phrase (tokens) is, from what the network told of one sound."""
    lengths = torch.tensor([len(p) for p in phrases])
    joined = torch.tensor([t for p in phrases for t in p])
    many = told[:, None].expand(-1, len(phrases), -1)
    return -F.ctc_loss(
        many,
        joined,
        torch.full((len(phrases),), len(told)),
        lengths,
        reduction="none",
        zero_infinity=False,
    )


def greedy(told: torch.Tensor) -> list[int]:
    best = told.argmax(-1).tolist()
    return [t for i, t in enumerate(best) if t and (i == 0 or best[i - 1] != t)]


@torch.no_grad()
def tell(net: Net, sounds: Sequence[np.ndarray]) -> list[torch.Tensor]:
    net.eval()
    out = []
    for i in range(0, len(sounds), 64):
        x, sizes = batch(sounds[i : i + 64])
        out += [t[:n] for t, n in zip(net(x), sizes)]
    return out


def judge(
    words: Words,
    where: Where,
    told: list[torch.Tensor],
    texts: list[str],
    tries: int = 3,
    show: bool = False,
) -> str:
    """The phrases understood: word for word, and among what is possible in a position."""
    said_in_full = words.lines["commands"]
    orders = {tuple(words.tokens(c)): c for c in said_in_full[5:] + said_in_full[:2]}
    # "Give me a hint" is "hint", "I would like to take my move back" is "take back".
    for long, short in ((18, 7), (19, 8)):
        orders[tuple(words.tokens(said_in_full[long]))] = said_in_full[short]
    chance = random.Random(2)
    count, right, wrong = Counter(), defaultdict(float), []
    for t, text in zip(told, texts):
        said = tuple(words.tokens(text))
        exact = greedy(t) == list(said)
        sort = (
            "words"
            if len(said) == 1
            else "moves"
            if said in where
            else "commands"
            if said in orders
            else "rest"
        )
        if sort == "moves" and any(
            words.names[s] in [r.lower() for r in words.radio] for s in said
        ):
            sort = "moves, radio"
        count[sort] += 1
        right[sort, "exact"] += exact
        heard = " ".join(words.names[g] for g in greedy(t))
        if said in where or said in orders:
            boards = chance.choices(where[said], k=tries) if said in where else [{}]
            good = 0
            for possible in boards:
                ways = list(possible) + list(orders)
                best = ways[int(score(t, ways).argmax())]
                same = (
                    possible.get(best) == possible[said]
                    if said in possible
                    else orders.get(best) == orders[said]
                )
                good += same
                if not same:
                    wrong.append(
                        f"{text} → {' '.join(words.names[b] for b in best)} (heard: {heard})"
                    )
            right[sort, "position"] += good / len(boards)
        elif not exact:
            wrong.append(f"{text} (heard: {heard})")
    line = []
    for sort in ("words", "commands", "moves", "moves, radio", "rest"):
        if count[sort]:
            line.append(
                f"{sort} {right[sort, 'exact'] / count[sort]:.0%}"
                + (
                    f" → {right[sort, 'position'] / count[sort]:.1%}"
                    if sort in ("commands", "moves", "moves, radio")
                    else ""
                )
                + f" of {count[sort]}"
            )
    if show:
        print("\n".join("    " + w for w in dict.fromkeys(wrong)))
    return "; ".join(line)


def alarms(net: Net, words: Words, talk: list[np.ndarray]) -> None:
    """What is taken for the board in talk that is not for it, word for word."""
    told = [tuple(greedy(t)) for t in tell(net, talk)]
    hours = sum(len(t) for t in talk) / 360_000
    femto = words.index["femto"]
    letters = {words.index[w.lower()] for w in list("abcdefgh") + words.radio}
    digits = {words.index[d] for d in "12345678"}
    orders = {tuple(words.tokens(c)) for c in words.lines["commands"]}
    squares = sum(any(a in letters and b in digits for a, b in zip(t, t[1:])) for t in told)
    print(
        f'{hours:.1f} h of talk, {len(talk)} sentences: "Femto" heard {sum(t.count(femto) for t in told)} times; '
        f"{squares} sentences with a square, {sum(t in orders for t in told)} that are a command, "
        f"{sum(not t for t in told)} where nothing is heard"
    )


def fused(net: Net) -> Net:
    """The network with its normalisations inside its layers, as it is once trained."""
    net = copy.deepcopy(net).eval()
    for block in net.blocks:
        block.along = fuse_conv_bn_eval(block.along, as_2d(block.norms[0]))
        block.across = fuse_conv_bn_eval(block.across, block.norms[1])
        block.norms = nn.ModuleList([nn.Identity(), nn.Identity()])
    net.first = fuse_conv_bn_eval(net.first, net.norm)
    net.norm = nn.Identity()
    return net


def export(net: Net, language: str, words: Words, path: Path) -> None:
    """The file that crates/voice-commands reads (network.rs): the products in 8 bits, a scale an
    output, and the little that is left in 32."""

    def text(word: str) -> bytes:
        return bytes([len(word.encode())]) + word.encode()

    def numbers(x: torch.Tensor) -> bytes:
        return x.detach().numpy().astype("<f4").tobytes()

    def product(layer: nn.Module) -> bytes:
        # A row an output: for each moment heard, its bands.
        weight = layer.weight.detach().transpose(1, 2).flatten(1)
        scale = weight.abs().amax(1).clamp(min=1e-8) / 127
        small = (weight / scale[:, None]).round().numpy().astype(np.int8)
        return numbers(scale) + numbers(layer.bias) + small.tobytes()

    net = fused(net)
    out = [b"FVC1", text(language), bytes([len(words.names)]), *map(text, words.names)]
    out.append(net.first.out_channels.to_bytes(2, "little") + bytes([len(net.blocks)]))
    out.append(bytes(block.along.dilation[1] for block in net.blocks))
    out.append(product(net.first))
    for block in net.blocks:
        out.append(numbers(block.along.weight[:, 0, 0].T) + numbers(block.along.bias))
        out.append(product(block.across))
    out.append(product(net.last))
    path.write_bytes(b"".join(out))
    print(f"{path}: {path.stat().st_size / 1024:.0f} KB")


def rounded(net: Net, sounds: Sequence[np.ndarray]) -> tuple[Net, int]:
    """The network as the board would hold it: weights of 8 bits, a scale a channel, and what
    passes between the layers in 8 bits, a scale a layer, set on some sounds."""
    small = fused(net)
    layers = [m for m in small.modules() if isinstance(m, (nn.Conv1d, nn.Conv2d))]
    size = 0
    for layer in layers:
        weight = layer.weight.data
        scale = (
            weight.abs().flatten(1).amax(1).clamp(min=1e-8).view(-1, *[1] * (weight.dim() - 1))
            / 127
        )
        layer.weight.data = (weight / scale).round() * scale
        size += weight.numel() + 8 * weight.shape[0]
    most = {}
    watch = [
        m.register_forward_pre_hook(
            lambda m, x: most.__setitem__(m, max(most.get(m, 0), x[0].abs().max().item()))
        )
        for m in layers
    ]
    tell(small, sounds)
    for w in watch:
        w.remove()

    def in_8_bits(layer: nn.Module, x: tuple[torch.Tensor, ...]) -> tuple[torch.Tensor]:
        scale = most[layer] / 127
        return ((x[0] / scale).round().clamp(-128, 127) * scale,)

    for layer in layers:
        layer.register_forward_pre_hook(in_8_bits)
    return small, size


def as_2d(norm: nn.BatchNorm1d) -> nn.BatchNorm2d:
    flat = nn.BatchNorm2d(norm.num_features)
    flat.load_state_dict(norm.state_dict())
    return flat.eval()


def person(path: Path, words: Words) -> list[tuple[str, np.ndarray, int]]:
    """The phrases of a recording of the page: (text, sound, rate), without its long text and
    silence."""
    sounds, _ = check.files(path)
    with zipfile.ZipFile(path) as z:
        session = json.loads(z.read(next(n for n in z.namelist() if n.endswith("session.json"))))
    texts = {Path(line["file"]).stem: line.get("text", "") for line in session["lines"]}
    kept = []
    for name, data, read in sounds:
        text = texts.get(name)
        if text and all(w in words.index for w in words.split(text)):
            rate, samples = read(data)
            kept.append((text, samples[:, 0], rate))
    return kept


def write_sounds(options: argparse.Namespace, words: Words, kept: list[str]) -> None:
    """What crates/voice-commands/examples/measure.rs hears: phrases never trained on, each move
    with a position where it is legal, and talk that is not for the board."""
    folder, chance = options.sounds, random.Random(4)
    folder.mkdir(parents=True)
    boards = defaultdict(list)
    for board in random_boards():
        for move in board.legal_moves:
            for way in words.ways(board, move):
                boards[tuple(words.tokens(way))].append(board.fen())
    everywhere = [fen for fens in boards.values() for fen in fens[:2]]
    radio = {words.index[r.lower()] for r in words.radio}
    lines = []

    def add(kind: str, sound: np.ndarray, rate: int, fen: str, text: str) -> None:
        if rate != RATE:
            size = round(len(sound) * RATE / rate)
            sound = np.fft.irfft(np.fft.rfft(sound)[: size // 2 + 1], size) * size / len(sound)
        name = f"{len(lines)}.pcm"
        np.round(np.clip(sound, -1, 1) * 32767).astype("<i2").tofile(folder / name)
        lines.append("\t".join((kind, name, fen, text)))

    def add_phrase(who: str, text: str, sound: np.ndarray, rate: int) -> None:
        tokens = tuple(words.tokens(text))
        if tokens in boards:
            kind = "radio" if radio & set(tokens) else "letters"
            add(f"{who} {kind}", sound, rate, chance.choice(boards[tokens]), text)
        elif text in words.lines["commands"][:2] + words.lines["commands"][5:]:
            add(f"{who} orders", sound, rate, chance.choice(everywhere), text)
        elif len(tokens) == 1 and text not in words.lines["commands"]:
            # A phrase cut short: nothing to play.
            add(f"{who} words", sound, rate, chance.choice(everywhere), text)

    synthetic = options.voices / "synthetic"
    for line in (synthetic / "sources.jsonl").read_text().splitlines():
        source = json.loads(line)
        mine = source["file"].startswith(options.language + "/") and source["voice"] in kept
        if mine and is_heard(synthetic / source["file"]):
            add_phrase(
                "synthetic",
                source["text"],
                *soundfile.read(synthetic / source["file"], dtype="float32"),
            )
    for recording in options.test or []:
        for text, sound, rate in person(recording, words):
            add_phrase("real", text, sound, rate)
    talk = sorted((options.voices / f"open/talk/{options.language}-test").glob("*.flac"))
    for path in chance.sample(talk, min(300, len(talk))):
        sound, rate = soundfile.read(path, dtype="float32")
        # As long as a phrase for the board is.
        add("talk", sound[: 3 * rate], rate, chance.choice(everywhere), "-")
    (folder / "phrases.tsv").write_text("\n".join(lines) + "\n")
    print(f"{folder}: {len(lines)} phrases")


def train(options: argparse.Namespace, words: Words) -> None:
    torch.manual_seed(1)
    np.random.seed(1)
    chance = random.Random(1)
    synthetic = load_synthetic(options.voices, options.language, options.model.parent)
    everyone = sorted({v for v, _, _ in synthetic})
    listed = set((options.voices / "synthetic/tests.txt").read_text().split())
    kept_out = set(chance.sample([v for v in everyone if v in listed], 4))
    print("never trained on:", ", ".join(sorted(kept_out)))
    # A voice says two hundred moves, but each command once: these come back more often.
    often = set(words.lines["commands"] + words.lines["femto"])
    data = [
        (b, words.tokens(t))
        for v, t, b in synthetic
        if v not in kept_out
        for _ in range(4 if t in often else 1)
    ]
    seen = [(t, b) for v, t, b in synthetic if v in kept_out]
    real, other = load_open(options.voices, options.language, words, options.model.parent)
    talk = pieces(load_talk(options.voices, options.language, "dev", options.model.parent))
    print(
        "real words:",
        {words.names[t]: len(b) for t, b in sorted(real.items(), key=lambda x: -len(x[1]))},
    )
    print(
        f"{len(data)} synthetic phrases, {len(seen)} kept; {len(other)} other words, {len(talk)} pieces of talk"
    )
    net = Net(len(words.names))
    size = sum(p.numel() for p in net.parameters())
    print(f"{len(words.names) - 1} words, {size:,} weights", flush=True)
    where = positions(words)
    each = 120
    optimizer = torch.optim.AdamW(net.parameters(), lr=2e-3, weight_decay=0.02)
    steps = options.epochs * ((len(data) + each * len(real) + 2 * each * 8) // 32 + 1)
    schedule = torch.optim.lr_scheduler.OneCycleLR(
        optimizer, 3e-3, total_steps=steps + options.epochs, pct_start=0.15
    )
    start = time.time()
    for epoch in range(options.epochs):
        net.train()
        now = list(data)
        for token, sounds in real.items():
            now += [(b, [token]) for b in chance.sample(sounds, min(each, len(sounds)))]
        for silent in (other, talk):
            now += [(b, []) for b in chance.sample(silent, min(8 * each, len(silent)))]
        # Alike lengths go together: less is computed for nothing.
        now.sort(key=lambda d: len(d[0]) + chance.random() * 40)
        groups = [now[i : i + 32] for i in range(0, len(now), 32)]
        chance.shuffle(groups)
        total = 0
        for group in groups:
            x, sizes = batch([b for b, _ in group])
            told = net(x).transpose(0, 1)
            wanted = torch.tensor([t for _, ts in group for t in ts], dtype=torch.long)
            loss = F.ctc_loss(
                told, wanted, sizes, torch.tensor([len(t) for _, t in group]), zero_infinity=True
            )
            optimizer.zero_grad()
            loss.backward()
            nn.utils.clip_grad_norm_(net.parameters(), 5)
            optimizer.step()
            if schedule.last_epoch < schedule.total_steps - 1:
                schedule.step()
            total += loss.item()
        print(
            f"{epoch + 1}: loss {total / len(groups):.3f}; {(time.time() - start) / 60:.1f} min",
            flush=True,
        )
        if (epoch + 1) % 5 == 0 or epoch + 1 == options.epochs:
            print(
                "  the voices kept: "
                + judge(words, where, tell(net, [b for _, b in seen]), [t for t, _ in seen], 1),
                flush=True,
            )
            torch.save(
                {
                    "language": options.language,
                    "words": words.names,
                    "net": net.state_dict(),
                    "kept": sorted(kept_out),
                },
                options.model,
            )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("voices", type=Path)
    parser.add_argument("language")
    parser.add_argument("model", type=Path)
    parser.add_argument("--epochs", type=int, default=30)
    parser.add_argument("--int8", action="store_true", help="test it as the board would hold it")
    parser.add_argument("--export", type=Path, help="write the device's file")
    parser.add_argument("--sounds", type=Path, help="write phrases for the device's code to hear")
    parser.add_argument("--talk", action="store_true", help="count the false alarms")
    parser.add_argument("--threads", type=int, default=3)
    parser.add_argument("--test", nargs="+", type=Path)
    options = parser.parse_args()
    torch.set_num_threads(options.threads)
    words = Words(options.language)
    parts = (options.test, options.talk, options.int8, options.export, options.sounds)
    if not any(parts):
        return train(options, words)
    saved = torch.load(options.model, weights_only=True)
    net = Net(len(words.names))
    net.load_state_dict(saved["net"])
    if options.export:
        export(net, options.language, words, options.export)
    if options.sounds:
        return write_sounds(options, words, saved["kept"])
    if not any(parts[:3]):
        return
    where = positions(words)
    if options.int8:
        synthetic = load_synthetic(options.voices, options.language, options.model.parent)
        net, size = rounded(net, [b for _, _, b in random.Random(3).sample(synthetic, 500)])
        print(f"in 8 bits: {size / 1024:.0f} KB")
        out = [(t, b) for v, t, b in synthetic if v in saved["kept"]]
        print(
            "the voices kept:",
            judge(words, where, tell(net, [b for _, b in out]), [t for t, _ in out], 1),
        )
    if options.talk:
        alarms(
            net, words, load_talk(options.voices, options.language, "test", options.model.parent)
        )
    for path in options.test or []:
        phrases = [(text, hear(sound, rate)) for text, sound, rate in person(path, words)]
        print(
            path.name,
            judge(
                words, where, tell(net, [b for _, b in phrases]), [t for t, _ in phrases], 20, True
            ),
        )


if __name__ == "__main__":
    main()
