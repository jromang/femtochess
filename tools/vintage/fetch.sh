#!/bin/sh
# Fetches what the vintage tools read, into DIR (default ./vintage-data):
#   DIR/src/<driver path with / as _>.cpp  MAME's chess drivers (BSD-3-Clause), from mame-drivers.txt
#   DIR/retro.ini                          Randy's catalogue for PicoChess (GPL-3.0): names, Elo
# Needs the GitHub CLI (gh). Usage: tools/vintage/fetch.sh [DIR]
set -eu
dir=${1:-vintage-data}
here=$(dirname "$0")
mkdir -p "$dir/src"
while read -r driver; do
  [ -n "$driver" ] || continue
  out="$dir/src/$(echo "$driver" | tr / _)"
  gh api "repos/mamedev/mame/contents/src/mame/$driver" -H "Accept: application/vnd.github.raw" > "$out"
done < "$here/mame-drivers.txt"
for list in ggm intellect02 fidel_msc; do
  gh api "repos/mamedev/mame/contents/hash/$list.xml" -H "Accept: application/vnd.github.raw" > "$dir/src/$list.xml"
done
gh api repos/RandyR99/mame_for_picochess/contents/retro.ini -H "Accept: application/vnd.github.raw" > "$dir/retro.ini"
echo "fetched into $dir"
