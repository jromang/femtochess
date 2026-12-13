#!/bin/sh
# Puts rookstudio's voices on the card: each <lang>-<voice>.opus of rookstudio's gui/assets/voices
# becomes voices/<lang>-<voice>.wav (16-bit mono PCM at 24 kHz, read clip by clip by the board,
# which needs no decoder) beside its .json index, copied as is.
#
#   tools/voices/import.sh ~/repos/rookstudio ~/.local/share/femtochess/sd [en fr de]
#
# The voices were made by rookstudio's tools/voices/make_voices.py (Qwen3-TTS, Apache-2.0).
set -eu
rookstudio="${1:?usage: import.sh ROOKSTUDIO_DIR SD_FOLDER [LANG...]}"
card="${2:?usage: import.sh ROOKSTUDIO_DIR SD_FOLDER [LANG...]}"
shift 2
langs="${*:-en fr de}"
command -v ffmpeg >/dev/null || { echo "ffmpeg is needed" >&2; exit 1; }
src="$rookstudio/gui/assets/voices"
mkdir -p "$card/voices"
for lang in $langs; do
    for voice in m f; do
        name="$lang-$voice"
        if [ ! -f "$src/$name.opus" ] || [ ! -f "$src/$name.json" ]; then
            echo "$name: not in $src" >&2
            continue
        fi
        ffmpeg -loglevel error -y -i "$src/$name.opus" -ac 1 -ar 24000 -c:a pcm_s16le \
            -map_metadata -1 "$card/voices/$name.wav"
        cp "$src/$name.json" "$card/voices/$name.json"
        echo "$name -> $card/voices/$name.wav ($(du -h "$card/voices/$name.wav" | cut -f1))"
    done
done
