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
    println!("cargo:rerun-if-changed=sdkconfig.defaults");
    let settings = fs::read_to_string("sdkconfig.defaults").unwrap_or_default();
    for line in settings.lines().map(str::trim) {
        if EFUSE_SETTINGS.contains(&line) {
            panic!("sdkconfig.defaults: `{line}` burns eFuses; FemtoChess never writes an eFuse");
        }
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
