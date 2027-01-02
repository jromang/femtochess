//! A snapshot contains executable guest memory. Check the entire expanded
//! image against the deterministic boot of this exact set before decoding it.
use std::io;
use std::sync::Mutex;

use femtochess_platform::Files;
use femtochess_sdpack::{hash::Sha256, hex};
use log::{info, warn};

use super::{Arc, File, Machine, Model, State, depth_control, set_files};
use crate::cpu::i86::pc::OpenFiles;

mod blocks;

#[derive(serde::Serialize, serde::Deserialize)]
struct Snapshot<T> {
    state: T,
    open: OpenFiles,
}

struct Reference {
    size: usize,
    digest: &'static str,
}

// Only starts taking over five seconds on the P4. Recheck with boot_images
// after changing the catalogue, emulation, start-up keys or snapshot format.
fn reference(model: Model) -> Option<Reference> {
    let (size, digest) = match model {
        Model::Advantage => (
            441247,
            "d4cb6d2043c9d78ccf10219daf93254b56257079d75724f73a6a9ae61d8d1d04",
        ),
        Model::Centaur => (
            343455,
            "e5fef7d24050a4b193479ec86dd9404f2e87309930dcf5c1197e36c6b394bb7f",
        ),
        Model::Comet => (
            525554,
            "59e05d5535a18be7ca8fffc0138a3d1944be74601f3248c135f2f7c408815c00",
        ),
        Model::Nimzo => (
            1114661,
            "44f2ee1225241a65ae17ab622304a43c38b55f7f8d6dc09f170ba4a6477b3844",
        ),
        Model::Tiger => (
            332235,
            "0e969540f8304dc764825e41e8518bb4ce74efaa87c0113d6879b96072d3763b",
        ),
        Model::TascBase => (
            807207,
            "17dea80ec6d1da1204b9f81abfc55cf81c9b30ea661dff4cbdd206fe06931a25",
        ),
        Model::Battle4000 => (
            1506116,
            "2914086ada9a4c85022d44db632fb0d426fb11ffb3cc25244f708790cf8d448a",
        ),
        Model::Rebel7 => (
            750718,
            "1f2d21a2a8bd0123addaedd705be0e552c5f089c826b1e5f2b92e3989645fa5b",
        ),
        Model::Rebel8 => (
            823689,
            "0617db81252ce779ac8bab7280d1d216d7331fcb6ae3bae0ad4f85a4233ec93e",
        ),
        Model::Rebel9 => (
            929846,
            "6238571dde2fca239d14b081b373b14893bc25d22c76d4034d0e2cb058b5d4f2",
        ),
        Model::Rebel10 => (
            1233894,
            "bee1749bf16642c48b2043f7b7c7d5119b23c93e88a988421e6da175de88fa26",
        ),
        Model::Decade => (
            1199953,
            "afe23bec77c30685916aee77848d7e7090de5d6989cd87644aa86b3212e0a6f5",
        ),
        Model::Century => (
            1248275,
            "7991b71b91cb2da63ed3d6c8179596e1c8751d4b276152c1382d6fd6a8fc4923",
        ),
        Model::Rebel => (
            2099441,
            "17c7b01d64d404a6f52c6ce812654c3d0e2baa388fb98c0f488b9ba73518e3ef",
        ),
        Model::Zarkov => (
            373404,
            "630df589110459e53340b60e9bf1a0a623d416cac103406bcc9b2b39ba198aaa",
        ),
        Model::Zeus => (
            787690,
            "dfcb062cefa50f084672e9de525cf54155d59cccec62d03917a4001184f1b18b",
        ),
        _ => return None,
    };
    Some(Reference { size, digest })
}

fn digest(model: Model, bytes: &[u8]) -> io::Result<String> {
    let mut hash = Sha256::new();
    hash.update(b"FemtoChess DOS boot v1");
    hash.update(model.set().as_bytes());
    for file in set_files(model.set()) {
        hash.update(&file.sha256);
    }
    hash.update(bytes);
    hash.finalize()
        .map(|bytes| hex(&bytes))
        .ok_or_else(|| io::Error::other("SHA-256 unavailable"))
}

fn path(model: Model) -> String {
    format!("engines/retro/snapshots/{}.bin", model.set())
}

#[derive(Clone)]
pub(super) struct Cache {
    card: Arc<Mutex<dyn Files>>,
    model: Model,
    size: usize,
    expected: &'static str,
}

