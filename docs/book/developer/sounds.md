# Sounds and voices

Sounds are synthesised in code (`crates/audio`).

The moves are said aloud by the voices of [PicoChess](https://github.com/JohanSjoblom/picochess),
recorded by its contributors in Dutch, English, German, Spanish, French and Italian.
`tools/voices/convert.py` makes them into packs (`voices/nl-dirkjan.opus` and its index, about
800 KB a voice: see [tools/voices](https://github.com/jromang/femtochess/blob/main/tools/voices/README.md)) and `tools/voices/import.sh PACKS
~/.local/share/femtochess/sd` copies them to the card; each sentence decodes only its clips
(pure-Rust `opus-pure`). Settings › Voice lists the card's voices of the screens' language by
their names, and the voice follows the language; `--voice nl-dirkjan` picks one (an older `en-m`
or `fr-f` becomes the card's first voice of that language and gender), and
`cargo run -p femtochess-sim --bin femtochess-sounds -- --say nl-dirkjan` lets you hear it. By default only what needs attention is heard
(the engine's move, check, a wrong board, the end of the game); `--sounds all` adds every move,
`--sounds off` silences them. `cargo run -p femtochess-sim --bin femtochess-sounds -- --play`
plays each sound in turn.

## The voice commands

The player says a move, a question or an order at a touch of the microphone's button (#104). Everything
is done on the device:

| Part | Where |
|---|---|
| The microphones, opened while they are needed | `femtochess_platform::Microphone` |
| Where the phrase starts and ends | `femtochess_audio::listen` |
| The phrases possible now, and which one was said | `crates/voice-commands` |
| The thread that understands | `crates/app/src/hearing.rs` |
| What is done of it, and the screens | `crates/ui-model/src/spoken.rs` |

A small network for each language, `voice-commands/fr.bin` on the card (about 410 KB, from
[jromanghf/femtochess-voice-commands](https://huggingface.co/jromanghf/femtochess-voice-commands)), tells which
words were said, every 30 ms. The answer is then the likeliest of the phrases possible: the ways to say
each legal move, and the orders. Two moves that are close are asked about; a phrase no likelier than
silence is not understood. The words come from `tools/installer/voice/lines.json`, which the recording
page and the training use too. [tools/voice-commands](https://github.com/jromang/femtochess/blob/main/tools/voice-commands/README.md)
says how a network is trained and measured.

Without an e-board, the player's voice leads the game started from New game: the opponent's move is on
the board as soon as it is chosen. An e-board plugged in takes the game up once its pieces show it. With
one, the voice gives orders only.

The simulator listens to the PC's microphone. `--microphone FILE.wav` gives it a recording instead, heard
from its start at each touch.
