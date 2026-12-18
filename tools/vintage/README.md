# Vintage machines: the tables' tools

The vintage opponents' tables are partly generated. These scripts keep them in step when machines
are added (`crates/retro`). Python 3, no packages; `fetch.sh` needs the GitHub CLI.

1. `fetch.sh DIR`: MAME's chess drivers (`mame-drivers.txt`) and Randy's `retro.ini`.
2. `romsets.py DIR/src ROMS_DIR sets.json`: every set of those drivers, its files in MAME's
   `ROM_START` order (region, offset, size, CRC, SHA-1, `ROM_CONTINUE`…), its parent, maker and
   year, and where each file is in a folder of MAME zips (`ROMS_DIR`) by CRC.
3. `add_roms.py 'set|name|file|size|crc32|sha1|sha256' …`: adds files to the known ROMs
   (`crates/retro/src/rom.rs` `KNOWN` and `tools/installer/roms.json`).
4. `integrate.py spec.json`: adds machines to the vintage list and its level tables
   (`crates/core/src/preferences.rs`), their names (`crates/ui-model/src/text.rs`) and English descriptions
   (`crates/i18n/locales/en.ftl`) and the known ROMs' names. A spec: `{"after": "<set already in the list>", "machines": [{"set",
   "name", "detail"}…], "levels": {"CONST": {"sets": […], "rows": "level(\"a1\", Move(5)), …"}}}`.
   To share an existing level table use `{"sets": […], "reuse": "TURBO16K"}`. Translate the descriptions
   in the other locales. Register the machine's engine in `crates/retro/src/machines.rs` by hand.
5. `catalogue.py sets.json DIR/retro.ini`: writes `crates/core/src/vintage.rs` (the picker's
   family, maker, author, year and Elo of every program of the list). Its `FAMILY`, `MAKER` and
   `AUTHOR` tables correct what MAME's data does not say well.

`cargo test --release -p femtochess-retro --test machines -- --nocapture` then checks that every
machine of the registry answers from its set.
