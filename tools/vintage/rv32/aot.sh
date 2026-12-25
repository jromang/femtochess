#!/usr/bin/env bash
# Keep all ROM-derived code in a private, disposable directory.
set -euo pipefail
umask 077
here=$(cd "$(dirname "$0")" && pwd)
roms=$(realpath "${1:?pass the directory containing feagv11.zip}")
rom=$roms/feagv11.zip
[[ -r "$rom" ]] || { echo "Missing $rom" >&2; exit 1; }
work=$(mktemp -d)
echo "Local V11 experiment in $work"
unset AOT_CAPTURE AOT_DISABLE AOT_REQUIRE DECLINE_TIER2
case ${AOT_BACKEND:-region} in
    region) match="matched V11 AOT image" ;;
    direct) match="matched direct 68040 LLVM image" ;;
    *) echo "Choose AOT_BACKEND=region or direct" >&2; exit 1 ;;
esac
read -ra glib < <(pkg-config --cflags glib-2.0)
cc -shared -fPIC -O3 "${glib[@]}" "$here/aot-profile.c" -o "$work/profile.so"

# Profile only the first opening. The checked emitter also generates
# instruction counters, so it needs a separate object for replay.
capture() {
    local dir=$1 features=$2
    BENCH_FEATURES=$features bash "$here/build.sh" "$dir/build"
    FIRST_MOVE=b1a3 AOT_CAPTURE=$dir DECLINE_TIER2=1 \
        qemu-riscv32 -plugin "$work/profile.so" "$dir/build/bench" feagv11 \
        <"$rom" >"$dir/training.log" 2>"$dir/profile"
    grep -qx 'move e7e6' "$dir/training.log"
}

compile() {
    local dir=$1 features=$2
    if [[ ${AOT_BACKEND:-region} == direct ]]; then
        local flags=()
        if [[ $features == h8-check ]]; then flags+=(--checked); fi
        if [[ ${AOT_PGO:-1} == 0 ]]; then flags+=(--unweighted); fi
        python3 -B "$here/direct.py" "$dir" --training "$work/release" "${flags[@]}"
        DIRECT_DIR=$dir BENCH_FEATURES="$features,direct" \
            bash "$here/build.sh" "$dir/build"
        return
    fi
    python3 "$here/aot.py" "$dir" --training "$work/release" \
        --entries "${AOT_ENTRIES:-100}" --opt "${AOT_OPT:-O3}"
    llvm-size --format=sysv "$dir/region.o"
    AOT_OBJECT=$dir/region.o BENCH_FEATURES="$features,aot" \
        bash "$here/build.sh" "$dir/build"
}

dir=$work/release
capture "$dir" h8
compile "$dir" h8
for move in b1a3 g2g4; do
    for mode in jit aot; do
        (
            if [[ "$mode" == jit ]]; then export AOT_DISABLE=1; fi
            AOT_REQUIRE=1 python3 "$here/run.py" "$dir/build" "$roms" feagv11 \
                --first-move "$move" | tee "$dir/$mode-$move.csv"
        )
    done
    cmp <(cut -d, -f1,5 "$dir/jit-$move.csv") <(cut -d, -f1,5 "$dir/aot-$move.csv")
done

if [[ ${AOT_CHECK:-0} == 1 ]]; then
    dir=$work/check
    capture "$dir" h8-check
    compile "$dir" h8-check
    for move in b1a3 g2g4; do
        FIRST_MOVE=$move AOT_REQUIRE=1 qemu-riscv32 "$dir/build/bench" feagv11 \
            <"$rom" >"$dir/$move.log" 2>&1
        grep -x "$match" "$dir/$move.log"
        grep 'instructions checked$' "$dir/$move.log"
        grep -x "move $(tail -1 "$work/release/aot-$move.csv" | cut -d, -f5)" "$dir/$move.log"
    done
fi
