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
        FileSecrets::at(config.join("secrets.toml"))
    }

    fn at(path: PathBuf) -> FileSecrets {
        FileSecrets { path }
    }

    /// The secrets; none when the file is damaged.
    fn load(&self) -> io::Result<toml::Table> {
        match std::fs::read_to_string(&self.path) {
            // Not what is wrong: it may quote a secret.
            Ok(text) => text.parse().map_err(|_| io::ErrorKind::InvalidData.into()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(toml::Table::new()),
            Err(e) => Err(e),
        }
    }

    /// The secrets to change, a damaged file kept beside the new one.
    fn take(&self) -> io::Result<toml::Table> {
        match self.load() {
            Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                let aside = self.path.with_extension("toml.bad");
                log::warn!("the secrets are damaged: kept as {}", aside.display());
                std::fs::rename(&self.path, aside)?;
                Ok(toml::Table::new())
            }
            read => read,
        }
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
        let table = self.load().unwrap_or_else(|e| {
            log::warn!("the secrets are not read: {e}");
            toml::Table::new()
        });
        table.get(key)?.as_str().map(str::to_string)
    }

    fn set(&mut self, key: &str, value: &str) -> io::Result<()> {
        let _held = WRITING.lock();
        let mut table = self.take()?;
        table.insert(key.to_string(), toml::Value::String(value.to_string()));
        self.store(&table)
    }

    fn remove(&mut self, key: &str) -> io::Result<()> {
        let _held = WRITING.lock();
        let mut table = self.take()?;
        if table.remove(key).is_some() {
            self.store(&table)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_damaged_file_is_kept_beside_the_new_one() {
        let folder =
            std::env::temp_dir().join(format!("femtochess-secrets-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let path = folder.join("secrets.toml");
        let damaged = "lichess = \"lip_x\"\nwifi = \"";
        std::fs::write(&path, damaged).expect("written");
        let mut secrets = FileSecrets::at(path);
        assert_eq!(secrets.get("lichess"), None);
        secrets.set("lichess", "lip_y").expect("kept");
        assert_eq!(secrets.get("lichess").as_deref(), Some("lip_y"));
        let aside = std::fs::read_to_string(folder.join("secrets.toml.bad"));
        assert_eq!(aside.expect("kept aside"), damaged);
        std::fs::remove_dir_all(folder).expect("removed");
    }
}
