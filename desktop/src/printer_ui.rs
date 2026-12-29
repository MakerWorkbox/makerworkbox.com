use crate::{
    Desktop,
    printer::{Fit, MODELS, Printer, Slicer},
};
use eframe::egui::{self, ComboBox, DragValue, Ui};
use workbox_cad_ui::theme::{primary, toggle};

fn matching_model(p: &Printer) -> Option<&'static Printer> {
    MODELS.iter().find(|m| {
        m.name == p.name.trim()
            && m.width == p.width
            && m.depth == p.depth
            && m.height == p.height
            && m.preset == p.preset
    })
}

fn fields(ui: &mut Ui, p: &mut Printer) {
    let width = ui.available_width().min(380.);
    let label_width = (width * 0.38).min(136.);
    let control = width - label_width - ui.spacing().item_spacing.x;
    egui::Grid::new("volume")
        .num_columns(2)
        .min_col_width(label_width)
        .show(ui, |ui| {
            let model_label = ui.label("Printer model").id;
            let selected = matching_model(p);
            ComboBox::from_id_salt("models")
                .width(control)
                .truncate()
                .selected_text(selected.map_or("Custom", |m| m.name.as_str()))
                .show_ui(ui, |ui| {
                    for model in MODELS.iter() {
                        if ui
                            .selectable_label(
                                selected == Some(model),
                                format!("{}  ·  {} × {}", model.name, model.width, model.depth),
                            )
                            .clicked()
                        {
                            *p = model.clone();
                        }
                    }
                })
                .response
                .labelled_by(model_label);
            ui.end_row();
            let name_label = ui.label("Printer name").id;
            ui.add(
                egui::TextEdit::singleline(&mut p.name)
                    .hint_text("Printer name")
                    .char_limit(60)
                    .desired_width(control),
            )
            .labelled_by(name_label);
            ui.end_row();
            for (label, value, range, step) in [
                ("Bed width", &mut p.width, 56.0..=510., 1.),
                ("Bed depth", &mut p.depth, 56.0..=510., 1.),
                ("Build height", &mut p.height, 1.0..=2000., 1.),
                ("Nozzle diameter", &mut p.nozzle, 0.1..=1.2, 0.01),
                ("Layer height", &mut p.layer, 0.04..=0.8, 0.01),
            ] {
                let id = ui.label(label).id;
                ui.add_sized(
                    [control, 30.],
                    DragValue::new(value).range(range).speed(step).suffix(" mm"),
                )
                .labelled_by(id);
                ui.end_row();
            }
            let slicer_label = ui.label("Preferred slicer").id;
            ComboBox::from_id_salt("slicer")
                .width(control)
                .selected_text(p.slicer.label())
                .show_ui(ui, |ui| {
                    for s in [
                        Slicer::Ask,
                        Slicer::Orca,
                        Slicer::Bambu,
                        Slicer::Creality,
                        Slicer::Prusa,
                        Slicer::Cura,
                    ] {
                        ui.selectable_value(&mut p.slicer, s, s.label());
                    }
                })
                .response
                .labelled_by(slicer_label);
            ui.end_row();
        });
    toggle(ui, "Multicolor unit", &mut p.ams);
    if p.layer > 0.8 * p.nozzle {
        ui.colored_label(
            ui.visuals().warn_fg_color,
            "Layer height exceeds 80% of nozzle diameter.",
        );
    }
}

