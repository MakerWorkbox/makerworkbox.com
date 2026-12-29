use super::*;
use crate::{
    Desktop, Tab,
    preview::{Preview, Request},
    shell,
};
use eframe::egui::{self, Ui};
use workbox_cad_ui::{SolidView, theme::primary};

#[derive(Default)]
pub struct Workbench {
    worker: Option<Preview>,
    generation: u64,
    requested: Option<Design>,
    view: SolidView,
    mesh: Option<Arc<Geometry>>,
    files: Option<Arc<MemoryFiles>>,
    failure: Option<String>,
    initialized: bool,
    download: Option<download::Download>,
}

impl Workbench {
    pub fn ready(&self) -> bool {
        self.mesh.is_some()
    }
    pub fn connection_preview() -> Self {
        Self {
            initialized: true,
            ..Default::default()
        }
    }
    pub fn awaiting_library(&self) -> bool {
        self.initialized
            && self.files.is_none()
            && self.download.is_none()
            && self.failure.is_none()
    }
    fn load(&mut self, result: Result<MemoryFiles, String>) {
        match result {
            Ok(files) => {
                self.files = Some(Arc::new(files));
                self.failure = None;
                self.requested = None;
            }
            Err(e) => self.failure = Some(e),
        }
    }
    fn update(&mut self, ui: &Ui, frame: &eframe::Frame, d: &Design) {
        if !self.initialized {
            self.initialized = true;
            if let Some(result) = local_library() {
                self.load(result);
            }
        }
        if let Some(download) = &self.download {
            if let Some(result) = download.poll() {
                self.download = None;
                self.load(result);
            } else {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        let Some(files) = &self.files else {
            return;
        };
        let worker = self
            .worker
            .get_or_insert_with(|| Preview::new(ui.ctx().clone()));
        if self.requested.as_ref() != Some(d) {
            self.generation += 1;
            self.mesh = None;
            worker.cancel(self.generation);
            self.requested = Some(d.clone());
            self.failure = worker
                .start(self.generation, Request::Sbc(d.clone(), files.clone()))
                .err();
        }
        if let Some((result, _)) = worker.poll(self.generation) {
            self.failure = result
                .and_then(|g| {
                    self.view.replace(
                        frame.wgpu_render_state().ok_or("GPU unavailable.")?,
                        g.clone(),
                    )?;
                    self.mesh = Some(g);
                    Ok(())
                })
                .err();
        }
    }
}

fn choice(ui: &mut Ui, name: &str, selected: &mut usize, labels: &[&str]) {
    ui.label(name);
    egui::ComboBox::from_id_salt(name)
        .width(ui.available_width())
        .selected_text(labels[*selected])
        .show_ui(ui, |ui| {
            for (i, title) in labels.iter().enumerate() {
                ui.selectable_value(selected, i, *title);
            }
        });
}
use crate::shell::dimension;
impl Design {
    fn controls(&mut self, ui: &mut Ui) {
        ui.add_space(4.);
        choice(ui, "Board", &mut self.board, &BOARDS.map(|b| b.1));
        choice(ui, "Output", &mut self.part, &PARTS.map(|p| p.1));
        let (_, _, w, d, h) = BOARDS[self.board];
        ui.separator();
        if !shell::group(
            ui,
            "Expansion layers",
            format!("{} layers", self.layers.len()),
            false,
        ) {
            return;
        }
        let mut remove = None;
        let mut height = h;
        let mut total = self.layers.iter().map(|l| l.rise).sum::<f64>();
        for (i, l) in self.layers.iter_mut().enumerate() {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(format!("Layer {}", i + 1));
                    if ui.button("Remove").clicked() {
                        remove = Some(i);
                    }
                });
                ui.add(
                    egui::TextEdit::singleline(&mut l.label)
                        .hint_text("Layer name")
                        .char_limit(48)
                        .desired_width(f32::INFINITY),
                );
                total -= l.rise;
                dimension(
                    ui,
                    "Added height",
                    &mut l.rise,
                    0.,
                    (300. - total).min(100.),
                );
                total += l.rise;
                height += l.rise;
                choice(ui, "Port opening", &mut l.side, &SIDES);
                if l.side != 0 {
                    let limit = if l.side <= 2 { w } else { d };
                    if height < 5. {
                        ui.label("Add height to fit a port.");
                        l.side = 0;
                        return;
                    }
                    dimension(ui, "Width", &mut l.width, 1., limit - 8.);
                    dimension(ui, "Height", &mut l.height, 1., (height - 4.).min(100.));
                    dimension(
                        ui,
                        "Along wall",
                        &mut l.across,
                        4. + l.width / 2.,
                        limit - 4. - l.width / 2.,
                    );
                    dimension(
                        ui,
                        "Above seam",
                        &mut l.up,
                        1. + l.height / 2.,
                        (height - 3. - l.height / 2.).min(100.),
                    );
                }
                ui.separator();
            });
        }
        if let Some(i) = remove {
            self.layers.remove(i);
        }
        if ui
            .add_enabled(
                self.layers.len() < 8 && total < 300.,
                egui::Button::new("+ Add layer"),
            )
            .clicked()
        {
            self.layers.push(Layer {
                rise: (300. - total).min(10.),
                ..Default::default()
            });
        }
        ui.add_space(14.);
        ui.weak("SBC Case Builder and SBC Model Framework by Edward A. Kisiel · GPL-3.0-or-later");
    }
}

