use std::fs;
use std::path::Path;

/// ESP-IDF's calls that write eFuses. FemtoChess never writes an eFuse (README, "eFuses"): the
/// build fails if one of them appears in our code or in the components we build.
const EFUSE_WRITES: &[&str] = &[
    "esp_efuse_write",
    "esp_efuse_batch_write",
    "esp_efuse_set_write_protect",
    "esp_efuse_set_read_protect",
    "esp_efuse_set_key_dis",
    "esp_efuse_set_rom_log_scheme",
    "esp_efuse_set_digest_revoke",
    "esp_efuse_set_write_protect_of_digest_revoke",
    "esp_efuse_disable",
    "esp_efuse_burn",
    "esp_efuse_utility_burn",
    "efuse_hal_program",
    "ets_efuse_program",
];

/// Settings that would make ESP-IDF burn eFuses at boot.
const EFUSE_SETTINGS: &[&str] = &[
    "CONFIG_SECURE_BOOT=y",
    "CONFIG_SECURE_FLASH_ENC_ENABLED=y",
    "CONFIG_NVS_ENCRYPTION=y",
    "CONFIG_SECURE_BOOT_V2_ENABLED=y",
];

fn main() {
    for dir in ["src", "components"] {
        println!("cargo:rerun-if-changed={dir}");
        check(Path::new(dir));
    }
    for path in ["sdkconfig.defaults", "sdkconfig.jit-sram"] {
        println!("cargo:rerun-if-changed={path}");
        let settings = fs::read_to_string(path).unwrap();
        for line in settings.lines().map(str::trim) {
            if EFUSE_SETTINGS.contains(&line) {
                panic!("{path}: `{line}` burns eFuses; FemtoChess never writes an eFuse");
            }
        }
    }
    // Check IDF's resolved settings, including any cached sdkconfig. Cargo
    // features alone cannot change how the esp-idf-sys dependency was built.
    let idf = embuild::espidf::sysenv::cfg_args().expect("missing ESP-IDF configuration");
    let protected = idf.get("esp_idf_esp_system_memprot").is_some();
    if cfg!(feature = "m68k-jit-sram") {
        assert!(
            !protected && idf.get("esp_idf_heap_has_exec_heap").is_some(),
            "m68k-jit-sram needs the experimental sdkconfig.jit-sram build (tools/vintage/rv32/sram.md)"
        );
        println!("cargo:warning=Experimental SRAM JIT enables execution from SRAM and PSRAM");
    } else {
        assert!(
            protected,
            "standard firmware requires CONFIG_ESP_SYSTEM_MEMPROT=y"
        );
    }
    embuild::espidf::sysenv::output();
}

/// Fails the build if a source file under `path` calls a function that writes eFuses.
fn check(path: &Path) {
    let Ok(entries) = fs::read_dir(path) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            check(&path);
            continue;
        }
        let source = matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("rs" | "c" | "cpp" | "cc" | "h" | "hpp")
        );
        if !source {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        for call in EFUSE_WRITES {
            if text.contains(call) {
                panic!(
                    "{}: `{call}` writes eFuses; FemtoChess never writes an eFuse",
                    path.display()
                );
            }
        }
    }
}
