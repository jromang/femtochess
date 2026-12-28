//! Offline files for the standalone desktop simulator's default virtual card.
//! tools/desktop/assets.py verifies each file before compilation.

use std::io::{self, Write};
use std::path::Path;

use femtochess_core::books;

#[cfg(test)]
const MAIA: &str = "engines/maia3/maia3-5m-int8.safetensors";

pub(crate) fn install(card: &Path) -> io::Result<()> {
    macro_rules! copy {
        ($path:expr) => {
            install_file(
                &card.join($path),
                include_bytes!(concat!("../target/desktop/", $path)),
            )?
        };
    }

    copy!("engines/gaia/gaianet-p4b-n3200.bin");
    copy!("engines/maia3/maia3-5m-int8.safetensors");
    copy!("books/openings.tsv");
    copy!("books/engine/h-varied.bin");
    copy!("puzzles/lichess.puzzles");
    // The full installer lists books the desktop download does not ship.
    install_file(&card.join(books::INI), b"[h-varied.bin]\nlarge = Varied\n")?;

    macro_rules! voices {
        ($($pack:literal),*) => {
            $(
                copy!(concat!("voices/", $pack, ".opus"));
                copy!(concat!("voices/", $pack, ".json"));
            )*
        };
    }
    voices!(
        "en-al",
        "en-boris",
        "en-christina",
        "en-daniel",
        "en-james",
        "en-oldman",
        "fr-christina",
        "de-christina",
        "de-gust",
        "de-janniclas"
    );

    macro_rules! commands {
        ($($language:literal),*) => {
            $(copy!(concat!("voice-commands/", $language, ".bin"));)*
        };
    }
    commands!("de", "en", "es", "fr", "it", "nl");
    Ok(())
}

/// Publish only complete files. Keep the user's own files, including updates
/// and files installed concurrently by another simulator instance.
fn install_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if path.try_exists()? {
        return Ok(());
    }
    let dir = path
        .parent()
        .expect("a bundled file should be in a folder of the card");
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
    fn opening_names_and_default_book_are_usable() -> io::Result<()> {
        use femtochess_core::{openings, preferences};
        use femtochess_engines::polyglot::Book;
        use std::fs::{File, read_to_string};

        let card = tempfile::tempdir()?;
        let root = card.path();
        install(root)?;
        let tsv = read_to_string(root.join(openings::PATH))?;
        let (names, _) = openings::Openings::from_tsv(&tsv);
        assert!(names.len() > 3800);
        let menu = books::Books::from_ini(&read_to_string(root.join(books::INI))?);
        assert_eq!(menu.len(), 1);
        assert_eq!(menu.position(preferences::DEFAULT_BOOK), Some(0));
        let path = root.join(books::DIR).join(preferences::DEFAULT_BOOK);
        let mut book = Book::new(File::open(path)?)?;
        assert!(!book.moves(&Chess::default())?.is_empty());
        Ok(())
    }

    #[test]
    fn puzzles_are_usable() -> io::Result<()> {
        let card = tempfile::tempdir()?;
        install(card.path())?;
        let file = std::fs::File::open(card.path().join(femtochess_puzzles::PATH))?;
        let mut puzzles = femtochess_puzzles::Puzzles::open(file).map_err(io::Error::other)?;
        assert!(puzzles.len() > 300_000);
        let wanted = femtochess_puzzles::Wanted {
            rating: 1500,
            themes: femtochess_puzzles::themes(["fork"]),
            pieces: None,
        };
        let board = femtochess_core::shakmaty::Board::new();
        let mut random = femtochess_random::Xorshift64::new(7);
        let puzzle = puzzles
            .pick(&wanted, &board, &|_| false, &mut random)
            .map_err(io::Error::other)?;
        assert!(puzzle.is_some_and(|p| p.rating.abs_diff(1500) < 100));
        Ok(())
    }

    #[test]
    fn voice_commands_are_ready_in_every_language() -> io::Result<()> {
        use femtochess_voice_commands::{Network, path};
        let card = tempfile::tempdir()?;
        install(card.path())?;
        for language in femtochess_i18n::Language::ALL {
            let file = std::fs::File::open(card.path().join(path(language)))?;
            let network = Network::read(file).map_err(io::Error::other)?;
            assert_eq!(network.language(), language.code());
        }
        Ok(())
    }

    #[test]
    fn ten_voices_decode_the_sample_move() {
        use femtochess_audio::voice::{self, Pack};
        let card = tempfile::tempdir().expect("virtual card");
        install(card.path()).expect("first launch");
        let mut counts = [0; 3];
        for entry in std::fs::read_dir(card.path().join(voice::DIR)).expect("voices") {
            let path = entry.expect("voice entry").path();
            if path.extension().is_none_or(|ext| ext != "opus") {
                continue;
            }
            let index = std::fs::read_to_string(path.with_extension("json")).expect("voice index");
            let mut voice =
                Pack::open(std::fs::File::open(path).expect("audio"), &index).expect("pack");
            let language = match voice.index().language.as_str() {
                "en" => 0,
                "fr" => 1,
                "de" => 2,
                other => panic!("unexpected language {other}"),
            };
            let audio = voice
                .sentence(&voice::sample(), 24000)
                .expect("decode")
                .expect("sample");
            assert!(audio.iter().any(|&sample| sample != 0));
            counts[language] += 1;
        }
        assert_eq!(counts, [6, 1, 3]);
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
