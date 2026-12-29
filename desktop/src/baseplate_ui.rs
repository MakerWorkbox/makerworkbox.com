use crate::{
    Desktop,
    baseplate::{self, Baseplate},
    preview::{Preview, Request},
    shell,
};
use eframe::egui::{self, Button, Ui};
use scad_engine::Geometry;
use std::sync::Arc;
use workbox_cad_ui::{
    SolidView,
    theme::{primary, toggle},
};

#[derive(Default)]
pub struct Plates {
    pub selected: Option<usize>,
    peel: bool,
    worker: Option<Preview>,
    requested: Option<(u64, Option<usize>, bool)>,
    generation: u64,
    pub mesh: Option<Arc<Geometry>>,
    view: SolidView,
    failure: Option<String>,
}
impl Plates {
    fn fits(&self, bed: [f64; 2], height: f64) -> bool {
        self.mesh.as_deref().is_some_and(|g| {
            let Geometry::Solid(m) = g else { return false };
            m.bounds().is_some_and(|b| {
                [bed[0], bed[1], height]
                    .into_iter()
                    .enumerate()
                    .all(|(i, limit)| b.max[i] - b.min[i] <= limit + 0.001)
            })
        })
    }
    pub fn new(single: bool) -> Self {
        Self {
            selected: single.then_some(1),
            ..Default::default()
        }
    }
}
use crate::shell::dimension;
impl Desktop {
    pub fn baseplate_ui(&mut self, ui: &mut Ui, frame: &eframe::Frame) {
        let project = self.history.project();
        let mut plate = project.baseplate;
        let printer = project.printer.as_ref();
        let bed = baseplate::bed(printer);
        let layer = printer.map_or(0.2, |p| p.layer);
        let height = printer.map_or(325., |p| p.height);
        let mut plan = plate.plan(bed);
        let current = (
            self.history.revision(),
            self.plates.selected,
            self.plates.peel,
        );
        let mut use_layout = false;
        let mut queue = false;
        let mut export = None;
        crate::shell::tools(ui, self.mark.id(), crate::Tab::Baseplates, |ui| {
            ui.strong("GridClick");
            ui.weak(format!("{} × {} mm", bed[0], bed[1]));
            let drawer = &self.history.project().layout;
            use_layout = ui
                .add_enabled(
                    drawer.case.is_none() && !self.planner.pending_size(drawer),
                    Button::new("Use layout"),
                )
                .on_hover_text(
                    "Copy the drawer size, grid alignment, and half cells as solid borders.",
                )
                .on_disabled_hover_text(
                    "Select a Gridfinity drawer and apply its dimensions first.",
                )
                .clicked();
            let count = plan.as_ref().map_or(0, Vec::len);
            let single = current.1.is_some() || count == 1;
            let ready = self.plates.requested == Some(current);
            let printable = ready && single && self.plates.fits(bed, height);
            let can_queue = if single {
                printable
            } else {
                ready && (1..=576).contains(&count)
            };
            crate::shell::output_tools(ui, |ui| {
                queue = ui
                    .add_enabled(can_queue, primary("Add to queue"))
                    .on_hover_text(if single {
                        "Add the selected segment"
                    } else {
                        "Add all segments"
                    })
                    .clicked();
                export = crate::shell::export_menu(ui, printable);
                self.printer_button(ui);
            });
        });
        if use_layout {
            self.error = self.history.baseplate_from_layout().err();
            if self.error.is_none() {
                self.plates.selected = None;
                plate = self.history.project().baseplate;
                plan = plate.plan(bed);
            }
        }
        let canvas = self.model_panel(ui, "baseplate-settings", |app, ui| {
            let project = app.history.project();
            let state = &mut app.plates;
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.;

                    if project.printer.is_none() && !project.jobs.is_empty() {
                        ui.small(
                            "Adding a baseplate sets the whole queue to the H3C \
                             unless you select another printer.",
                        );
                    }

                    ui.horizontal(|ui| {
                        shell::section(ui, "Drawer dimensions");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .button("Reset")
                                .on_hover_text("Reset all baseplate settings")
                                .clicked()
                            {
                                plate = Baseplate::default();
                            }
                        });
                    });
                    dimension(ui, "Width", &mut plate.size[0], 42., 2000.);
                    dimension(ui, "Depth", &mut plate.size[1], 42., 2000.);
                    if shell::group(
                        ui,
                        "Solid borders (21 mm)",
                        format!("{} edges", plate.half_edges.iter().filter(|&&v| v).count()),
                        false,
                    ) {
                        ui.columns(4, |cols| {
                            for ((col, on), label) in cols
                                .iter_mut()
                                .zip(&mut plate.half_edges)
                                .zip(["Back", "Right", "Front", "Left"])
                            {
                                col.checkbox(on, label);
                            }
                        });
                    }
                    if shell::group(
                        ui,
                        "Grid alignment",
                        format!(
                            "{}% / {}%",
                            100. * plate.alignment[0],
                            100. * plate.alignment[1]
                        ),
                        false,
                    ) {
                        for (alignment, labels) in plate
                            .alignment
                            .iter_mut()
                            .zip([["Left", "Center", "Right"], ["Front", "Center", "Back"]])
                        {
                            ui.columns(3, |cols| {
                                for (i, (col, label)) in cols.iter_mut().zip(labels).enumerate() {
                                    let value = 0.5 * i as f64;
                                    if col
                                        .add_sized(
                                            [col.available_width(), 29.],
                                            shell::option_button(col, *alignment == value, label),
                                        )
                                        .clicked()
                                    {
                                        *alignment = value;
                                    }
                                }
                            });
                        }
                    }
                    if shell::group(
                        ui,
                        "Joints and edges",
                        if plate.joints {
                            "Puzzle joints"
                        } else {
                            "No joints"
                        },
                        false,
                    ) {
                        toggle(ui, "Puzzle joints", &mut plate.joints);
                        toggle(ui, "Separate borders", &mut plate.separate);
                        dimension(ui, "Corner radius", &mut plate.radius, 0., 20.);
                        dimension(ui, "Chamfer", &mut plate.chamfer, 0., 1.);
                    }
                    shell::section(ui, "Preview and export");
                    state.peel = shell::tab_strip(
                        ui,
                        ui.available_width(),
                        &["Body · 4 mm", &format!("Peel · {layer} mm")],
                        usize::from(state.peel),
                    ) == 1;
                    plan = plate.plan(bed);
                    if let Ok(parts) = &plan {
                        if state
                            .selected
                            .is_some_and(|id| !parts.iter().any(|p| p.id == id))
                        {
                            state.selected = None;
                        }
                        ui.horizontal_wrapped(|ui| {
                            ui.selectable_value(&mut state.selected, None, "All");
                            for p in parts {
                                ui.selectable_value(
                                    &mut state.selected,
                                    Some(p.id),
                                    p.id.to_string(),
                                )
                                .on_hover_text(format!("{} × {} cells", p.cells[0], p.cells[1]));
                            }
                        });
                        if parts.len() > 1 && state.selected.is_none() {
                            ui.small("Queue all segments together or select one to export.");
                        }
                    }
                });
        });
        let project = self.history.project();
        let state = &mut self.plates;
        if plate != project.baseplate {
            self.error = self.history.set_baseplate(plate).err();
        }
        let key = (self.history.revision(), state.selected, state.peel);
        let count = plan.as_ref().map_or(0, Vec::len);
        if state.requested != Some(key) {
            let worker = state
                .worker
                .get_or_insert_with(|| Preview::new(ui.ctx().clone()));
            state.generation += 1;
            worker.cancel(state.generation);
            state.mesh = None;
            if state
                .requested
                .is_some_and(|(_, segment, _)| segment != state.selected)
            {
                state.view.fit();
            }
            state.requested = Some(key);
            state.failure = plan
                .and_then(|mut parts| {
                    if let Some(id) = state.selected {
                        parts.retain(|p| p.id == id);
                    }
                    if parts.len() > 128 {
                        return Err("Select one segment to preview this large drawer.".into());
                    }
                    worker.start(
                        state.generation,
                        Request::Baseplate(plate, parts, state.peel.then_some(layer)),
                    )
                })
                .err();
        }
        if let Some((result, _)) = state.worker.as_ref().and_then(|w| w.poll(state.generation)) {
            state.failure = result
                .and_then(|g| {
                    state.view.replace(
                        frame.wgpu_render_state().ok_or("GPU unavailable.")?,
                        g.clone(),
                    )?;
                    state.mesh = Some(g);
                    Ok(())
                })
                .err();
        }
        let single = state.selected.is_some() || count == 1;
        let id = state.selected.unwrap_or(1);
        let part = if state.peel { "peel" } else { "body" };
        let fits = state.fits(bed, height);
        if current == key && queue {
            self.error = self
                .history
                .queue_baseplate(state.selected, state.peel)
                .err();
            if self.error.is_none() {
                self.tab = crate::Tab::Queue;
            }
        }
        if current == key
            && single
            && fits
            && let Some((ext, format)) = export
            && let Some(path) = rfd::FileDialog::new()
                .add_filter(ext, &[ext])
                .set_file_name(format!("GridClick-{id}-{part}.{ext}"))
                .save_file()
        {
            self.error = self.export(&path, format).err();
        }
        canvas.show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!(
                    "{} × {} cells  ·  {count} segments",
                    plate.grid()[0],
                    plate.grid()[1]
                ));
            });
            if single && self.plates.mesh.is_some() && !fits {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "Segment exceeds the usable build volume.",
                );
            }
            if let Some(e) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            if let Some(e) = &self.plates.failure {
                ui.colored_label(ui.visuals().error_fg_color, e);
            } else {
                crate::shell::model_preview(
                    ui,
                    &mut self.editor,
                    &mut self.plates.view,
                    self.plates.mesh.is_some(),
                );
            }
        });
    }
}
