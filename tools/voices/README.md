# Voices: PicoChess's, for FemtoChess

FemtoChess says the moves with the voices of [PicoChess](https://github.com/JohanSjoblom/picochess):
people who recorded the words of a move and the device's messages in their language, one Ogg
Vorbis file each (`talker/voices/<lang>/<voice>/`). `convert.py` turns each voice into a pack as
`crates/audio/src/voice.rs` reads it: one Ogg Opus stream holding every clip end to end, 120 ms
apart, and a JSON index of each clip's start and end (`voices/<lang>-<voice>.opus` and `.json` on
the card).

```sh
cd tools/voices
uv run convert.py --work ~/scratch/voices --out ~/scratch/voices-out   # all the packs, a few minutes
uv run convert.py --work ~/scratch/voices --out DIR --voices nl-dirkjan,en-al --no-pico
./import.sh ~/scratch/voices-out ~/.local/share/femtochess/sd [nl en de es fr it]
cargo run -p femtochess-sim --bin femtochess-sounds -- --say nl-dirkjan --out nl-dirkjan.wav
```

It needs [uv](https://docs.astral.sh/uv/) and ffmpeg with libopus and soxr. It downloads PicoChess
at a pinned commit (`COMMIT`, one tarball from GitHub, about 190 MB) into the work folder, never
into the repository; the packs are never committed either (they go to the card, or to the SD pack's
dataset). Python rather than Rust: ffmpeg does the decoding, resampling, filtering and Opus
encoding (libopus, as for rookstudio's packs), numpy the measures, and the tool runs by hand.

## What it does

1. Reads each clip with ffmpeg: mono, resampled to 24 kHz (soxr), high-passed at 70 Hz.
2. Finds the recordings voices share under one name (decoded, cross-correlation over 0.95):
   PicoChess copied some voices' clips into others (below).
3. Cleans each clip: its loudness brought to -18 dBFS of RMS over its loud part (the 10 ms frames
   within 20 dB of its loudest; rookstudio's packs measure -17 to -19 so), its peak to at most
   -1 dBFS; trimmed of the silence at its ends (40 dB under its loudest 10 ms, or just above its
   noise), keeping 20 ms before the sound and 40 ms after, faded in and out over 8 ms.
4. Makes each clip id of `voice.rs` from PicoChess's clips (the table below), each with 20 ms of
   silence before and 80 ms after: the words of a sentence are 160 ms apart.
5. Keeps every other clip of the voice as `pico.<name>`, its PicoChess name in lower case
   (`pico.newgame`, `pico.picotutor_best_move`, `pico.t_knight`…), for the tutor and the device's
   messages later, but not, in a voice of another language, a recording an English voice has too
   (PicoChess's English stand-ins: 86 clips of each Spanish and French voice); the sounds that are
   not speech (`set_pieces_sound`, `picotutor_notify`) are kept everywhere. Misspelt files are kept
   under the right name (`gane_result_unknown`, `altmoves_on.ogg.ogg`). Clips of the same sound
   share one range of the stream (a square's `.mid` and `.end`, Luigi's `t_` words).
6. Encodes the stream with libopus at 24 kbit/s, `voip` (rookstudio's settings) and writes the
   index: `version` 1, `language`, `voice` (PicoChess's folder), `name` (shown), `gender`, `checked`,
   `gap_ms`, `source` (PicoChess, its commit, the folder), `shared` and `clips`.

- `gender`: from the median pitch of the voice's own words and comments (autocorrelation): a man's
  under 160 Hz, a woman's over 190 Hz; between them, or when little of the voice is voiced, from
  the spacing of its first four formants (LPC), the length of the vocal tract: a woman's over
  1200 Hz (13 cm), a man's under (17 cm).
- `checked`: true. People recorded the words in their own language, and PicoChess has said them for
  years; what the tool adds is the joins.
- `shared`: the ids whose recording PicoChess also has in other voices' folders, so perhaps
  another speaker's.

## The clips

| Ids | From PicoChess's clips |
|---|---|
| `sq.e4.mid`, `sq.e4.end` | `e` then `4`, 30 ms apart: one word (both forms are the same sound) |
| `file.e`, `rank.4` | `e`, `4` |
| `piece.K` … `piece.N` | `king`, `queen`, `rook`, `bishop`, `knight` |
| `takes`, `check`, `mate` | `takes`, `check`, `checkmate` |
| `castle_short.*`, `castle_long.*` | `castlekingside`, `castlequeenside` |
| `en_passant.*` | `enpassant` |
| `promo.Q.*` … `promo.N.*` | `promote` then the piece, 160 ms apart, as PicoChess says `e8=Q`: "e8, promote, queen" |
| `white_wins`, `black_wins`, `draw`, `stalemate` | `whitewins`, `blackwins`, `draw`, `stalemate` |
| `material`, `repetition` | `material` (or `repetition`) then `draw`, 400 ms apart, as PicoChess's talker says them |
| `white_time`, `black_time` | `timelost`, as PicoChess says "time lost", then who wins |
| `white_resigns`, `black_resigns` | empty: PicoChess says only who wins |
| `fifty`, `agreed` | `draw`: no clip says the fifty-move rule (`75moves` is the 75-move rule) or an agreement |
| `minute`, `seconds` | empty: no clip says the time left (rookstudio's clock calls, "One minute left", "Ten seconds"; FemtoChess does not ask for them yet) |

An empty clip (its start is its end) says nothing: `voice.rs` leaves it out of the sentence. Old
Man has no `material`, `repetition` or `timelost`: `draw`, `draw` and nothing.

## The voices

| Pack | Name | Gender | Pitch, formants | Size | Without `pico.*` |
|---|---|---|---|---|---|
| `nl-christina` | Christina | f | 205 Hz, 1294 Hz | 883 KB | 349 KB |
| `nl-dirkjan` | Dirk-Jan | m | 116 Hz, 1008 Hz | 803 KB | 295 KB |
| `nl-henri` | Henri | m | 114 Hz, 1201 Hz | 828 KB | 315 KB |
| `en-al` | Al | m | 118 Hz, 1015 Hz | 824 KB | 300 KB |
| `en-boris` | Boris | m | (22 % voiced), 949 Hz | 2.6 MB | 266 KB |
| `en-christina` | Christina | f | 178 Hz, 1284 Hz | 851 KB | 340 KB |
| `en-daniel` | Daniel | m | 114 Hz, 1029 Hz | 746 KB | 302 KB |
| `en-dmitri` | Dmitri | m | 127 Hz, 1015 Hz | 5.6 MB | 284 KB |
| `en-james` | James | m | 136 Hz, 1082 Hz | 882 KB | 363 KB |
| `en-maurice` | Maurice | m | 182 Hz, 1042 Hz | 3.7 MB | 249 KB |
| `en-oldman` | Old Man | m | 100 Hz, 1110 Hz | 854 KB | 380 KB |
| `de-christina` | Christina | f | 200 Hz, 1300 Hz | 962 KB | 382 KB |
| `de-gust` | Gust | m | 127 Hz, 1107 Hz | 798 KB | 287 KB |
| `de-janniclas` | Jan-Niclas | f | 222 Hz, 1234 Hz | 886 KB | 311 KB |
| `de-young_man` | Mann | m | (23 % voiced), 1160 Hz | 841 KB | 254 KB |
| `es-christina` | Christina | f | 170 Hz, 1256 Hz | 457 KB | 375 KB |
| `es-santiago` | Santiago | m | 138 Hz, 1044 Hz | 360 KB | 297 KB |
| `fr-christina` | Christina | f | 200 Hz, 1289 Hz | 387 KB | 314 KB |
| `it-christina` | Christina | f | 167 Hz, 1292 Hz | 1.0 MB | 392 KB |
| `it-luigi` | Luigi | m | 140 Hz, 1091 Hz | 848 KB | 294 KB |

All of them: 25.2 MB, 6.3 MB without `pico.*`. Boris's, Dmitri's and Maurice's packs are 11.2 MB
more with it, most of it their comments (`pico.f_*`: 218, 913 and 419 clips). A pack is opened by
reading every Ogg page's header, one a second of sound: about 300 for most packs (rookstudio's
had 170), 890, 1250 and 1890 for Boris, Maurice and Dmitri.

Jan-Niclas measures as a high voice (222 Hz, a 13.9 cm vocal tract): a woman's or a child's, though
the name is a man's. Left out: `glados` and `hal9000` (imitations of fictional characters),
`beeper` (beeps), and `dmitri_pico` and `maurice_pico`: their words and messages are Christina's
English recordings (as are `hal9000`'s), with Dmitri's and Maurice's comments, which `en-dmitri`
and `en-maurice` have.

### Recordings shared between voices

PicoChess copied some voices' clips into others; the packs keep them, and say so in `shared`.

- Dmitri's `check`, `checkmate`, `promote`, `enpassant`, `draw`, `stalemate`, `blackwins`,
  `material`, `repetition` and `timelost`, Maurice's `castlekingside`, `enpassant`, `promote`,
  `whitewins`, `blackwins`, `material`, `repetition` and `timelost` are English Christina's (a
  woman's pitch): in their moves, check, mate, promotions, castling and en passant are said by
  another voice. The German Mann's `promote`, `whitewins`, `blackwins`, `material`, `repetition`
  and `timelost` are German Christina's.
- The tutor's words and messages (`t_*`, `picotutor_*`, and others added with PicoChess 3) are one
  recording per language, in every voice of it: the English `t_` words are Daniel's `a` … `h`,
  `1` … `8`, pieces, `takes` and `check`, the German ones Gust's, the Italian ones Luigi's (the
  Dutch ones are none of the Dutch voices' words).
- The Spanish and French voices have English recordings of those messages (Daniel's, in a man's
  voice): left out of their packs.
- Dmitri's `f_poem14.ogg` cannot be read: left out.

## Credits

The voices were recorded for PicoChess by its contributors: PicoChess's `AUTHORS` names Alan
Cooper, Christina ten Thij-Mucciaccio, Jan-Niclas Hartl, Luigi Vogliobene, Santiago Torres and
DirkJan Dekker for its voices, and its changelog adds Daniel, Boris and Gust in version 3.0.
