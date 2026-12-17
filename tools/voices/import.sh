#!/bin/sh
# Puts the voice packs that tools/voices/convert.py made (PicoChess's voices) on the card: each
# <lang>-<voice>.opus and its .json index go to voices/ on the card.
#
#   tools/voices/import.sh PACKS_DIR ~/.local/share/femtochess/sd [LANG...]
#
# LANG: only the packs of these languages (nl en de es fr it); all of them by default.
set -eu
packs="${1:?usage: import.sh PACKS_DIR SD_FOLDER [LANG...]}"
card="${2:?usage: import.sh PACKS_DIR SD_FOLDER [LANG...]}"
shift 2
langs="$*"
mkdir -p "$card/voices"
found=0
for sound in "$packs"/*.opus; do
    [ -f "$sound" ] || continue
    name=$(basename "$sound" .opus)
    if [ -n "$langs" ]; then
        case " $langs " in
            *" ${name%%-*} "*) ;;
            *) continue ;;
        esac
    fi
    if [ ! -f "$packs/$name.json" ]; then
        echo "$name: no index in $packs" >&2
        continue
    fi
    cp "$sound" "$packs/$name.json" "$card/voices/"
    found=$((found + 1))
    echo "$name -> $card/voices/$name.opus ($(du -h "$sound" | cut -f1))"
done
if [ "$found" -eq 0 ]; then
    echo "no packs in $packs" >&2
    exit 1
fi
