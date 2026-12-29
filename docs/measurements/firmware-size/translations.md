# One indexed Zstandard archive for the translations

See [the production measurements](production.md) for the linked archive.
The experiments below describe the prototype at the study revision `1067ac8e`.

These measurements use the six complete Fluent files at `3d89bc4961da`. They
preserve comments, layout, message identifiers, variables and all UTF-8 bytes.
Desktop-only strings are already excluded by the firmware build.

| Storage for all six languages | Bytes | Saving from 621,967 |
|---|---:|---:|
| zlib level 9, independent | 151,022 | 470,945 |
| Zopfli, 15 iterations, six zlib streams | 142,352 | 479,615 |
| Zstd level 19, independent, 128 KiB window limit | 142,090 | 479,877 |
| Zstd seekable archive, six independent frames | 142,155 | 479,812 |
| Same, with a seventh frame holding a compressed 64 KiB trained dictionary | 112,607 | 509,360 |
| **Indexed archive using English as a formatted dictionary** | **101,538** | **520,429** |
| One sequential Zstd stream, 128 KiB window limit | 100,745 | 521,222 |

Figures cover storage only. The standalone Zstd trials use the CLI on stdin
and the archive trials use streaming writes with pyzstd. Small frame-size
differences reflect how the encoders receive the data. A sequential stream
requires reading earlier languages to reach a later one. It can discard those
bytes as it goes.

The [Zstandard seek table](https://github.com/facebook/zstd/blob/dev/contrib/seekable_format/zstd_seekable_compression_format.md)
holds sizes, without filenames. A fixed language order is enough here. The
first frame expands to a standard Zstd dictionary with a 160-byte header and
the entire original English file as its content. A non-English request needs
that dictionary and just its own frame. English can be retrieved from the
dictionary without parsing a second language. The compressed sizes in order
are 25,401 (dictionary including English), 15,271 (de), 15,906 (es), 15,467
(fr), 14,994 (it) and 14,434 (nl). The seek table adds 65 bytes.

A [trained dictionary](https://github.com/facebook/zstd/blob/dev/programs/README.md#dictionary-builder-in-command-line-interface)
stored verbatim also costs flash. For instance, 92,768 bytes of indexed
frames plus 65,536 bytes of dictionary is 158,304 bytes. Compressing the
dictionary itself as the first frame gives the 112,607-byte result above.
Reusing English avoids storing the shared text twice.

## Checks and memory

The archive below was read in reverse language order. A separate host probe
using the firmware's `ruzstd 0.9.1` decoded the first frame, called
`Dictionary::decode_dict`, compared its content with English, registered
the dictionary using `FrameDecoder::add_dict` and decoded each remaining
frame with `StreamingDecoder::new_with_decoder`. All 621,967 original bytes
matched. Fluent parsed each of the five translated files with 1,566 entries.

A second host probe loaded French into an exact 102,764-byte destination,
checked equality and converted it to a UTF-8 String. Valgrind Massif on
x86-64, release mode, `--time-unit=B --peak-inaccuracy=0`, peak
`mem_heap_B` before Fluent parsing, including the destination and process
overhead, excluding stack and allocator bookkeeping:

| Read path | Peak heap in bytes |
|---|---:|
| Copy plain text | 104,336 |
| miniz_oxide 0.9.1, inflate directly into destination | 104,336 |
| Independent Zstd, window log 15 | 285,307 |
| Independent Zstd, window log 17 | 394,112 |
| Zstd dictionary from the first frame, then French | 612,526 |

These are host comparisons. For the dictionary path the probe allocated
the destination first and released the dictionary input buffer after
parsing it. It retained the parsed dictionary during decoding. The decoder
copies dictionary content into its scratch buffer. Peak memory depends on
buffer lifetimes, the target and concurrent first requests. Check PSRAM,
DMA-capable memory and thread stacks on the board with the tutor running,
including a language switch from the screen while the Web interface is open.

For integration, keep the current lazy per-language initialisation. Let
Fluent own the restored String and share that resource with the bundle.
Avoid a second permanent copy for `Language::source()`. Bound reads by
the build-time sizes and verify frame lengths, checksums and UTF-8 before
use. Measure cold language loading off the interface thread, including
English fallback. A seek table can also be resolved at build time into
frame slices, avoiding a runtime archive parser.

## Reproduce the indexed archive

From `boards/corep4x` with an existing `target/`, Python 3.13,
`pyzstd==0.20.1` and `backports-zstd==1.9.0` (Zstd 1.6.0). This is
a host experiment. The firmware build has no Python dependency on pyzstd.

```python
from itertools import accumulate
from pathlib import Path
import pyzstd as z

files = sorted(Path("../../crates/i18n/locales").glob("*.ftl"))
texts = {f.stem: f.read_bytes() for f in files}
samples = [t[i : i + 2048] for t in texts.values() for i in range(0, len(t), 2048)]
english = texts.pop("en")
d = z.finalize_dict(z.ZstdDict(english, is_raw=True), samples, len(english) + 1024, 19)
assert d.dict_content.endswith(english)
options = {
    z.CParameter.compressionLevel: 19,
    z.CParameter.windowLog: 17,
    z.CParameter.checksumFlag: 1,
}
path = Path("target/languages.zst")
with z.SeekableZstdFile(path, "wb", level_or_option=options) as archive:
    archive.write(d.dict_content)
with z.SeekableZstdFile(path, "ab", level_or_option=options, zstd_dict=d) as archive:
    for source in texts.values():
        archive.write(source)
        archive.flush(archive.FLUSH_FRAME)

with z.SeekableZstdFile(path, "rb") as archive:
    recovered = archive.read(len(d.dict_content))
assert recovered == d.dict_content
offsets = accumulate(map(len, texts.values()), initial=len(recovered))
entries = list(zip(offsets, texts.values()))
with z.SeekableZstdFile(path, "rb", zstd_dict=z.ZstdDict(recovered)) as archive:
    for offset, original in reversed(entries):
        archive.seek(offset)
        assert archive.read(len(original)) == original
    print(archive.seek_table_info, path.stat().st_size)
```