impl Machine {
    pub(crate) fn with_card(mut self, card: impl Files + 'static) -> Self {
        if let Some(reference) = reference(self.model)
            && !(depth_control() && self.model == Model::Comet)
        {
            self.cache = Some(Cache {
                card: Arc::new(Mutex::new(card)),
                model: self.model,
                size: reference.size,
                expected: reference.digest,
            });
        }
        self
    }

    pub(super) fn save_boot(&self, stop: &dyn Fn() -> bool) {
        if let Some(cache) = &self.cache
            && !stop()
            && let Err(error) = cache.save(&self.state)
        {
            warn!("{} boot cache write: {error}", self.model.set());
        }
    }
}

impl Cache {
    pub(super) fn load(&self, files: &Arc<[File]>) -> Option<State> {
        match self.read(files) {
            Ok(state) => {
                info!("{} boot cache hit ({} bytes)", self.model.set(), self.size);
                Some(state)
            }
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    warn!("{} boot cache read: {error}", self.model.set());
                }
                None
            }
        }
    }

    fn read(&self, files: &Arc<[File]>) -> io::Result<State> {
        let input = self
            .card
            .lock()
            .map_err(|_| io::ErrorKind::Other)?
            .open(&path(self.model))?;
        let bytes = blocks::read(input, self.size)?;
        if digest(self.model, &bytes)? != self.expected {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let (Snapshot { mut state, open }, used): (Snapshot<State>, _) =
            bincode::serde::borrow_decode_from_slice(&bytes, bincode::config::standard())
                .map_err(io::Error::other)?;
        if used != bytes.len() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        match &mut state {
            State::Off(_) => return Err(io::ErrorKind::InvalidData.into()),
            State::On(pc) => pc.mount(files.clone(), open).map_err(io::Error::other)?,
            State::Wide(pc) => {
                pc.mount(files.clone(), open).map_err(io::Error::other)?;
                #[cfg(feature = "i386-jit")]
                super::wide::profile(pc, self.model);
            }
        }
        Ok(state)
    }

    fn save(&self, state: &State) -> io::Result<()> {
        let open = match state {
            State::Off(_) => return Err(io::ErrorKind::InvalidInput.into()),
            State::On(pc) => pc.open_files(),
            State::Wide(pc) => pc.open_files(),
        };
        let mut bytes = blocks::buffer(self.size)?;
        let used = bincode::serde::encode_into_slice(
            Snapshot { state, open },
            &mut bytes,
            bincode::config::standard(),
        )
        .map_err(io::Error::other)?;
        bytes.truncate(used);
        let fingerprint = digest(self.model, &bytes)?;
        if bytes.len() != self.size || fingerprint != self.expected {
            warn!(
                "{} boot image differs: {} bytes, {fingerprint}",
                self.model.set(),
                bytes.len()
            );
            return Err(io::ErrorKind::InvalidData.into());
        }
        let path = path(self.model);
        let part = format!("{path}.tmp");
        let mut card = self.card.lock().map_err(|_| io::ErrorKind::Other)?;
        let written = card
            .create(&part)
            .and_then(|output| blocks::write(output, &bytes))
            .and_then(|size| card.rename(&part, &path).map(|()| size));
        let size = match written {
            Ok(size) => size,
            Err(error) => {
                if let Err(cleanup) = card.remove(&part) {
                    warn!("removing {part}: {cleanup}");
                }
                return Err(error);
            }
        };
        info!("{} boot cache saved ({size} bytes)", self.model.set());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::opponent::{Opponent, Program};
    use crate::rom::VerifiedSet;
    use femtochess_storage::FolderFiles;
    use shakmaty::{Chess, Move, Position, uci::UciMove};

    #[test]
    fn an_invalid_program_never_populates_the_boot_cache() {
        let folder = tempfile::tempdir().expect("private card");
        let card = FolderFiles::new(folder.path().to_owned());
        for model in Model::ALL {
            let set = VerifiedSet::blank(model.set());
            let mut machine = Machine::new(model, &set)
                .expect("catalogue-sized DOS set")
                .with_card(card.clone());
            // Headerless programs can reach the CPU even when the file is blank.
            let started = std::cell::Cell::new(false);
            assert!(
                machine.wake(&|| started.replace(true)).is_err(),
                "{model:?}"
            );
            assert!(!card.exists(&path(model)), "{model:?}");
        }
    }

    #[test]
    fn only_a_complete_block_stream_with_the_expected_size_is_accepted() {
        let mut bytes = vec![0; 150_000];
        for (index, byte) in bytes.iter_mut().enumerate() {
            *byte = (index % 251) as u8;
        }
        let mut packed = Vec::new();
        let n = blocks::write(&mut packed, &bytes).expect("repetitive data compresses");
        assert_eq!(packed.len(), n);
        let decode = |input: &[u8], size| blocks::read(io::Cursor::new(input), size);
        assert_eq!(
            decode(&packed, bytes.len()).expect("complete stream"),
            bytes
        );
        for size in [bytes.len() - 1, bytes.len() + 1] {
            assert!(decode(&packed, size).is_err());
        }
        for length in [0, 1, n / 2, n - 1] {
            assert!(decode(&packed[..length], bytes.len()).is_err());
        }
        packed.push(0);
        assert!(decode(&packed, bytes.len()).is_err());
    }

    fn new_machine(model: Model, card: &FolderFiles) -> Machine {
        let archive = femtochess_test_support::rom_archive(model.set());
        let set = crate::rom::load_set(&archive, model.set()).expect("verified DOS program");
        Machine::new(model, &set)
            .expect("DOS machine")
            .with_card(card.clone())
    }

    fn reply(machine: Machine) -> Move {
        let start = Chess::default();
        let mut position = start.clone();
        let mv = UciMove::from_ascii(b"e2e4")
            .expect("UCI")
            .to_move(&start)
            .expect("legal");
        position.play_unchecked(mv);
        Opponent::new("DOS", machine)
            .find_within(&position, &[start, position.clone()], 120., &|| false)
            .expect("legal DOS reply")
    }

    #[test]
    #[ignore = "needs the DOS archives"]
    fn boot_images() {
        for model in Model::ALL {
            if reference(model).is_none() {
                continue;
            }
            let folder = tempfile::tempdir().expect("private card");
            let card = FolderFiles::new(folder.path().to_owned());
            let mut machine = new_machine(model, &card);
            machine.wake(&|| false).expect("cold boot");
            let expected = reply(machine);
            let mut restored = new_machine(model, &card);
            // Allow lookup but cancel any CPU loop. A silent cold fallback
            // must fail the test even when the answer would be identical.
            let called = std::cell::Cell::new(false);
            restored
                .wake(&|| called.replace(true))
                .unwrap_or_else(|e| panic!("{model:?}: {e}"));
            assert_eq!(reply(restored), expected, "{model:?}");
        }
    }

    #[test]
    #[ignore = "needs centaur3.zip"]
    fn damaged_boot_images_are_replaced_and_write_failure_is_optional() {
        let folder = tempfile::tempdir().expect("private card");
        let mut card = FolderFiles::new(folder.path().to_owned());
        let model = Model::Centaur;
        let path = path(model);
        let mut cancelled = new_machine(model, &card);
        assert!(matches!(
            cancelled.wake(&|| true),
            Err(crate::follow::Halt::Stopped)
        ));
        assert!(!card.exists(&path));
        let expected = reply(new_machine(model, &card));
        let image = card.read(&path).expect("saved initial state");
        let mut altered = image.clone();
        altered[0] ^= 1;
        let size = reference(model).expect("cacheable program").size;
        // A well-formed stream with the right expanded length still has
        // to match the verified boot before decoding any CPU state.
        let mut wrong = Vec::new();
        blocks::write(&mut wrong, &vec![0; size]).expect("compressible image");
        for bad in [altered.as_slice(), &image[..10], &wrong, &vec![0; size + 1]] {
            card.write(&path, bad).expect("replace snapshot");
            assert_eq!(reply(new_machine(model, &card)), expected);
            assert!(card.read(&path).expect("repaired snapshot") == image);
        }
        let blocked = FolderFiles::new(folder.path().join("blocked"));
        card.write("blocked", b"")
            .expect("file instead of directory");
        assert_eq!(reply(new_machine(model, &blocked)), expected);
    }

    #[test]
    #[ignore = "needs cyrus.zip"]
    fn a_short_start_does_not_create_a_cache() {
        let folder = tempfile::tempdir().expect("private card");
        let card = FolderFiles::new(folder.path().to_owned());
        let mut machine = new_machine(Model::Cyrus, &card);
        machine.wake(&|| false).expect("Cyrus boot");
        assert!(!card.exists(&path(Model::Cyrus)));
    }
}