impl Desktop {
    pub fn sbc_ui(&mut self, ui: &mut Ui, frame: &eframe::Frame) {
        let mut design = self.history.project().sbc.clone().unwrap_or_default();
        let mut export = None;
        let mut queue = false;
        let ready =
            self.sbc.ready() && self.sbc.requested.as_ref() == Some(&design) && design.part != 3;
        shell::tools(ui, self.mark.id(), Tab::Sbc, |ui| {
            if ui.available_width() > 570. {
                ui.strong(BOARDS[design.board].1);
            }
            shell::output_tools(ui, |ui| {
                queue = ui
                    .add_enabled(ready, primary("Add to queue"))
                    .on_disabled_hover_text("Select a printable part and wait for the preview.")
                    .clicked();
                export = shell::export_menu(ui, ready);
                self.printer_button(ui);
            });
        });
        if ready && let Some(g) = &self.sbc.mesh {
            let id = BOARDS[design.board].0;
            if let Some((ext, format)) = export
                && let Geometry::Solid(m) = g.as_ref()
            {
                self.error = crate::queue::export::encode_mesh(
                    m,
                    format,
                    self.history.project().printer.as_ref(),
                )
                .and_then(|bytes| {
                    crate::customizer::save_file(&format!("{id}-case.{ext}"), ext, &bytes)
                })
                .err();
            }
            if queue {
                let part = workbox_scad_ui::PrintPart {
                    name: format!("{id} {}", PARTS[design.part].1),
                    source: 0,
                    version: self.sbc.generation,
                    geometry: g.clone(),
                };
                self.error = crate::queue::Snapshot::new(part)
                    .and_then(|scad| {
                        let mut jobs = self.history.project().jobs.clone();
                        crate::queue::Job::add(
                            &mut jobs,
                            crate::queue::Job::Scad { scad, copies: 1 },
                        );
                        self.history.set_jobs(jobs)
                    })
                    .err();
                if self.error.is_none() {
                    shell::navigate(ui.ctx(), Tab::Queue);
                }
            }
        }
        let canvas = self.model_panel(ui, "sbc-controls", |_, ui| {
            egui::ScrollArea::vertical().show(ui, |ui| design.controls(ui));
        });
        if design != self.history.project().sbc.clone().unwrap_or_default() {
            self.error = self.history.set_sbc(design).err();
        }
        let current = self.history.project().sbc.clone().unwrap_or_default();
        self.sbc.update(ui, frame, &current);
        canvas.show(ui, |ui| {
            for e in self.error.iter().chain(self.sbc.failure.iter()) {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            if self.sbc.files.is_none() {
                ui.vertical_centered(|ui| {
                    ui.add_space((ui.available_height() * 0.36 - 60.).max(8.));
                    ui.heading("SBC board library");
                    ui.add_space(6.);
                    if let Some(download) = &self.sbc.download {
                        ui.spinner();
                        ui.label(format!(
                            "Downloading from GitHub · {:.1} MiB",
                            download.mib()
                        ));
                        if ui.button("Cancel").clicked() {
                            self.sbc.download = None;
                        }
                        return;
                    }
                    ui.label("Download SBC Case Builder and SBC Model Framework from GitHub.");
                    ui.weak("About 35 MiB · Works offline after download");
                    ui.add_space(14.);
                    if ui.add_sized([172., 34.], primary("Download")).clicked() {
                        self.sbc.failure = None;
                        match download::Download::start() {
                            Ok(download) => self.sbc.download = Some(download),
                            Err(e) => self.sbc.failure = Some(e),
                        }
                        ui.ctx().request_repaint();
                    }
                    if ui.link("Choose boards.zip…").clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter("Board library", &["zip"])
                            .pick_file()
                    {
                        self.sbc.load(library(&path));
                        ui.ctx().request_repaint();
                    }
                });
            } else if self.sbc.failure.is_none() {
                let ready = self.sbc.ready();
                shell::model_preview(ui, &mut self.editor, &mut self.sbc.view, ready);
            }
        });
    }
}
