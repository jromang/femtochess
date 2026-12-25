//! The simulator's secrets: a file only the user can read, in their configuration folder
//! (`~/.config/femtochess/secrets.toml`), never in the SD folder.

use std::fs::OpenOptions;
use std::io::{self, Write};
#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;

use femtochess_platform::Secrets;

/// Several services (Lichess, Wi-Fi) share the file: one rewrites it at a time.
static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[derive(Debug)]
pub(crate) struct FileSecrets {
    path: PathBuf,
}

impl FileSecrets {
    pub(crate) fn new() -> FileSecrets {
        #[cfg(any(windows, target_os = "macos"))]
        let config = crate::storage::data_dir();
        #[cfg(not(any(windows, target_os = "macos")))]
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|| PathBuf::from("."))
            .join("femtochess");
        FileSecrets {
            path: config.join("secrets.toml"),
        }
    }

    fn load(&self) -> toml::Table {
        std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|text| text.parse().ok())
            .unwrap_or_default()
    }

    fn store(&self, table: &toml::Table) -> io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let temporary = self.path.with_extension("tmp");
        // Windows inherits the private profile directory's ACL.
        let mut options = OpenOptions::new();
        #[cfg(unix)]
        options.mode(0o600);
        let mut file = options
            .write(true)
            .create(true)
            .truncate(true)
            .open(&temporary)?;
        #[cfg(unix)]
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        file.write_all(table.to_string().as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temporary, &self.path)
    }
}

impl Secrets for FileSecrets {
    fn get(&self, key: &str) -> Option<String> {
        self.load().get(key)?.as_str().map(str::to_string)
    }

    fn set(&mut self, key: &str, value: &str) -> io::Result<()> {
        let _held = WRITING.lock();
        let mut table = self.load();
        table.insert(key.to_string(), toml::Value::String(value.to_string()));
        self.store(&table)
    }

    fn remove(&mut self, key: &str) -> io::Result<()> {
        let _held = WRITING.lock();
        let mut table = self.load();
        if table.remove(key).is_some() {
            self.store(&table)?;
        }
        Ok(())
    }
}
