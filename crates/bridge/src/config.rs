//! The bridge's configuration, kept in a file of its owner's.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use femtochess_remote::secret::Token;
use femtochess_remote::server::Program;
use serde::{Deserialize, Serialize};

use crate::Error;

/// A paired board.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct PairedBoard {
    pub name: String,
    /// What it proves itself with ([`Token::to_text`]). None for a board paired in the protocol's
    /// first version, whose `token` went over the network in clear: it must pair again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret: Option<String>,
}

impl PairedBoard {
    pub(crate) fn new(name: &str, token: &Token) -> PairedBoard {
        PairedBoard {
            name: name.to_string(),
            secret: Some(token.to_text()),
        }
    }

    pub(crate) fn token(&self) -> Option<Token> {
        Token::from_text(self.secret.as_deref()?)
    }
}

/// The engine: its program, its arguments, and the options its owner sets.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub(crate) struct EngineConfig {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub options: BTreeMap<String, String>,
}

impl EngineConfig {
    pub(crate) fn program(&self) -> Program {
        Program {
            command: self.command.clone(),
            args: self.args.clone(),
            options: self
                .options
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub(crate) struct Config {
    /// This bridge, for the boards: made once.
    #[serde(default)]
    pub id: String,
    /// As the boards show it.
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub port: Option<u16>,
    #[serde(default)]
    pub engine: Option<EngineConfig>,
    #[serde(default)]
    pub boards: BTreeMap<String, PairedBoard>,
}

/// The user's configuration folder.
pub(crate) fn config_dir() -> PathBuf {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let base = if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|h| h.join(".config")))
    };
    base.unwrap_or_default().join("femtochess")
}

pub(crate) fn load(path: &Path) -> Result<Config, Error> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(format!("{}: {e}", path.display()).into()),
    }
}

/// Saves the configuration, readable by its owner only (it holds the boards' secrets). A failure
/// on the way leaves the file as it was.
pub(crate) fn save(path: &Path, config: &Config) -> Result<(), Error> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = format!(
        "# FemtoChess bridge: the engine it serves, and the boards paired with it.\n{}",
        toml::to_string_pretty(config)?
    );
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".new");
    let new = path.with_file_name(name);
    // One left by a failure may be readable by others: `mode` counts only for a file it creates.
    match std::fs::remove_file(&new) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    let mut file = std::fs::OpenOptions::new();
    file.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut file, 0o600);
    let mut file = file.open(&new)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&new, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of the test's own, removed with it.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let folder = std::env::temp_dir()
                .join(format!("femtochess-bridge-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            Folder(folder)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_configuration_is_kept_for_its_owner_only() {
        let folder = Folder::new("kept");
        let path = folder.0.join("bridge.toml");
        let token = Token::from_text(&"ab".repeat(32)).expect("a token");
        let mut config = Config {
            id: "b1".into(),
            ..Config::default()
        };
        save(&path, &config).expect("saved");
        config
            .boards
            .insert("a1".into(), PairedBoard::new("FemtoChess-1A2B", &token));
        save(&path, &config).expect("saved over the first");
        let read = load(&path).expect("read");
        assert_eq!(read.boards["a1"].token(), Some(token));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path)
                .expect("there")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let left = std::fs::read_dir(&folder.0).expect("read").count();
        assert_eq!(left, 1, "no temporary file left");
    }

    /// The token of the protocol's first version is not taken up, and is not written again.
    #[test]
    fn a_board_of_the_first_version_must_pair_again() {
        let old = "id = \"b1\"\n[boards.a1]\nname = \"FemtoChess-1A2B\"\ntoken = \"abcd\"\n";
        let config: Config = toml::from_str(old).expect("read");
        assert_eq!(config.boards["a1"].token(), None);
        assert!(!toml::to_string(&config).expect("written").contains("abcd"));
    }
}
