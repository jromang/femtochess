# Voice commands: the recordings and the model

The [voice commands](https://github.com/jromang/femtochess/issues/104) need real voices, mostly to
test the model. `guides/` has the page to give to a volunteer, in their language: how to record,
what to read, what to send, and their agreement.

[Deutsch](guides/de.md) · [English](guides/en.md) · [Español](guides/es.md) ·
[Français](guides/fr.md) · [Italiano](guides/it.md) · [Nederlands](guides/nl.md)

The [web page](https://jromang.github.io/femtochess/voice/) (`tools/installer/voice/`) does it all
from a phone: it shows each line, hears where it ends, goes on to the next, and makes a ZIP with
one FLAC file a line (16 kHz, mono), the answers (`session.json`) and the agreement. It sends
nothing: the volunteer attaches the ZIP to a private message.

`guides.py` writes the guides and the page's lines; change the texts there, then run
`python3 guides.py`. The page's own words are in `tools/installer/voice/texts.js`; its tests run with
`node --test tools/installer/voice/test.mjs`.

## Collecting

- **They come forward in a topic of the [forum](https://femtochess.discourse.group/)**; answer each
  with a private message, to which they reply with their files. New members cannot write one
  first, only reply. The forum must accept audio files (m4a, mp3, ogg…), six a message, and
  takes 10 MB a file at most.
- **The page draws a list of moves** (A, B, C or D). Give one, in turn, to those who use the written
  guide, so that all four are read. In each one, every file letter and every digit comes three
  times, and every radio word once.
- **Look for different voices**: women, men, children, accents, phones. About ten people a
  language, two to four for the first try in French.
- **Decide at once who is for the tests**, about ten a language, before listening to anything.
  Their recordings never train the model: it would be tested on voices it knows.
- **No agreement, no use.** Keep the message with the files. Someone who changes their mind: delete
  their files, and train the next model without them.
- **Never commit a recording** to this repository, and keep the names of the volunteers apart from
  the files, which only bear their nickname.

## Checking the sound

```sh
uv run tools/voice-commands/check.py fr-nickname-A.zip      # a ZIP of the page
uv run tools/voice-commands/check.py /media/card/voice/001  # a reading of the board's recorder
```

It gives the voice's level over the room's, the tones in the silence, and the lines to look at:
clipped, quiet, noisy, or cut at an end.

## With the board's own microphones

On the CoreP4X, **Settings › Lend your voice** (`crates/voice-recorder`) does as the web page, in
the device's language: the same lines, the same questions, and the same ZIP, in `voice/` on the SD
card. The board restarts for it (`boards/corep4x/src/recorder.rs`): its microphones need the
internal RAM that the application takes. No keyboard, so a number stands for the nickname:
"board-3F7A".

`cargo run -p femtochess-sim --bin femtochess-voice -- OUT fr [FOLDER]` runs it without a board, on
a folder of WAV files or on a tone, and saves its screens.

## Training the model

A small network of our own for each language, trained on a PC's processor: about an hour, no
graphics card. The sounds stay in a private folder (`VOICES`), out of this repository, and are used
as they are: no noise, echo or change of speed is added to them.

```sh
uv run tools/voice-commands/open_sounds.py VOICES/open fr           # real words and talk, CC BY 4.0
uv run tools/voice-commands/train.py VOICES fr MODEL.pt             # trains
uv run tools/voice-commands/train.py VOICES fr MODEL.pt --int8 --talk --test fr-nickname-A.zip
```

- **Synthetic voices** are in `VOICES/synthetic`, a WAV file a phrase. `sources.jsonl` has a line for
  each: the `file` (`fr/VOICE/dame.wav`), the `text` said and the `voice`, so that a source can be
  taken out. `tests.txt` lists the voices, one a line, from which four a language are drawn to be
  kept out of the training. Each voice says every word and command of `lines.json`, and some two
  hundred moves of its own. A file that came out silent is left out.
- **Real people** come from [MSWC](https://huggingface.co/datasets/MLCommons/ml_spoken_words)
  (single words) and [FLEURS](https://huggingface.co/datasets/google/fleurs) (sentences that are not
  for the board, some to train, others to count the false alarms).
- **The test** plays positions at random and asks which of the legal moves and commands was said.
  `--int8` tests the model as the board would hold it, in 8 bits.

The device understands with its own code, `crates/voice-commands`. This writes its file, which goes
to the card, and measures that code on phrases never trained on: what it understands at once, what
it asks about, what it takes for a command in ordinary talk.

```sh
uv run tools/voice-commands/train.py VOICES fr MODEL.pt --export fr.bin
uv run tools/voice-commands/train.py VOICES fr MODEL.pt --sounds FOLDER --test fr-nickname-A.zip
cargo run --release -p femtochess-voice-commands --example measure -- fr fr.bin FOLDER
```
