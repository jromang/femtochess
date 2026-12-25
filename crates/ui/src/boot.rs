//! The board's first frame and the work done before the application can draw a view.

use femtochess_ui_model::Language;

use crate::{BootData, DeviceWindow, ScreenId};

/// Stages in order. Only the ROM scan knows how much work is left.
#[derive(Clone, Copy, Debug)]
pub enum BootStage {
    Hardware,
    Tables,
    Engine,
    Openings,
    Roms { checked: usize, total: usize },
}

impl DeviceWindow {
    /// Called before the first game view. The hardware frame is language-independent
    /// so the board can compare its checksum with the PC before reading preferences.
    pub fn show_boot(&self, stage: BootStage, language: Language) {
        let (step, progress, label) = match stage {
            BootStage::Hardware => (0, 0.0, String::new()),
            BootStage::Tables => (0, 1.0, language.text("boot-tables")),
            BootStage::Engine => (1, 1.0, language.text("boot-engine")),
            BootStage::Openings => (2, 1.0, language.text("boot-openings")),
            BootStage::Roms { checked, total } => (
                3,
                checked as f32 / total.max(1) as f32,
                format!("{} · {checked}/{total}", language.text("boot-roms")),
            ),
        };
        self.set_boot(BootData {
            stage: step,
            progress,
            label: label.into(),
        });
        self.set_screen(ScreenId::Boot);
    }
}
