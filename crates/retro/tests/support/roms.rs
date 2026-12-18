use femtochess_retro::rom;

pub fn load(set: &str) -> Option<Vec<u8>> {
    let dir = std::env::var_os("FEMTOCHESS_ROMS")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                std::path::PathBuf::from(h).join(".local/share/femtochess/sd/engines/retro")
            })
        })?;
    let path = dir.join(format!("{set}.zip"));
    if !path.exists() {
        eprintln!("{} missing, skipping", path.display());
        return None;
    }
    let bytes = std::fs::read(path).expect("read ROM archive");
    Some(rom::load_set(&bytes, set).expect("valid ROM archive"))
}
