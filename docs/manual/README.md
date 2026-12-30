# Four-page quick guides

The guides cover the touchscreen languages in `crates/i18n/locales`. Each
translation uses three pictures from a fresh simulator game with Turochamp.
The empty card and isolated preferences keep personal information out of
the PDFs. No ROMs, downloaded engines or network connections are needed.

Use Python 3.11 or later, Typst 0.15.1, Netpbm (`pnmtopng`) and Poppler
(`pdfinfo`). From the root of the repository, run

```sh
cargo build --locked -p femtochess-sim --bin femtochess-sim
python3 tools/manuals.py --sim target/debug/femtochess-sim
```

The build checks every language and stops if a guide exceeds four pages.
The files in `target/manuals/docs/` can also be copied into `docs/` on a
microSD card. Check the pictures against the examples in the text whenever
the simulator's scripted game changes.

The Quick guides workflow builds the PDFs for review. A stable release
builds them from its tag, attaches them to the release and offers them
in the web installer's card and ZIP downloads. A page refresh uses the
PDFs attached to that same stable tag. Older releases without the guides
keep their original catalogue.

For a local installer test, copy the PDFs to `site/manuals/` and the
original `tools/installer/sd-pack.json` to `site/` in a staging directory.
Run `python3 tools/manuals.py --site site` there with the script's path
adjusted to the checkout. The command checks the PDFs and adds one optional
item with their sizes and hashes. The catalogue for signed device updates
and the card's update record contain only the regular pack items.
