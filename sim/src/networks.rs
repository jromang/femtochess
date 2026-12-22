//! The desktop executables carry the networks. The engines read them from the
//! simulator's virtual card, just like files installed by the web installer.

use std::io::{self, Write};
use std::path::Path;

const MAIA: &str = "engines/maia3/maia3-5m-int8.safetensors";

pub fn install(card: &Path) -> io::Result<()> {
    install_file(
        &card.join(femtochess_gaia::NETWORK),
        include_bytes!("../target/networks/gaianet-p4b-n3200.bin"),
    )?;
    install_file(
        &card.join(MAIA),
        include_bytes!("../target/networks/maia3-5m-int8.safetensors"),
    )
}

/// Publish only complete files. Keep the user's own networks, including updates
/// and files installed concurrently by another simulator instance.
fn install_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if path.try_exists()? {
        return Ok(());
    }
    let dir = path.parent().expect("a network has a parent directory");
    std::fs::create_dir_all(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    match file.persist_noclobber(path) {
        Ok(_) => Ok(()),
        Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e.error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use femtochess_core::shakmaty::Chess;
    use femtochess_gaia::Gaia;
    use femtochess_maia3::{Maia3, Model};

    #[test]
    fn bundled_networks_work_on_an_empty_card() {
        let card = tempfile::tempdir().expect("virtual card");
        install(card.path()).expect("first launch");
        let model =
            Model::read_from(&mut std::fs::File::open(card.path().join(MAIA)).expect("Maia"))
                .expect("valid weights");
        assert!(model.int8().any());
        let evaluation = Maia3::new(model, 1)
            .evaluate(&[Chess::default()])
            .expect("Maia evaluation");
        assert_eq!(evaluation.candidates.len(), 20);
        assert!(evaluation.candidates[0].probability > 0.0);

        let path = card.path().join(femtochess_gaia::NETWORK);
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(move || {
                let mut gaia = Gaia::new(&path).expect("valid Gaia network");
                let fen = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
                let (_, nodes) = gaia.nodes_to_depth(fen, 2).expect("Gaia move");
                assert!(nodes > 0);
            })
            .expect("Gaia thread")
            .join()
            .expect("Gaia search");
    }

    #[test]
    fn existing_networks_are_preserved() {
        let card = tempfile::tempdir().expect("virtual card");
        let path = card.path().join(MAIA);
        install_file(&path, b"custom").expect("own file");
        install(card.path()).expect("next launch");
        assert_eq!(std::fs::read(path).expect("Maia"), b"custom");
        assert!(card.path().join(femtochess_gaia::NETWORK).is_file());
    }
}
