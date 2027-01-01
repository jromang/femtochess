//! A boot snapshot contains guest state only. The caller verifies the exact
//! image against the catalogue before decoding and remounts the original set.
use super::{Arc, File, Halt, Pc, Reader};
use bytes::Bytes;
use serde::{Deserialize, Serialize};

/// Keep cursors into verified books and overlays without copying the
/// underlying files into the snapshot. DOS temporary files belong to RAM.
#[derive(Serialize, Deserialize)]
pub struct OpenFiles(Vec<Cursor>);

debug_of! { [impl std::fmt::Debug for OpenFiles] "OpenFiles" }

#[derive(Serialize, Deserialize)]
struct Cursor {
    handle: u16,
    offset: usize,
    source: Source,
}

#[derive(Serialize, Deserialize)]
enum Source {
    Mounted(usize),
    Temporary(Bytes),
}

impl Pc {
    pub fn open_files(&self) -> OpenFiles {
        OpenFiles(
            self.readers
                .iter()
                .map(|(&handle, reader)| {
                    let source = self
                        .files
                        .iter()
                        .position(|file| std::ptr::eq(file.data.as_ref(), reader.data.as_ref()))
                        .map_or_else(|| Source::Temporary(reader.data.clone()), Source::Mounted);
                    Cursor {
                        handle,
                        offset: reader.offset,
                        source,
                    }
                })
                .collect(),
        )
    }

    pub fn mount(&mut self, files: Arc<[File]>, open: OpenFiles) -> Result<(), Halt> {
        for cursor in open.0 {
            let data = match cursor.source {
                Source::Mounted(i) => files.get(i).ok_or(Halt::Refused)?.data.clone(),
                Source::Temporary(bytes) => bytes,
            };
            self.readers.insert(
                cursor.handle,
                Reader {
                    data,
                    offset: cursor.offset,
                },
            );
        }
        self.files = files;
        Ok(())
    }
}
