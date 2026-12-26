#!/usr/bin/env bash
# Build outside the firmware workspace. Pass a second source tree for A/B runs: one whose machines
# are at other paths takes the build.sh and the bench.rs of its own.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(realpath "${2:-$here/../../..}")
if [[ ",${BENCH_FEATURES:-}," =~ ,(aot|direct|arm|arm-check|v5-state|v11-state), && "${BENCH_FEATURES:-}" != *h8* ]]; then
    BENCH_FEATURES="${BENCH_FEATURES},h8"
fi
if [[ -e "$1" && ! -e "$1/.vintage-rv32" && -n "$(ls -A "$1")" ]]; then
    echo "Choose an empty directory for the RV32 bench." >&2
    exit 1
fi
mkdir -p "$1/src"
touch "$1/.vintage-rv32"
cd "$1"
cp "$here/bench.rs" src/main.rs
cp "$here/jit.rs" src/jit.rs
jit_features='jit = []
jit-check = []'
if [[ "${BENCH_FEATURES:-}" == *jit* || "${BENCH_FEATURES:-}" == *h8* || "${BENCH_FEATURES:-}" == *avr* || "${BENCH_FEATURES:-}" == *sparc* ]]; then
    jit_features='jit = ["dep:libc", "femtochess-retro/m68k-jit"]
jit-check = ["jit", "dep:shakmaty", "femtochess-retro/m68k-jit-check"]'
fi
h8_features='h8 = []
h8-check = []'
if [[ "${BENCH_FEATURES:-}" == *h8* || "${BENCH_FEATURES:-}" == *avr* || "${BENCH_FEATURES:-}" == *sparc* ]]; then
    h8_features='h8 = ["jit", "na3", "femtochess-retro/h8-jit", "femtochess-retro/rv32-bench"]
h8-check = ["h8", "jit-check", "femtochess-retro/h8-jit-check"]'
fi
avr_features='avr = []
avr-check = []'
if [[ "${BENCH_FEATURES:-}" == *avr* || "${BENCH_FEATURES:-}" == *sparc* ]]; then
    avr_features='avr = ["h8", "femtochess-retro/avr-jit"]
avr-check = ["avr", "jit-check", "femtochess-retro/avr-jit-check"]'
fi
sparc_features='sparc = []
sparc-check = []'
if [[ "${BENCH_FEATURES:-}" == *sparc* ]]; then
    sparc_features='sparc = ["avr", "femtochess-retro/sparc-jit"]
sparc-check = ["sparc", "jit-check", "femtochess-retro/sparc-jit-check"]'
fi
cat > Cargo.toml <<MANIFEST
[package]
name = "vintage-rv32"
version = "0.1.0"
edition = "2024"
[workspace]
[features]
na3 = ["dep:shakmaty"]
arm = ["h8", "femtochess-retro/arm-jit"]
arm-check = ["arm", "h8-check", "femtochess-retro/arm-jit-check"]
v5-state = ["h8"]
v11-state = ["h8"]
aot = ["h8"]
direct = ["h8"]
$jit_features
$h8_features
$avr_features
$sparc_features
[dependencies]
libc = { version = "0.2", optional = true }
shakmaty = { version = "0.30", optional = true }
femtochess-retro = { path = "$root/crates/retro" }
[profile.release]
opt-level = "s"
lto = "fat"
codegen-units = 1
panic = "abort"
MANIFEST
cat > build.rs <<'RUST'
fn main() {
    if std::env::var_os("CARGO_FEATURE_AOT").is_some() {
        println!("cargo:rerun-if-env-changed=AOT_OBJECT");
        let path = std::env::var_os("AOT_OBJECT").expect("AOT_OBJECT");
        let object = std::fs::canonicalize(path).expect("AOT object file");
        println!("cargo:rerun-if-changed={}", object.display());
        println!("cargo:rustc-link-arg={}", object.display());
    }
}
RUST
# Keep the size-only profile available to reproduce older firmware builds.
if [[ "${BENCH_SIZE_ONLY:-0}" != 1 ]]; then
    cat >> Cargo.toml <<'PROFILE'
[profile.release.package.femtochess-retro]
opt-level = 3
[profile.release.package.femtochess-retro-cpu]
opt-level = 3
[profile.release.package.femtochess-retro-devices]
opt-level = 3
[profile.release.package.femtochess-m68k]
opt-level = 3
[profile.release.package.femtochess-rv32]
opt-level = 3
PROFILE
fi
read -ra glib < <(pkg-config --cflags glib-2.0)
cc -shared -fPIC "${glib[@]}" "$here/phases.c" -o phases.so
cat > linker <<'LINKER'
#!/usr/bin/env bash
exec zig cc -target riscv32-linux-musl "$@"
LINKER
chmod +x linker
export RUSTFLAGS="-C target-feature=+zba,+zbb,+zbs,+crt-static -C linker=$PWD/linker -C link-self-contained=no"
cargo +nightly-2026-10-19 build --release --features "${BENCH_FEATURES:-}" -Zbuild-std=std,panic_abort --target riscv32gc-unknown-linux-musl
# QEMU may still have the previous executable mapped for a long replay.
# Truncating it in place can deliver SIGBUS to that process.
cp target/riscv32gc-unknown-linux-musl/release/vintage-rv32 "bench.new.$$"
mv -f "bench.new.$$" bench
