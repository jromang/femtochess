#!/bin/sh
# Fetches what the vintage tools read, into DIR (default ./vintage-data):
#   DIR/src/<driver path with / as _>.cpp  MAME's chess drivers (BSD-3-Clause) and cartridge lists,
#                                          from mame-files.sha256
#   DIR/retro.ini                          Randy's catalogue for PicoChess (GPL-3.0): names, Elo
# Each file at a pinned commit, checked by its SHA-256. Usage: tools/vintage/fetch.sh [DIR]
set -eu
mame=https://raw.githubusercontent.com/mamedev/mame/e26608f19f9c8bf268453f40ec58982c82cb5cdc
randy=https://raw.githubusercontent.com/RandyR99/mame_for_picochess/5cfe4017cdfa257f60bf6c9122e11fc7e4ae2b17
retro_sha256=de48e7ec815a67db259c969b5f5de74d1097afafd8617a2844670423c278e0cb
dir=${1:-vintage-data}
here=$(dirname "$0")

# fetch URL FILE SHA256: FILE only gets its name once its hash is right.
fetch() {
  curl -fsSL --retry 6 --proto =https -o "$2.part" "$1"
  echo "$3  $2.part" | sha256sum --check --quiet -
  mv "$2.part" "$2"
}

mkdir -p "$dir/src"
while read -r sha256 path; do
  case "$path" in
    hash/*) name=${path#hash/} ;;
    *) name=$(echo "${path#src/mame/}" | tr / _) ;;
  esac
  fetch "$mame/$path" "$dir/src/$name" "$sha256"
done < "$here/mame-files.sha256"
fetch "$randy/retro.ini" "$dir/retro.ini" "$retro_sha256"
echo "fetched into $dir"
