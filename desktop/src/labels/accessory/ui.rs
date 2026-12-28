use super::*;
use crate::{
    preview::{Preview, Request},
    printer::{Fit, Printer},
    project, slicer,
};
use eframe::egui::{self, Ui};
use scad_engine::Format;
use std::path::Path;
use workbox_cad_ui::SolidView;

impl Part {
    fn title(self) -> &'static str {
        match self {
            Self::Socket => "Socket test fit",
            Self::Negative => "Socket negative volume",
            Self::Vertical => "Vertical socket test fit",
            Self::VerticalNegative => "Vertical socket negative volume",
            Self::Spacer => "Label spacer",
        }
    }
    fn file(self) -> &'static str {
        match self {
            Self::Socket => "socket-test-fit",
            Self::Negative => "socket-negative",
            Self::Vertical => "vertical-socket-test-fit",
            Self::VerticalNegative => "vertical-socket-negative",
            Self::Spacer => "label-spacer",
        }
    }
    fn help(self) -> &'static str {
        match self {
            Self::Socket => {
                "Print this socket first. Press the label into the opening and check that it clicks into place."
            }
            Self::Negative => {
                "Subtract this volume from your bin in CAD to cut a front-loading label slot."
            }
            Self::Vertical => {
                "Print this upright socket to check how a label slides in from the side."
            }
            Self::VerticalNegative => {
                "Subtract this volume from your bin in CAD to cut a side-loading slot."
            }
            Self::Spacer => {
                "Place this flat shim behind a loose label. Start with one printable layer and check that the latch still engages."
            }
        }
    }
}

