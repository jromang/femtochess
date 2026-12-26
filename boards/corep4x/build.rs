use std::fs;
use std::path::Path;

/// ESP-IDF's calls that write eFuses. FemtoChess never writes an eFuse
/// (`docs/book/board/updates.md`, "eFuses"): the build fails if one of them appears in our code or
/// in the components we build.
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
    println!("cargo:rerun-if-env-changed=ESP_IDF_SDKCONFIG_DEFAULTS");
    let defaults = std::env::var("ESP_IDF_SDKCONFIG_DEFAULTS").unwrap_or_default();
    for path in ["sdkconfig.defaults", "sdkconfig.l2-256"] {
        println!("cargo:rerun-if-changed={path}");
        let settings = fs::read_to_string(path).unwrap_or_else(|err| panic!("{path}: {err}"));
        for line in settings.lines().map(str::trim) {
            assert!(
                !EFUSE_SETTINGS.contains(&line),
                "{path}: `{line}` burns eFuses; FemtoChess never writes an eFuse"
            );
        }
    }
    // Check IDF's resolved settings, including any cached sdkconfig. Cargo
    // features alone cannot change how the esp-idf-sys dependency was built.
    let idf = embuild::espidf::sysenv::cfg_args().expect("missing ESP-IDF configuration");
    if defaults
        .split(';')
        .any(|path| Path::new(path).ends_with("sdkconfig.l2-256"))
        && idf.get("esp_idf_cache_l2_cache_256kb").is_none()
    {
        println!(
            "cargo:warning=ESP-IDF still uses a smaller L2 cache. Rebuild esp-idf-sys to apply sdkconfig.l2-256."
        );
    }
    let protected = idf.get("esp_idf_esp_system_memprot").is_some();
    assert!(
        protected && idf.get("esp_idf_esp_system_memprot_pmp").is_some(),
        "firmware requires ESP-IDF PMP memory protection"
    );
    assert!(
        idf.get("esp_idf_femtochess_jit_regions").is_some(),
        "firmware requires protected JIT arenas, rebuild the ESP-IDF configuration (tools/vintage/rv32/sram.md)"
    );
    println!("cargo:rustc-check-cfg=cfg(packed_assets)");
    println!("cargo:rustc-check-cfg=cfg(esp_idf_cache_l2_cache_256kb)");
    println!("cargo:rerun-if-changed=pack.py");
    idf.output();
    // The interface's thread restarts the board when it hangs (src/ffi/watchdog.rs).
    assert!(
        idf.get("esp_idf_esp_task_wdt_panic").is_some(),
        "refresh sdkconfig: the task watchdog only warns"
    );
    let mut link = embuild::espidf::sysenv::link_args().expect("IDF link arguments");
    // ESP-IDF's panic handler goes through components/femtochess_crash first.
    link.args.push("-Wl,--wrap=esp_panic_handler".into());
    if std::env::var("PROFILE").as_deref() == Ok("release") {
        assert!(
            idf.get("esp_idf_spiram_allow_noinit_seg_external_memory")
                .is_some(),
            "refresh sdkconfig with external noinit enabled"
        );
        println!("cargo:rustc-cfg=packed_assets");
        let index = link
            .args
            .iter()
            .position(|a| a == "--ldproxy-linker")
            .expect("ldproxy")
            + 1;
        let wrapper = Path::new("pack.py")
            .canonicalize()
            .expect("pack.py is beside build.rs");
        let gcc = std::mem::replace(&mut link.args[index], wrapper.display().to_string());
        link.args.push(format!("--femto-gcc={gcc}"));
        if cfg!(feature = "assets-zstd") {
            link.args.push("--femto-zstd".into());
        }
    }
    link.output();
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
            assert!(
                !text.contains(call),
                "{}: `{call}` writes eFuses; FemtoChess never writes an eFuse",
                path.display()
            );
        }
    }
}
