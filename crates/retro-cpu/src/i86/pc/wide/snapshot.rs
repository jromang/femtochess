use super::super::OpenFiles;
use super::{Arc, File, Halt, Prefix, Wide, Word};

// Each instruction initialises its own decode state. At a boundary the
// interpreter and the JIT can have different last decoded instructions.
impl Default for Prefix {
    fn default() -> Self {
        Self::new(0, Word)
    }
}

impl Wide {
    pub fn open_files(&self) -> OpenFiles {
        self.pc.open_files()
    }

    pub fn mount(&mut self, files: Arc<[File]>, open: OpenFiles) -> Result<(), Halt> {
        self.pc.mount(files, open)
    }
}
