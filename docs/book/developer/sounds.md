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
