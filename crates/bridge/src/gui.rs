//! The bridge's window: what it serves and to whom, the boards asking to pair, the engine and
//! its options, the paired boards.

use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{self, Color32, RichText};
use femtochess_remote::spaced;

use crate::Error;
use crate::bridge::{ASKING, Bridge};
use crate::config::EngineConfig;

const GREEN: Color32 = Color32::from_rgb(0x3f, 0xb9, 0x50);
const RED: Color32 = Color32::from_rgb(0xe5, 0x53, 0x4b);
const BLUE: Color32 = Color32::from_rgb(0x5d, 0xb2, 0xf0);

/// The FemtoChess logo on a white tile, for the window's icon.
fn icon() -> egui::IconData {
    let decoded = (|| {
        let png = include_bytes!("../../../docs/logo/femtochess-small-32.png");
        let mut reader = png::Decoder::new(std::io::Cursor::new(&png[..]))
            .read_info()
            .ok()?;
        let mut buf = vec![0; reader.output_buffer_size()?];
        let info = reader.next_frame(&mut buf).ok()?;
        (info.color_type == png::ColorType::Rgba).then_some((buf, info.width, info.height))
    })();
    let Some((logo, width, height)) = decoded else {
        return egui::IconData::default();
    };
    // The logo over white: black on a light tile shows on any title bar.
    let rgba = logo
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| {
            let a = u16::from(p[3]);
            let over = |c: u8| ((u16::from(c) * a + 255 * (255 - a)) / 255) as u8;
            [over(p[0]), over(p[1]), over(p[2]), 255]
        })
        .collect();
    egui::IconData {
        rgba,
        width,
        height,
    }
}

/// Opens the window; serving stops when it closes.
pub(crate) fn run(bridge: Arc<Bridge>) -> Result<(), Error> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("FemtoChess bridge")
            .with_inner_size([460.0, 600.0])
            .with_min_inner_size([380.0, 420.0])
            .with_icon(Arc::new(icon())),
        ..Default::default()
    };
    eframe::run_native(
        "FemtoChess bridge",
        options,
        Box::new(|cc| {
            let ctx = cc.egui_ctx.clone();
            bridge.on_change(Box::new(move || ctx.request_repaint()));
            Ok(Box::new(Window::new(bridge)))
        }),
    )
    .map_err(|e| e.to_string().into())
}

/// What the window shows, read at once from the bridge.
struct Shown {
    engine: Option<String>,
    problem: Option<String>,
    checking: bool,
    name: String,
    port: u16,
    configured: Option<EngineConfig>,
    boards: Vec<ShownBoard>,
    asking: Vec<Question>,
    log: Vec<String>,
}

/// A paired board.
struct ShownBoard {
    id: String,
    name: String,
    connected: bool,
    /// Paired in a way that is no longer accepted.
    outdated: bool,
}

/// A board that asks to pair.
struct Question {
    id: u64,
    board: String,
    code: String,
    seconds_left: u64,
}

struct Window {
    bridge: Arc<Bridge>,
    /// The engine as it is edited.
    command: String,
    args: String,
    options: Vec<(String, String)>,
    name: String,
}

impl Window {
    fn new(bridge: Arc<Bridge>) -> Window {
        let state = bridge.state();
        let engine = state.config.engine.clone().unwrap_or_default();
        let name = state.config.name.clone();
        drop(state);
        Window {
            command: engine.command,
            args: engine.args.join(" "),
            options: engine.options.into_iter().collect(),
            name,
            bridge,
        }
    }

    fn shown(&self) -> Shown {
        let connected = self.bridge.visitors.boards();
        let state = self.bridge.state();
        Shown {
            engine: state.engine.clone(),
            problem: state.problem.clone(),
            checking: state.checking,
            name: state.config.name.clone(),
            port: state.port,
            configured: state.config.engine.clone(),
            boards: state
                .config
                .boards
                .iter()
                .map(|(id, b)| ShownBoard {
                    id: id.clone(),
                    name: b.name.clone(),
                    connected: connected.contains(id),
                    outdated: b.token().is_none(),
                })
                .collect(),
            asking: state
                .asking
                .iter()
                .map(|a| Question {
                    id: a.id,
                    board: a.board.clone(),
                    code: a.code.clone(),
                    seconds_left: ASKING.saturating_sub(a.since.elapsed()).as_secs(),
                })
                .collect(),
            log: state.log.iter().rev().take(12).cloned().collect(),
        }
    }

    /// The engine as edited.
    fn edited(&self) -> EngineConfig {
        EngineConfig {
            command: self.command.trim().to_string(),
            args: self.args.split_whitespace().map(str::to_string).collect(),
            options: self
                .options
                .iter()
                .filter(|(k, _)| !k.trim().is_empty())
                .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
                .collect(),
        }
    }

