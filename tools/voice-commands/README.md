# Voice commands: the recordings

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

The page and the guides are for phones. The board's own microphone needs recordings of its own
(step 1 of the issue), with the same lists.
