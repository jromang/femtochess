#!/bin/sh
# Downloads the opening names of lichess-org/chess-openings (CC0) and writes them as one file,
# books/openings.tsv, on the card: ./fetch.sh ~/.local/share/femtochess/sd
set -eu
card="${1:?usage: fetch.sh SD_FOLDER}"
base="https://raw.githubusercontent.com/lichess-org/chess-openings/master"
mkdir -p "$card/books"
out="$card/books/openings.tsv"
tmp="$out.tmp"
printf 'eco\tname\tpgn\n' > "$tmp"
for part in a b c d e; do
    curl -sfL "$base/$part.tsv" | tail -n +2 >> "$tmp"
done
mv "$tmp" "$out"
echo "$(($(wc -l < "$out") - 1)) openings -> $out"