    fn status(&self, ui: &mut egui::Ui, shown: &Shown) {
        if shown.checking {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Checking the engine…");
            });
        } else if let Some(engine) = &shown.engine {
            ui.label(
                RichText::new(format!(
                    "• Serving {engine} as \u{201c}{}\u{201d} on port {}",
                    shown.name, shown.port
                ))
                .color(GREEN),
            );
        }
        if let Some(problem) = &shown.problem {
            ui.label(RichText::new(problem).color(RED));
        }
    }

    fn asking(&self, ui: &mut egui::Ui, shown: &Shown) {
        for question in &shown.asking {
            egui::Frame::group(ui.style())
                .stroke(egui::Stroke::new(2.0, BLUE))
                .inner_margin(12.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(format!("{} asks to use the engine.", question.board))
                            .strong(),
                    );
                    ui.label("Its screen shows:");
                    let code = RichText::new(spaced(&question.code));
                    ui.label(code.monospace().size(34.0).strong());
                    ui.label(
                        RichText::new(format!(
                            "Accept only if the board shows the same code ({} s).",
                            question.seconds_left
                        ))
                        .weak(),
                    );
                    ui.horizontal(|ui| {
                        let accept = egui::Button::new(RichText::new("Accept").strong())
                            .fill(BLUE.gamma_multiply(0.6));
                        if ui.add(accept).clicked() {
                            self.bridge.answer(question.id, true);
                        }
                        if ui.button("Refuse").clicked() {
                            self.bridge.answer(question.id, false);
                        }
                    });
                });
            ui.add_space(8.0);
        }
    }

    fn engine(&mut self, ui: &mut egui::Ui, shown: &Shown) {
        ui.label(RichText::new("Engine").strong().size(16.0));
        egui::Grid::new("engine")
            .num_columns(2)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                ui.label("Program");
                ui.add(
                    egui::TextEdit::singleline(&mut self.command)
                        .hint_text("/path/to/engine (Gaia, Stockfish…)")
                        .desired_width(f32::INFINITY),
                );
                ui.end_row();
                ui.label("Arguments");
                ui.add(
                    egui::TextEdit::singleline(&mut self.args)
                        .hint_text("none")
                        .desired_width(f32::INFINITY),
                );
                ui.end_row();
            });
        ui.add_space(4.0);
        ui.label("Options");
        let mut removed = None;
        for (i, (name, value)) in self.options.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(name)
                        .hint_text("Threads")
                        .desired_width(150.0),
                );
                ui.label("=");
                ui.add(
                    egui::TextEdit::singleline(value)
                        .hint_text("8")
                        .desired_width(120.0),
                );
                if ui.small_button("×").on_hover_text("Remove").clicked() {
                    removed = Some(i);
                }
            });
        }
        if let Some(i) = removed {
            self.options.remove(i);
        }
        if ui.small_button("+ Option").clicked() {
            self.options.push((String::new(), String::new()));
        }
        ui.label(
            RichText::new("Threads, Hash, SyzygyPath…: set here; the boards cannot change them.")
                .weak(),
        );
        ui.add_space(4.0);
        let edited = self.edited();
        let changed = shown.configured.as_ref() != Some(&edited) || shown.engine.is_none();
        let ready = !edited.command.is_empty() && !shown.checking;
        if ui
            .add_enabled(changed && ready, egui::Button::new("Apply"))
            .clicked()
        {
            self.bridge.check_engine(edited);
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label("Name on the boards");
            ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(180.0));
            let renamed = self.name.trim() != shown.name && !self.name.trim().is_empty();
            if ui
                .add_enabled(renamed, egui::Button::new("Rename"))
                .clicked()
            {
                self.bridge.rename(&self.name);
            }
        });
    }

    fn boards(&self, ui: &mut egui::Ui, shown: &Shown) {
        ui.label(RichText::new("Boards").strong().size(16.0));
        if shown.boards.is_empty() {
            ui.label(
                RichText::new("No board paired yet. On a board: Settings › Computer engine.")
                    .weak(),
            );
        }
        for board in &shown.boards {
            ui.horizontal(|ui| {
                ui.label(&board.name);
                if board.outdated {
                    ui.label(RichText::new("must pair again").color(RED));
                } else if board.connected {
                    ui.label(RichText::new("connected").color(GREEN));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .small_button("Forget")
                        .on_hover_text("It must pair again")
                        .clicked()
                    {
                        self.bridge.forget(&board.id);
                    }
                });
            });
        }
    }
}

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let shown = self.shown();
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.heading("FemtoChess bridge");
                self.status(ui, &shown);
                ui.add_space(10.0);
                self.asking(ui, &shown);
                ui.separator();
                self.engine(ui, &shown);
                ui.separator();
                self.boards(ui, &shown);
                ui.separator();
                egui::CollapsingHeader::new("Activity")
                    .default_open(false)
                    .show(ui, |ui| {
                        for line in &shown.log {
                            ui.label(RichText::new(line).weak());
                        }
                    });
            });
        });
        // A pairing waits for an answer within a time: its countdown moves.
        if !shown.asking.is_empty() {
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
    }
}