impl Desktop {
    pub fn printer_label(&self) -> &str {
        self.history
            .project()
            .printer
            .as_ref()
            .map_or("H3C · Default", |p| &p.name)
    }
    pub fn edit_printer(&mut self) {
        self.printer_draft = Some(
            self.history
                .project()
                .printer
                .clone()
                .unwrap_or_else(crate::baseplate::default_printer),
        );
    }
    pub fn printer_button(&mut self, ui: &mut Ui) {
        let current = self.history.project().printer.as_ref();
        let label = self.printer_label();

        if ui
            .add_sized(
                [ui.available_width().min(150.), 30.],
                egui::Button::new((workbox_scad_ui::Icon::PrinterCheck.image(ui), label))
                    .truncate(),
            )
            .on_hover_text(if self.session.is_some() {
                "Applying printer settings disconnects MCP."
            } else {
                current.map_or(
                    "Bambu Lab H3C · Select the printer for this project",
                    |p| &p.name,
                )
            })
            .clicked()
        {
            self.edit_printer();
        }
    }
    pub fn printer_fit(&self, ui: &mut Ui, size: [f64; 3]) {
        let p = self
            .history
            .project()
            .printer
            .as_ref()
            .unwrap_or(crate::baseplate::default_profile());
        match p.fit(size) {
            Fit::Fits => {
                ui.small("Fits build volume");
            }
            Fit::Rotate => {
                ui.colored_label(ui.visuals().warn_fg_color, "Rotate 90° in the slicer");
            }
            Fit::TooLarge => {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    format!(
                        "No fit at 0° or 90° on {} × {} × {} mm",
                        p.width, p.depth, p.height
                    ),
                );
            }
        }
    }

    pub fn printer_dialog(&mut self, ctx: &egui::Context) {
        let Some(p) = &mut self.printer_draft else {
            return;
        };
        let mut change = None;
        let active = self.history.project().printer.as_ref();
        let modal = egui::Modal::new(egui::Id::unique("project-printer"))
            .frame(egui::Frame::popup(&ctx.global_style()).inner_margin(16))
            .backdrop_color(egui::Color32::from_black_alpha(128))
            .show(ctx, |ui| {
                let size = ctx.content_rect().size();
                ui.set_width((size.x - 56.).clamp(1., 380.));
                ui.heading("Project printer");
                let current = active.map_or("Bambu Lab H3C (default)", |p| p.name.as_str());
                ui.add(egui::Label::new(format!("In use · {current}")).truncate())
                    .on_hover_text(current);
                ui.separator();
                let valid = egui::ScrollArea::vertical()
                    .max_height((size.y - 190.).max(80.))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        fields(ui, p);
                        let valid = p.validate();
                        if let Err(e) = &valid {
                            ui.colored_label(ui.visuals().error_fg_color, e);
                        }
                        valid.is_ok()
                    })
                    .inner;
                ui.separator();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add_enabled(valid, primary("Apply")).clicked() {
                        p.name = p.name.trim().into();
                        if matching_model(p).is_none() {
                            p.preset.clear();
                        }
                        change = Some(Some(p.clone()));
                    }
                    if ui.button("Cancel").clicked() {
                        ui.close();
                    }
                    if active.is_some() && ui.button("Remove printer").clicked() {
                        change = Some(None);
                    }
                });
            });
        if let Some(printer) = change {
            if let Some(session) = &self.session {
                session.disconnect();
            }
            self.error = self.history.set_printer(printer).err();
            self.printer_draft = None;
        } else if modal.should_close() {
            self.printer_draft = None;
        }
    }
}

#[test]
fn selecting_a_model_updates_the_draft() {
    use egui_kittest::{Harness, kittest::Queryable};
    let mut h = Harness::new_ui_state(fields, MODELS[0].clone());
    h.get_by_label("Printer model").click();
    h.run();
    h.get_by_label("Bambu Lab H3C  ·  330 × 320").click();
    h.run();
    assert_eq!(h.state().preset, "h3c");
    assert_eq!(h.state().height, 325.);
}

#[test]
fn printer_model_tracks_identity_independently_of_print_settings() {
    let mut draft = crate::baseplate::default_printer();
    draft.layer = 0.16;
    draft.slicer = Slicer::Orca;
    assert_eq!(
        matching_model(&draft),
        Some(crate::baseplate::default_profile())
    );
    draft.width += 1.;
    assert!(matching_model(&draft).is_none());
}
