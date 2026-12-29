mod insert;
use super::*;
use crate::{
    Desktop,
    preview::{Preview, Request},
    printer::Fit,
    project, shell, slicer,
};
use eframe::egui::{self, Button, DragValue, Ui};
use scad_engine::Format;
use std::path::Path;
use workbox_cad_ui::{SolidView, theme::toggle};

#[derive(Default)]
pub struct Workbench {
    prompt: Option<insert::Prompt>,
    detached: bool,
    part: Part,
    angle: Option<u8>,
    hide: bool,
    hide_bins: bool,
    bins: Option<crate::layout::Layout>,
    requested: Option<(Design, Part, u8, bool)>,
    shown: Option<Part>,
    drag: Option<u64>,
    worker: Option<Preview>,
    revision: u64,
    mesh: Option<Arc<Geometry>>,
    view: SolidView,
    error: Option<String>,
    notice: Option<String>,
    saving: Option<std::thread::JoinHandle<Result<(), String>>>,
}
impl Desktop {
    pub fn case_ui(&mut self, ui: &mut Ui, frame: &eframe::Frame) {
        let mut queue = false;
        crate::shell::tools(ui, self.mark.id(), crate::Tab::Cases, |ui| {
            if cfg!(feature = "customizer") {
                ui.strong("Rugged case");
            }
            crate::shell::output_tools(ui, |ui| {
                queue = ui
                    .add(workbox_cad_ui::theme::primary("Add to queue"))
                    .on_hover_text("Add one complete case kit to the print queue")
                    .clicked();
                let w = &mut self.case;
                crate::shell::export_dropdown(ui, w.saving.is_none(), |ui| {
                    let d = self.history.project().rugged.clone().unwrap_or_default();
                    if !w.part.assembly() {
                        let printer = self
                            .history
                            .project()
                            .printer
                            .clone()
                            .unwrap_or_else(crate::baseplate::default_printer);
                        ui.add_enabled_ui(
                            w.ready()
                                && w.requested
                                    .as_ref()
                                    .is_some_and(|(old, p, ..)| old == &d && *p == w.part),
                            |ui| {
                                for (ext, fmt) in
                                    [("3mf", Format::ThreeMf), ("stl", Format::StlBinary)]
                                {
                                    let multi = w.part == Part::Label
                                        && d.inserted().is_some_and(|l| l.flush());
                                    if ui
                                        .add_enabled(
                                            !(multi && ext == "stl"),
                                            Button::new(format!(
                                                "{} · {}…",
                                                ext.to_uppercase(),
                                                w.part.title()
                                            )),
                                        )
                                        .on_disabled_hover_text(
                                            "Use 3MF to preserve both materials.",
                                        )
                                        .clicked()
                                        && let Some(path) = rfd::FileDialog::new()
                                            .set_file_name(format!("case-{}.{ext}", w.part.key()))
                                            .save_file()
                                    {
                                        ui.close();
                                        w.notice = w.export(&path, fmt, &printer).err();
                                    }
                                }
                            },
                        );
                        ui.separator();
                    }
                    if ui
                        .add_enabled(w.saving.is_none(), Button::new("Case kit · ZIP…"))
                        .on_hover_text("Separate 3MF files and a parts list")
                        .clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .set_file_name("case-kit.zip")
                            .save_file()
                    {
                        ui.close();
                        match project::stamp(&path) {
                            Ok(before) => {
                                let design =
                                    self.history.project().rugged.clone().unwrap_or_default();
                                let printer = self
                                    .history
                                    .project()
                                    .printer
                                    .clone()
                                    .unwrap_or_else(crate::baseplate::default_printer);
                                w.saving = Some(std::thread::spawn(move || {
                                    let bytes = design.kit(&printer)?;
                                    project::write_with(&path, before, |f| {
                                        use std::io::Write;
                                        f.write_all(&bytes).map_err(|e| e.to_string())
                                    })
                                }));
                            }
                            Err(e) => w.notice = Some(e),
                        }
                    }
                });
                self.printer_button(ui);
            });
        });
        if let Some(err) = &self.error {
            egui::Panel::top("cases-error").show(ui, |ui| {
                ui.colored_label(ui.visuals().error_fg_color, err);
            });
        }
        let saved = self.history.project().rugged.clone().unwrap_or_default();
        let mut d = saved.clone();
        let mut plan_case = false;
        let mut design_label = false;
        let mut queue_bins = false;
        let mut edit = None;
        let canvas = self.model_panel(ui, "case-panel", |app, ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.;
                    d.dimensions(ui);
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Design interior").clicked() {
                            plan_case = true;
                        }
                        if let Some(p) = &app.history.project().interior
                            && !p.tiles.is_empty()
                        {
                            let n = p.tiles.len();
                            let cells = p.used_cells();
                            ui.weak(format!(
                                "{n} {} · {cells} cells",
                                if n == 1 { "bin" } else { "bins" }
                            ));
                        }
                    });
                    if let Some(plan) = &app.history.project().interior {
                        if let Err(e) = d.check_plan(plan) {
                            ui.colored_label(ui.visuals().warn_fg_color, e);
                        } else if !plan.tiles.is_empty() {
                            let mut show = !app.case.hide_bins;
                            toggle(ui, "Show planned bins", &mut show);
                            app.case.hide_bins = !show;
                            queue_bins = ui
                                .add_sized(
                                    [ui.available_width(), 30.],
                                    workbox_cad_ui::theme::primary("Queue case with bins"),
                                )
                                .on_hover_text(
                                    "Include named snap labels and all printable case parts",
                                )
                                .clicked();
                        }
                    }
                    d.controls(ui);
                    if d.detach_changed(&saved) {
                        app.case.detached = true;
                    }
                    let project = app.history.project();
                    design_label = app.case.nameplate_controls(
                        ui,
                        &mut d,
                        &project.label_defaults,
                        project.printer.as_ref().is_none_or(|p| p.ams),
                    );
                    d.construction(ui);
                    if d.detach_changed(&saved) {
                        app.case.detached = true;
                    }
                });
        });
        let printer = self
            .history
            .project()
            .printer
            .clone()
            .unwrap_or_else(crate::baseplate::default_printer);

        let w = &mut self.case;
        if d != saved {
            if let Err(e) = self.history.set_rugged(d.clone(), w.drag) {
                self.error = Some(e);
                return;
            }
            w.drag = Some(self.history.revision());
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            w.drag = None;
        }
        canvas.show(ui, |ui| {
            let wide = ui.available_width() >= 810.;
            let parts = d.parts();
            if !w.part.assembly() && !parts.iter().any(|(p, _)| *p == w.part) {
                w.part = Part::Open;
            }
            ui.horizontal_wrapped(|ui| {
                for (p, name) in [
                    (Part::Open, "Open"),
                    (Part::Closed, "Closed"),
                    (Part::Exploded, "Exploded"),
                ] {
                    if ui.selectable_value(&mut w.part, p, name).clicked()
                        && p == Part::Open
                        && w.angle == Some(0)
                    {
                        w.angle = None;
                    }
                }
                ui.separator();
                egui::ComboBox::from_id_salt("case-parts")
                    .selected_text(if w.part.assembly() {
                        "Inspect part"
                    } else {
                        w.part.title()
                    })
                    .show_ui(ui, |ui| {
                        for (p, n) in parts {
                            ui.selectable_value(&mut w.part, p, format!("{}  × {n}", p.title()));
                        }
                    });
                if wide {
                    ui.separator();
                } else {
                    ui.end_row();
                }
                if w.part.assembly() {
                    let mut angle = if w.part == Part::Closed {
                        0
                    } else {
                        w.angle.unwrap_or(120)
                    };
                    if ui
                        .add(
                            egui::Slider::new(&mut angle, 0..=120)
                                .step_by(5.)
                                .suffix("°")
                                .text("Opening"),
                        )
                        .changed()
                    {
                        w.angle = Some(angle);
                        if w.part != Part::Exploded {
                            w.part = if angle == 0 { Part::Closed } else { Part::Open };
                        }
                    }
                    let mut hardware = !w.hide;
                    ui.checkbox(&mut hardware, "Hardware");
                    w.hide = !hardware;
                }
                if !w.part.assembly() {
                    ui.add_enabled_ui(
                        w.requested
                            .as_ref()
                            .is_some_and(|(old, p, ..)| old == &d && *p == w.part)
                            && w.ready(),
                        |ui| {
                            if ui
                                .add_enabled(
                                    w.part != Part::Label || d.inserted().is_none(),
                                    Button::new("Edit in SCAD…"),
                                )
                                .on_hover_text(
                                    "Choose a folder for an independent, editable project.",
                                )
                                .on_disabled_hover_text("Edit the fitted nameplate in Labels.")
                                .clicked()
                                && let Some(folder) = rfd::FileDialog::new()
                                    .set_title("Choose where to create the SCAD project")
                                    .pick_folder()
                            {
                                edit = Some(d.scad_copy(&folder, w.part));
                            }
                            if let Some(result) = slicer::menu(
                                ui,
                                self.history.project().printer.as_ref(),
                                w.part.key(),
                                |path| w.export(path, Format::ThreeMf, &printer),
                            ) {
                                w.notice = result.err();
                            }
                        },
                    );
                }
            });
            let contents = d
                .parts()
                .into_iter()
                .map(|(p, n)| format!("{n} × {}", p.title()))
                .collect::<Vec<_>>()
                .join("   ·   ");
            let plan = self.history.project().interior.as_ref().filter(|plan| {
                w.part.assembly()
                    && !w.hide_bins
                    && !plan.tiles.is_empty()
                    && d.check_plan(plan).is_ok()
            });
            w.refresh(ui, frame, d, plan);
            if w.saving.as_ref().is_some_and(|t| t.is_finished()) {
                w.notice = Some(match w.saving.take().unwrap().join() {
                    Ok(Ok(())) => "Kit saved.".into(),
                    Ok(Err(e)) => e,
                    Err(_) => "Kit generation stopped.".into(),
                });
            }
            if w.saving.is_some() {
                ui.weak("Preparing printable parts…");
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(100));
            }
            if let Some(msg) = &w.notice {
                ui.label(msg);
            }
            if let Some(err) = &w.error {
                ui.colored_label(ui.visuals().error_fg_color, err);
            } else if let Some(Geometry::Solid(m)) = w.mesh.as_deref() {
                let size = m.bounds().unwrap().size();
                let [x, y, z] = size;
                ui.horizontal_wrapped(|ui| {
                    ui.weak(format!(
                        "{}   ·   {x:.1} × {y:.1} × {z:.1} mm",
                        w.part.title()
                    ));
                    if w.part.assembly() && wide {
                        ui.separator();
                        ui.add(egui::Label::new(egui::RichText::new(contents).weak()).truncate());
                    }
                    if !w.part.assembly() {
                        let fallback = crate::baseplate::default_printer();
                        let p = self.history.project().printer.as_ref().unwrap_or(&fallback);
                        match p.fit(size) {
                            Fit::TooLarge => {
                                ui.colored_label(
                                    ui.visuals().warn_fg_color,
                                    format!("Exceeds {} × {} × {} mm", p.width, p.depth, p.height),
                                );
                            }
                            Fit::Rotate => {
                                ui.weak("Rotate 90° to fit.");
                            }
                            Fit::Fits => {}
                        }
                    }
                });
            } else {
                ui.weak("Updating case…");
            }
            self.editor.show_model_view(ui, &mut w.view);
        });
        if let Some(result) = edit {
            match result.and_then(|root| {
                self.editor
                    .open_folder(&root, Some(&root.join("main.scad")))?;
                Ok(root)
            }) {
                Ok(root) if self.editor.dirty() => {
                    w.notice = Some(format!(
                        "Kept your SCAD edits. Saved a copy in {}.",
                        root.display()
                    ))
                }
                Ok(_) => {
                    self.tab = crate::Tab::Scad;
                    ui.ctx().request_repaint();
                }
                Err(e) => w.notice = Some(e),
            }
        }
        self.nameplate_handoff(ui, design_label);
        if plan_case {
            if self.history.project().interior.is_none()
                && let Err(e) = self.history.set_interior(
                    self.history
                        .project()
                        .rugged
                        .clone()
                        .unwrap_or_default()
                        .blank_plan(),
                )
            {
                self.error = Some(e);
                return;
            }
            self.planner = crate::layout_ui::Planner::interior();
            self.tab = crate::Tab::Layout;
            self.error = None;
            ui.ctx().request_repaint();
        }
        if queue || queue_bins {
            match self.history.queue_kit(queue_bins) {
                Ok(()) => self.tab = crate::Tab::Queue,
                Err(e) => self.error = Some(e),
            }
        }
    }
}
impl Workbench {
    pub fn new(base: bool) -> Self {
        Self {
            part: if base { Part::Base } else { Part::Open },
            ..Default::default()
        }
    }
    pub fn reset(&mut self) {
        self.shown = None;
        self.prompt = None;
        self.detached = false;
        self.drag = None;
        self.notice = None;
        self.part = Part::Open;
        self.angle = None;
        self.hide = false;
        self.hide_bins = false;
    }
    pub fn ready(&self) -> bool {
        self.mesh.is_some()
    }
    fn refresh(
        &mut self,
        ui: &Ui,
        frame: &eframe::Frame,
        d: Design,
        plan: Option<&crate::layout::Layout>,
    ) {
        let key = (
            d,
            self.part,
            if self.part == Part::Closed {
                0
            } else {
                self.angle.unwrap_or(120)
            },
            !self.hide,
        );
        if self.requested.as_ref() != Some(&key) || self.bins.as_ref() != plan {
            self.bins = plan.cloned();
            self.mesh = None;
            self.notice = None;
            self.revision += 1;
            let worker = self
                .worker
                .get_or_insert_with(|| Preview::new(ui.ctx().clone()));
            self.error = worker
                .start(
                    self.revision,
                    Request::Case(
                        key.0.clone(),
                        key.1,
                        key.2,
                        key.3,
                        plan.cloned().map(Box::new),
                    ),
                )
                .err();
            self.requested = Some(key);
        }
        if let Some((result, _)) = self.worker.as_ref().and_then(|w| w.poll(self.revision)) {
            self.error = result
                .and_then(|g| {
                    let display = if let Some((d, Part::Lid, ..)) = &self.requested
                        && d.window
                        && let Geometry::Solid(m) = g.as_ref()
                    {
                        let mut scene = m.clone();
                        scene.append(&d.sheet_mesh(Part::Lid, 0, [0.; 4]));
                        Arc::new(Geometry::Solid(scene))
                    } else {
                        g.clone()
                    };
                    self.view.replace(
                        frame.wgpu_render_state().ok_or("GPU unavailable.")?,
                        display,
                    )?;
                    if self.shown != Some(self.part) {
                        if self.part == Part::Label
                            && let Geometry::Solid(m) = g.as_ref()
                        {
                            crate::labels::frame_plate(
                                &mut self.view,
                                m.bounds().ok_or("Empty plate.")?,
                            );
                        } else {
                            self.view.fit();
                        }
                    }
                    self.shown = Some(self.part);
                    self.mesh = Some(g);
                    Ok(())
                })
                .err();
        }
    }
    fn export(
        &self,
        path: &Path,
        fmt: Format,
        printer: &crate::printer::Printer,
    ) -> Result<(), String> {
        let mesh = self.mesh.as_deref().ok_or("Wait for the preview.")?;
        let (d, part, ..) = self
            .requested
            .as_ref()
            .ok_or("Wait for the current design.")?;
        project::write(path, &d.encode(*part, mesh, fmt, printer)?)
    }
    pub fn capture(&self, path: &Path) -> Result<(), String> {
        let d = &self.requested.as_ref().unwrap().0;
        let printer = crate::baseplate::default_printer();
        project::write(&path.join("kit.zip"), &d.kit(&printer)?)?;
        if self.part == Part::Label {
            self.export(&path.join("nameplate.3mf"), Format::ThreeMf, &printer)?;
        }
        let g = d.render(&mut Engine::default(), Part::Base, 0, true, &|| false)?;
        for (file, fmt) in [
            ("base.3mf", Format::ThreeMf),
            ("base.stl", Format::StlBinary),
        ] {
            project::write(&path.join(file), &d.encode(Part::Base, &g, fmt, &printer)?)?;
        }
        Ok(())
    }
}
impl Design {
    fn dimensions(&mut self, ui: &mut Ui) {
        if !shell::group(
            ui,
            "Case dimensions",
            format!(
                "{} × {} · {} U",
                self.width,
                self.depth,
                self.bottom + self.lid
            ),
            false,
        ) {
            return;
        }
        for row in [
            [
                ("Width", &mut self.width, 1, 12),
                ("Depth", &mut self.depth, 1, 12),
            ],
            [
                ("Base U", &mut self.bottom, 3, 30),
                ("Lid U", &mut self.lid, 1, 10),
            ],
        ] {
            ui.columns(2, |cols| {
                for (col, (label, v, min, max)) in cols.iter_mut().zip(row) {
                    col.spacing_mut().item_spacing.y = 2.;
                    let id = col.small(label).id;
                    col.add_sized(
                        [col.available_width(), 29.],
                        DragValue::new(v).range(min..=max).speed(0.1),
                    )
                    .labelled_by(id);
                }
            });
        }
        ui.weak(format!(
            "{} × {} mm grid  ·  {} U total",
            42 * u16::from(self.width),
            42 * u16::from(self.depth),
            self.bottom + self.lid
        ));
    }
    fn controls(&mut self, ui: &mut Ui) {
        let draw = self.bottom + self.lid >= 9;
        let latch = if draw { "draw" } else { "clip" };
        let linked = self.depth >= 2;
        let active = self.stack
            && !self.window
            && self.hold_bins
            && (!linked || self.clips)
            && self.latch == latch;
        if self.insert.is_some() && (!self.stack || self.latch != latch) {
            ui.weak(
                "Applying this style detaches the custom nameplate. You can reapply it in Labels.",
            );
        }
        let description = format!(
            "Solid stacking lid, bin retainers and {latch} latches{}",
            if linked {
                " with side stacking clips."
            } else {
                ". Side clips need two cells of depth."
            }
        );
        if ui
            .add_sized(
                [ui.available_width(), 29.],
                shell::option_button(ui, active, "Stacking tool case"),
            )
            .on_hover_text(description)
            .clicked()
        {
            self.stack = true;
            self.window = false;
            self.hold_bins = true;
            self.clips = linked;
            self.latch = latch.into();
        }
        let lid = match (self.window, self.stack) {
            (true, true) => "Clear stacking",
            (true, false) => "Clear acrylic",
            (false, true) => "Stacking",
            _ => "Smooth",
        };
        if shell::group(ui, "Lid", lid, false) {
            for (clear, labels) in [
                (false, ["Smooth", "Stacking"]),
                (true, ["Clear acrylic", "Clear stacking"]),
            ] {
                ui.columns(2, |cols| {
                    for ((col, name), stack) in cols.iter_mut().zip(labels).zip([false, true]) {
                        let selected = (self.window, self.stack) == (clear, stack);
                        if col
                            .add_sized(
                                [col.available_width(), 29.],
                                shell::option_button(col, selected, name),
                            )
                            .clicked()
                        {
                            self.window = clear;
                            self.stack = stack;
                        }
                    }
                });
            }
            if self.stack && self.window {
                self.lid = self.lid.max(2);
            }
            if self.stack {
                toggle(ui, "Hold bins in place", &mut self.hold_bins);
            }
            if self.window {
                for (name, v, low, high) in [
                    ("Sheet", &mut self.sheet, 1., 3.),
                    ("Gap per side", &mut self.play, 0.1, 0.6),
                    ("Layer", &mut self.layer, 0.1, 0.32),
                ] {
                    shell::field_response(ui, name, |ui| {
                        ui.add_sized(
                            [ui.available_width(), 29.],
                            DragValue::new(v)
                                .range(low..=high)
                                .speed(0.01)
                                .suffix(" mm"),
                        )
                    });
                }
                if !self.stack {
                    toggle(ui, "Grid over acrylic", &mut self.bars);
                }
                let after = self.insertion().after;
                let height = f64::from(after) * self.layer;
                let x = u16::from(self.width) * 42 - 14;
                let y = u16::from(self.depth) * 42 - 14;
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.strong(format!("Pause after layer {after}  ·  Z {height:.3} mm"));
                    ui.label(format!("{x} × {y} mm acrylic  ·  R3 corners"));
                    ui.weak("Check the pause in the slicer. Add it manually for STL.");
                    ui.collapsing("Insertion instructions", |ui| {
                        ui.label(self.pause());
                    });
                });
            }
        }
        if !draw {
            self.latch = "clip".into();
        }
        if !shell::group(
            ui,
            "Hardware",
            if self.latch == "clip" {
                "Clip latch"
            } else {
                "Draw latch"
            },
            false,
        ) {
            return;
        }
        shell::field(ui, "Latch", |ui| {
            ui.columns(2, |cols| {
                for (col, (key, name, enabled)) in cols
                    .iter_mut()
                    .zip([("clip", "Clip", true), ("draw", "Draw", draw)])
                {
                    let size = egui::vec2(col.available_width(), 29.);
                    if col
                        .add_enabled(
                            enabled,
                            shell::option_button(col, self.latch == key, name).min_size(size),
                        )
                        .on_disabled_hover_text("Requires 9 U total height.")
                        .clicked()
                    {
                        self.latch = key.into();
                    }
                }
            });
        });
        shell::field(ui, "Screw", |ui| {
            ui.columns(2, |cols| {
                for (col, length) in cols.iter_mut().zip([30, 40]) {
                    if col
                        .add_sized(
                            [col.available_width(), 29.],
                            shell::option_button(
                                col,
                                self.screw == length,
                                format!("M3 × {length} mm"),
                            ),
                        )
                        .clicked()
                    {
                        self.screw = length;
                    }
                }
            });
        });
        ui.weak(self.screws());
        ui.add_enabled_ui(self.width >= 4 && self.bottom >= 6, |ui| {
            toggle(ui, "Carry handle", &mut self.handle)
        })
        .response
        .on_disabled_hover_text("Requires 4 cells across and a 6 U base.");
        ui.add_enabled_ui(self.depth >= 2, |ui| {
            toggle(ui, "Side stacking clips", &mut self.clips)
        });
        ui.add_enabled_ui(self.width >= 3, |ui| {
            toggle(ui, "Slide-in label", &mut self.label)
        });
        if self.label() && self.insert.is_none() {
            ui.add(
                egui::TextEdit::singleline(&mut self.text)
                    .hint_text("Label text")
                    .char_limit(60)
                    .desired_width(f32::INFINITY),
            );
            self.text.retain(|c| c.is_ascii_graphic() || c == ' ');
            ui.add(
                egui::Slider::new(&mut self.size, 3.0..=20.)
                    .suffix(" mm")
                    .text("Text size"),
            );
        }
    }
    fn construction(&mut self, ui: &mut Ui) {
        ui.separator();
        ui.collapsing("Construction", |ui| {
            for (title, value, choices) in [
                (
                    "Base",
                    &mut self.base,
                    [
                        ("minimal", "Minimal"),
                        ("thick", "Thick"),
                        ("enabled", "Grid"),
                        ("enabled_full", "Full grid"),
                    ],
                ),
                (
                    "Seal",
                    &mut self.seal,
                    [
                        ("wedge", "Wedge"),
                        ("square", "Square"),
                        ("filament-1.75mm", "1.75 mm filament"),
                        ("none", "None"),
                    ],
                ),
            ] {
                shell::field_response(ui, title, |ui| {
                    egui::ComboBox::from_id_salt(title)
                        .width(ui.available_width())
                        .selected_text(choices.iter().find(|v| v.0 == value).unwrap().1)
                        .show_ui(ui, |ui| {
                            for (key, name) in choices {
                                ui.selectable_value(value, key.into(), name);
                            }
                        })
                        .response
                });
            }
            toggle(ui, "Reinforced corners", &mut self.corners);
            toggle(ui, "Front lid grip", &mut self.grip);
            toggle(ui, "Hinge stops", &mut self.stops);
            ui.add_enabled_ui(self.width >= 5, |ui| {
                toggle(ui, "Third hinge", &mut self.third)
            });
        });
        ui.add_space(6.);
        ui.hyperlink_to("smkent / bulbasaur0 · CC BY-SA 4.0","https://github.com/smkent/monoscad/tree/75d44f287daa04e555bb1436125bb62afc413a97/gridfinity/rugged-box");
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};
    #[test]
    fn stacking_tool_case_respects_case_size() {
        for (depth, bottom, latch) in [(1, 4, "clip"), (3, 4, "clip"), (5, 7, "draw")] {
            let design = Design {
                depth,
                bottom,
                window: true,
                ..Design::default()
            };
            let mut h = Harness::new_ui_state(|ui, d: &mut Design| d.controls(ui), design);
            h.run();
            h.get_by_label("Stacking tool case").click();
            h.run();
            let d = h.state();
            assert!(d.stack && !d.window && d.hold_bins);
            assert_eq!(d.latch, latch);
            assert_eq!(d.clips, depth >= 2);
            assert_eq!((d.depth, d.bottom, d.lid), (depth, bottom, 2));
            d.validate().unwrap();
        }
    }
    #[test]
    fn clear_lid_controls() {
        let mut h = Harness::new_ui_state(|ui, d: &mut Design| d.controls(ui), Design::default());
        h.run();
        h.get_by_label("Clear acrylic").click();
        h.run();
        assert!(h.state().window && !h.state().stack);
        h.get_by_label("Grid over acrylic").click();
        h.run();
        assert!(!h.state().bars);
        h.get_by_label("Clear stacking").click();
        h.run();
        assert!(h.query_by_label("Grid over acrylic").is_none());
        h.get_by_label("Hold bins in place").click();
        h.run();
        assert!(h.state().stack && !h.state().hold_bins);
        h.get_by_label("Smooth").click();
        h.run();
        assert!(!h.state().stack && !h.state().window);
    }
}
