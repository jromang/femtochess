#!/usr/bin/env bash
# Build an isolated, unpaced 86Box. Keep machine ROMs and disks outside git.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
cd "${1:-target/dos-lab}"
sha256sum --check <<'HASHES'
9c3c52b8587dac6adbfeab566d9543d37fec554ef00c147e39deebc418fab07c  86box.tar.gz
857dcd2ebf9d3d094320154db5fb5b830acba6fb98f981a95a0ca7ab3350338b  fd.zip
db467ecf73589479777f7cec8dadcb23014499c7fca573b26b3b5bafe2fc244b  build/src/roms/machines/ami495/opt495sx.ami
2c05aae121e77d9fed92966a61421e7d61278b7357ce0d3c5bd519cfd7c2010f  build/src/roms/machines/ami495/opt495sx.mr
d8b09dd8dbd350524cfff8baf9a950dd442924c03362d8feed5d1f18bb0be4dd  build/src/roms/video/et4000/ET4000.BIN
HASHES

unzip -n fd.zip FD14LITE.img
src=86Box-6.0
# Only edit a fresh extraction. Remove host pacing, keeping pc_run's original
# cycle budget and all guest timers, and stop at the end of each requested slice.
if [[ ! -d $src ]]; then
    tar -xzf 86box.tar.gz
    sed -i '/Done with this frame, update statistics/i\    #include "control.h"' "$src/src/86box.c"
    sed -i 's/if (((debt_ns >= quantum_ns) || fast_forward) \&\& !dopause)/if (!dopause)/' "$src/src/qt/qt_main.cpp"
fi
grep -Fq '#include "control.h"' "$src/src/86box.c"
grep -Fq 'if (!dopause) {' "$src/src/qt/qt_main.cpp"
cp "$here/control.h" "$src/src/"
cp "$here/comet.h" "$src/src/cpu/"
for file in "$src"/src/cpu/386{,_dynarec}.c; do
    if ! grep -Fq '#include "comet.h"' "$file"; then
        sed -i '/opcode = fetchdat \& 0xFF;/i\                #include "comet.h"' "$file"
    fi
    grep -Fq '#include "comet.h"' "$file"
done
if ! grep -Fq 'unsigned long long comet_begin' "$src/src/86box.c"; then
    sed -i '1iunsigned long long comet_begin, comet_end, comet_first, comet_second;' "$src/src/86box.c"
fi
cmake -S "$src" -B build -G Ninja -DCMAKE_BUILD_TYPE=Release -DUSE_QT6=ON \
    -DDYNAREC=OFF -DRTMIDI=OFF -DFLUIDSYNTH=OFF -DMUNT=OFF -DSOUNDCANVAS=OFF \
    -DDISCORD=OFF -DRELEASE=ON
cmake --build build --parallel "${JOBS:-6}"