#[derive(Default)]
pub struct Accessories {
    drag_revision: Option<u64>,
    design: Design,
    requested: Option<Design>,
    shown: Option<Design>,
    worker: Option<Preview>,
    revision: u64,
    mesh: Option<Arc<Geometry>>,
    size: [f64; 3],
    view: SolidView,
    pub(in crate::labels) failure: Option<String>,
    message: Option<String>,
}
impl Design {
    pub fn fixture(name: &str) -> Self {
        let part = Part::ALL
            .into_iter()
            .find(|p| p.file() == name)
            .expect("Unknown accessory fixture");
        Self {
            part,
            ..Default::default()
        }
    }
}
impl Accessories {
    pub fn sync(
        &mut self,
        history: &mut project::History,
        ui: &mut Ui,
        frame: &eframe::Frame,
        error: &mut Option<String>,
        editor: &mut workbox_scad_ui::Workbench,
    ) {
        let saved = history.project().accessory.unwrap_or_default();
        self.design = saved;
        self.show(
            ui,
            frame,
            history.project().printer.as_ref(),
            error.as_deref(),
            editor,
        );
        if self.design != saved {
            if let Err(e) = history.set_accessory(self.design, self.drag_revision) {
                *error = Some(e);
                return;
            }
            self.drag_revision = Some(history.revision());
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.drag_revision = None;
        }
    }
    pub fn ready(&self) -> bool {
        self.mesh.is_some() && self.requested == Some(self.design)
    }
    fn export(&self, path: &Path, fmt: Format, printer: Option<&Printer>) -> Result<(), String> {
        if !self.ready() {
            return Err("Wait for the current accessory preview.".into());
        }
        let Some(Geometry::Solid(mesh)) = self.mesh.as_deref() else {
            return Err("Select a solid accessory.".into());
        };
        let before = project::stamp(path)?;
        let bytes = crate::queue::export::encode_mesh(mesh, fmt, printer)?;
        project::write_with(path, before, |file| {
            use std::io::Write;
            file.write_all(&bytes).map_err(|e| e.to_string())
        })
    }
    pub fn capture(&self, folder: &Path) -> Result<(), String> {
        self.export(&folder.join("accessory.stl"), Format::StlBinary, None)?;
        self.export(&folder.join("accessory.3mf"), Format::ThreeMf, None)
    }
    pub fn output(&mut self, ui: &mut Ui, printer: Option<&Printer>) {
        if let Some((ext, fmt)) = crate::shell::export_menu(ui, self.ready())
            && let Some(path) = rfd::FileDialog::new()
                .add_filter(ext, &[ext])
                .set_file_name(format!("{}.{ext}", self.design.part.file()))
                .save_file()
        {
            self.message = self.export(&path, fmt, printer).err();
        }
    }
    fn controls(&mut self, ui: &mut Ui) {
        crate::shell::section(ui, "Accessory");
        for part in Part::ALL {
            let btn = egui::Button::new((part.title(), egui::Atom::grow()))
                .selected(self.design.part == part)
                .frame_when_inactive(self.design.part == part)
                .truncate();
            if ui
                .add_sized([ui.available_width(), 30.], btn)
                .on_hover_text(part.title())
                .clicked()
            {
                self.design.part = part;
            }
        }
        crate::shell::section(ui, "Dimensions");
        crate::shell::field_response(ui, "Width", |ui| {
            ui.add_sized(
                [ui.available_width(), 28.],
                egui::DragValue::new(&mut self.design.width)
                    .range(0.3..=8.)
                    .speed(0.1)
                    .suffix(" U"),
            )
        });
        if self.design.part == Part::Spacer {
            crate::shell::field_response(ui, "Thickness", |ui| {
                ui.add_sized(
                    [ui.available_width(), 28.],
                    egui::DragValue::new(&mut self.design.thickness)
                        .range(0.05..=0.6)
                        .speed(0.05)
                        .suffix(" mm"),
                )
            });
        }
        ui.weak(format!(
            "Fits a {:.1} mm label",
            self.design.width * 42. - 6.
        ));
        crate::shell::section(ui, "How to use");
        ui.label(self.design.part.help());
    }
    fn refresh(&mut self, ui: &Ui, frame: &eframe::Frame) {
        if self.requested != Some(self.design) {
            self.mesh = None;
            self.revision += 1;
            self.message = None;
            let w = self
                .worker
                .get_or_insert_with(|| Preview::new(ui.ctx().clone()));
            self.failure = w
                .start(self.revision, Request::Accessory(self.design))
                .err();
            self.requested = Some(self.design);
        }
        if let Some((result, _)) = self.worker.as_ref().and_then(|w| w.poll(self.revision)) {
            self.failure = result
                .and_then(|g| {
                    let Geometry::Solid(m) = g.as_ref() else {
                        return Err("Expected a solid.".into());
                    };
                    self.size = m.bounds().ok_or("Empty accessory.")?.size();
                    self.view.replace(
                        frame.wgpu_render_state().ok_or("GPU unavailable.")?,
                        g.clone(),
                    )?;
                    if self.shown.is_none_or(|old| {
                        old.part != self.design.part || old.width != self.design.width
                    }) {
                        self.view.fit();
                    }
                    self.shown = Some(self.design);
                    self.mesh = Some(g);
                    Ok(())
                })
                .err();
        }
    }
    fn show(
        &mut self,
        ui: &mut Ui,
        frame: &eframe::Frame,
        printer: Option<&Printer>,
        error: Option<&str>,
        editor: &mut workbox_scad_ui::Workbench,
    ) {
        let canvas = crate::shell::sidebar(ui, "accessory-editor", |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| self.controls(ui));
        });
        canvas.show(ui, |ui| {
            self.refresh(ui, frame);
            if let Some(message) = error
                && self.failure.is_none()
            {
                ui.colored_label(ui.visuals().error_fg_color, message);
            }
            if let Some(err) = &self.failure {
                ui.colored_label(ui.visuals().error_fg_color, err);
                return;
            }
            if self.shown.is_none() {
                ui.spinner();
                return;
            }
            let [x, y, z] = self.size;
            let part = self.design.part;
            ui.horizontal_wrapped(|ui| {
                if self.ready() {
                    ui.strong(format!("{x:.2} × {y:.2} × {z:.2} mm"));
                } else {
                    ui.label("Updating preview…");
                    ui.disable();
                }
                if let Some(result) = slicer::menu(ui, printer, part.file(), |path| {
                    self.export(path, Format::ThreeMf, printer)
                }) {
                    self.message = result.err();
                }
            });
            if let Some(message) = &self.message {
                ui.colored_label(ui.visuals().error_fg_color, message);
            }
            if part.negative() {
                ui.weak("CAD cutting tool · Use as a negative volume.");
            } else if self.ready()
                && let Some(p) = printer
            {
                match p.fit(self.size) {
                    Fit::Fits => {}
                    Fit::Rotate => {
                        ui.weak("Rotate 90° to fit this build plate.");
                    }
                    Fit::TooLarge => {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            "This part exceeds the selected build volume.",
                        );
                    }
                }
            }
            editor.show_model_view(ui, &mut self.view);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};
    #[test]
    fn switching_part_disables_stale_exports() {
        let mut a = Accessories::default();
        a.requested = Some(a.design);
        a.mesh = Some(a.design.render(&mut Engine::default(), &|| false).unwrap());
        let mut h = Harness::new_ui_state(|ui, state: &mut Accessories| state.controls(ui), a);
        h.run();
        assert!(h.state().ready());
        h.get_by_label("Label spacer").click();
        h.run();
        assert_eq!(h.state().design.part, Part::Spacer);
        h.get_by_label("Thickness");
        assert!(!h.state().ready());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stale.stl");
        assert!(h.state().export(&path, Format::StlBinary, None).is_err());
        assert!(!path.exists());
    }
}
