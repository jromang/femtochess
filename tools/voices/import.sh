#!/bin/sh
# Puts rookstudio's voices on the card, as they are: each <lang>-<voice>.opus of rookstudio's
# gui/assets/voices (Ogg Opus, about 430 KB) and its .json index go to voices/ on the card.
#
#   tools/voices/import.sh ~/repos/rookstudio ~/.local/share/femtochess/sd [en fr de]
#
# The voices were made by rookstudio's tools/voices/make_voices.py (Qwen3-TTS, Apache-2.0).
set -eu
rookstudio="${1:?usage: import.sh ROOKSTUDIO_DIR SD_FOLDER [LANG...]}"
card="${2:?usage: import.sh ROOKSTUDIO_DIR SD_FOLDER [LANG...]}"
shift 2
langs="${*:-en fr de}"
src="$rookstudio/gui/assets/voices"
mkdir -p "$card/voices"
for lang in $langs; do
    for voice in m f; do
        name="$lang-$voice"
        if [ ! -f "$src/$name.opus" ] || [ ! -f "$src/$name.json" ]; then
            echo "$name: not in $src" >&2
            continue
        fi
        cp "$src/$name.opus" "$src/$name.json" "$card/voices/"
        echo "$name -> $card/voices/$name.opus ($(du -h "$card/voices/$name.opus" | cut -f1))"
    done
done
