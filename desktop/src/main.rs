#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod agent;
mod baseplate;
mod baseplate_ui;
mod bin;
mod cases;
mod customizer;
mod cuts;
mod hf;
mod home;
mod labels;
mod layout;
mod layout_ui;
mod preview;
mod printer;
mod printer_ui;
mod project;
mod queue;
mod queue_ui;
mod scad_agent;
mod tools;
use shell::Tab;
mod sbc;
mod shell;
mod sidebar;
mod slicer;

use eframe::egui::{self, RichText};
use preview::Preview;
use project::History;
use scad_engine::{Format, Geometry};
use std::{path::PathBuf, sync::Arc};
use workbox_cad_ui::SolidView;

#[derive(Default)]
struct SurfaceSmoke {
    fillet: bool,
    sketch: bool,
    parts: bool,
    part_drag: bool,
    grip: Option<egui::Pos2>,
    step: u8,
    selected: Option<f64>,
}

struct Desktop {
    mark: egui::TextureHandle,
    tab: Tab,
    custom: Option<customizer::Design>,
    source: customizer::Source,
    sbc: sbc::Workbench,
    sbc_connect_smoke: bool,
    batch: queue_ui::QueueView,
    plates: baseplate_ui::Plates,
    planner: layout_ui::Planner,
    cutter: cuts::Workbench,
    case: cases::ui::Workbench,
    labels: labels::Workbench,
    blades: Option<cuts::Blades>,
    editor: workbox_scad_ui::Workbench,
    session: Option<agent::Session>,
    history: History,
    printer_draft: Option<printer::Printer>,
    view: SolidView,
    preview: Preview,
    requested: Option<u64>,
    solid: Option<Arc<Geometry>>,
    bin_display: Option<labels::installed::Pending>,
    labels_ready: bool,
    error: Option<String>,
    status: String,
    title: String,
    capture: Option<PathBuf>,
    compare_frame: bool,
    next_frame: Option<PathBuf>,
    surface_smoke: Option<SurfaceSmoke>,
    focus_finding: bool,
    open_modeling: bool,
    scad_queue_smoke: bool,
    split_scad_smoke: bool,
    share_smoke: bool,
    picture_smoke: bool,
    hover_smoke: bool,
    resize_smoke: Option<u8>,
    camera_smoke: Option<Vec<egui::Pos2>>,
    pocket_smoke: Option<u8>,
    cell_smoke: Option<u8>,
    grip_smoke: Option<u8>,
    picker_smoke: Option<u8>,
    settings_smoke: bool,
    hover_since: Option<f64>,
    deadline: Option<std::time::Instant>,
}

fn confirm_discard() -> bool {
    rfd::MessageDialog::new()
        .set_title("Unsaved changes")
        .set_description("Discard the changes to this project?")
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        == rfd::MessageDialogResult::Yes
}

impl Desktop {
    fn open(&mut self) -> Result<(), String> {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Maker Workbox project", &["mwb"])
            .pick_file()
        else {
            return Ok(());
        };
        let bin = project::open(&path)?;
        if self.history.dirty() && !confirm_discard() {
            return Ok(());
        }
        self.title = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if let Some(session) = &self.session {
            session.disconnect();
        }
        self.history.load(bin);
        self.planner = Default::default();
        self.cutter = Default::default();
        self.case.reset();
        self.labels.reset_project(self.history.project());
        self.plates = Default::default();
        self.view = SolidView::default();
        Ok(())
    }

    fn save(&mut self) -> Result<(), String> {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Maker Workbox project", &["mwb"])
            .set_file_name(format!("{}.mwb", self.title))
            .save_file()
        else {
            return Ok(());
        };
        if self.tab == Tab::Cuts && self.history.project().cuts.is_none() {
            let cuts = self.cutter.design(self.history.project()).clone();
            project::save(
                &path,
                &project::Project {
                    cuts: Some(cuts.clone()),
                    ..self.history.project().clone()
                },
            )?;
            self.history.set_cuts(cuts)?;
        } else if self.tab == Tab::Sbc && self.history.project().sbc.is_none() {
            project::save(
                &path,
                &project::Project {
                    sbc: Some(Default::default()),
                    ..self.history.project().clone()
                },
            )?;
            self.history.set_sbc(Default::default())?;
        } else if self.tab == Tab::Cases && self.history.project().rugged.is_none() {
            let d = cases::Design::default();
            project::save(
                &path,
                &project::Project {
                    rugged: Some(d.clone()),
                    ..self.history.project().clone()
                },
            )?;
            self.history.set_rugged(d, None)?;
        } else {
            project::save(&path, self.history.project())?;
        }
        if let Some(session) = &self.session {
            session.disconnect();
        }
        self.title = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        self.history.mark_saved();
        self.error = None;
        self.status = format!("Saved {}", path.display());
        Ok(())
    }

    fn export(&self, path: &std::path::Path, format: Format) -> Result<(), String> {
        if self.tab == Tab::Queue && matches!(format, Format::ThreeMf) {
            return self
                .batch
                .packed
                .as_ref()
                .ok_or("Wait for the updated queue.")?
                .export_page(self.history.project(), self.batch.page, path);
        }
        let solid = if self.tab == Tab::Queue {
            &self.batch.mesh
        } else if self.tab == Tab::Baseplates {
            &self.plates.mesh
        } else {
            &self.solid
        };
        let Some(Geometry::Solid(mesh)) = solid.as_deref() else {
            return Err("Wait for the current preview.".into());
        };
        // Gridfinity's preview colors don't identify different filaments.
        let mut printable = mesh.clone();
        printable.colors.fill(scad_engine::Color::NONE);
        let bytes = queue::export::encode_mesh(
            &printable,
            format,
            self.history.project().printer.as_ref(),
        )?;
        project::write(path, &bytes)
    }

    fn tools(&mut self, ui: &mut egui::Ui) -> Result<(), String> {
        let ready = self.solid.is_some() && self.requested == Some(self.history.revision());
        let mut export = None;
        let mut add = false;
        shell::output_tools(ui, |ui| {
            let copies = self
                .history
                .project()
                .jobs
                .iter()
                .map(queue::Job::copies)
                .sum::<u16>();
            let label = if copies == 0 {
                "Add to queue".to_owned()
            } else {
                format!("Add to queue ({copies})")
            };
            add = ui
                .add_enabled(
                    ready && self.labels_ready,
                    workbox_cad_ui::theme::primary(&label),
                )
                .on_hover_text(format!(
                    "Add this bin to the print queue · {copies} copies queued"
                ))
                .clicked();
            export = shell::export_menu(ui, ready);
            self.printer_button(ui);
        });
        if add {
            self.enqueue();
            // Adding a job changes the project revision without changing the displayed bin.
            self.requested = Some(self.history.revision());
        }
        if let Some((ext, format)) = export
            && let Some(path) = rfd::FileDialog::new()
                .add_filter(ext, &[ext])
                .set_file_name(format!("{}.{ext}", self.title))
                .save_file()
        {
            self.export(&path, format)?;
            self.error = None;
            self.status = format!("Exported {}", path.display());
        }
        Ok(())
    }
    fn update_mesh(&mut self, frame: &eframe::Frame) {
        let id = self.history.revision();
        if self.requested != Some(id) {
            self.requested = Some(id);
            self.solid = None;
            self.status = "Building bin…".into();
            let (tx, rx) = std::sync::mpsc::channel();
            self.bin_display = Some(rx);
            let p = self.history.project();
            let labels = if p.bin_label.is_some() && p.bin.finish.label == bin::Label::Snap {
                labels::Label::bin_designs(p)
            } else {
                Ok(Vec::new())
            };
            self.error = self
                .preview
                .start(id, preview::Request::Bin(self.history.bin(), labels, tx))
                .err();
        }
        if let Some((outcome, _)) = self.preview.poll(id) {
            match outcome.and_then(|geometry| {
                let gpu = frame.wgpu_render_state().ok_or("GPU unavailable.")?;
                self.labels_ready = true;
                match self.bin_display.take().and_then(|rx| rx.try_recv().ok()) {
                    Some(scene) => {
                        self.labels_ready = scene.is_ok();
                        if let Err(e) = scene
                            .and_then(|model| self.view.replace(gpu, model).map_err(String::from))
                        {
                            self.error = Some(format!("Label preview unavailable. {e}"));
                            self.view.replace(gpu, geometry.clone())?;
                        }
                    }
                    None => self.view.replace(gpu, geometry.clone())?,
                }
                Ok(geometry)
            }) {
                Ok(solid) => {
                    self.status = if self.history.bin().tools.is_some(){
                        "Drag a pocket to move   ·   X / Y position   ·   Z depth   ·   Alt-drag to orbit"
                    } else {"Drag to orbit   ·   Right-drag to pan   ·   Scroll to zoom"}.into();
                    self.solid = Some(solid);
                }
                Err(e) => {
                    self.error = Some(e);
                    self.status = "Preview out of date".into();
                }
            }
        }
    }
}

impl eframe::App for Desktop {
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        if let Some(step) = &mut self.pocket_smoke
            && self.solid.is_some()
            && self.requested == Some(self.history.revision())
            && *step < 12
        {
            input.focused = true;
            tools::gizmo::smoke(&self.view, &self.history.bin(), step, input);
            ctx.request_repaint();
        }
        if let Some(step) = &mut self.cell_smoke
            && *step < 6
            && let Some(pos) = self.planner.test_position(self.history.project())
        {
            input.events.push(egui::Event::PointerMoved(pos));
            if matches!(*step, 2 | 3) {
                input.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: *step == 2,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            *step += 1;
            ctx.request_repaint();
        }
        if let Some(step) = &mut self.grip_smoke
            && *step < 8
            && self.cell_smoke == Some(6)
            && let Some(pos) = self.planner.grip_smoke(self.history.project(), *step)
        {
            // The hidden smoke window must supply focus along with the synthetic drag.
            input.focused = true;
            input.events.push(egui::Event::PointerMoved(pos));
            if matches!(*step, 2 | 6) {
                input.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: *step == 2,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            *step += 1;
            ctx.request_repaint();
        }
        if let Some(step) = &mut self.picker_smoke
            && *step < 6
        {
            let pos = egui::pos2(79., 63.);
            input.events.push(egui::Event::PointerMoved(pos));
            if matches!(*step, 2 | 3) {
                input.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: *step == 2,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            *step += 1;
            ctx.request_repaint();
        }
        if let Some(step) = &mut self.resize_smoke
            && *step < 4
            && (*step > 0 || self.editor.ready())
        {
            // Width slider on the 1280 × 900 starter project.
            let pos = egui::pos2(1102., 192.);

            if *step == 3 {
                input.events.push(egui::Event::PointerGone);
            } else {
                input.events.push(egui::Event::PointerMoved(pos));
                if *step > 0 {
                    input.events.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: *step == 1,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
            }
            *step += 1;
            ctx.request_repaint();
        }
        if self.hover_smoke && self.editor.ready() {
            // First identifier of the sample, accounting for the compact file pane.
            let x = if ctx.content_rect().width() < 1030. {
                50.
            } else {
                234.
            };
            input
                .events
                .push(egui::Event::PointerMoved(egui::pos2(x, 190.)));
        }
        let Some(smoke) = &mut self.surface_smoke else {
            return;
        };
        if self.open_modeling
            || !self.editor.ready()
            || self.tab != Tab::Scad
            || smoke.step
                >= if smoke.part_drag {
                    7
                } else if smoke.sketch {
                    if ctx.content_rect().width() < 1030. {
                        8
                    } else {
                        13
                    }
                } else {
                    3
                }
            || (smoke.part_drag && smoke.step >= 3 && self.editor.selected_part().is_none())
            || (smoke.sketch && smoke.step >= 8 && self.editor.modeling_calls().is_none())
        {
            return;
        }
        // The default parts-box lid is near the center of the model pane.
        let rect = ctx.content_rect();
        let x = if rect.width() < 1030. { 0.70 } else { 0.64 };
        let pos = if smoke.part_drag && smoke.step >= 3 {
            // Hold the top face grip at the preview height without editing the fixture.
            let Some(grip) = smoke
                .grip
                .or_else(|| self.editor.part_target(Some("Height")))
            else {
                ctx.request_repaint();
                return;
            };
            smoke.grip = Some(grip);
            grip - egui::vec2(0., 18. * smoke.step.saturating_sub(4) as f32)
        } else if smoke.parts {
            let Some(center) = self.editor.part_target(None) else {
                ctx.request_repaint();
                return;
            };
            center
        } else if smoke.sketch {
            // Select the upper face, then drag a rectangle in its local plane.
            let compact = rect.width() < 1030.;
            let (center, extent) = if compact {
                (egui::vec2(553., 366.), egui::vec2(54., 30.))
            } else {
                (egui::vec2(820., 540.), egui::vec2(90., 55.))
            };
            rect.min
                + match smoke.step {
                    0..=2 => {
                        if compact {
                            egui::vec2(540., 320.)
                        } else {
                            egui::vec2(810., 460.)
                        }
                    }
                    3 | 4 => center - extent,
                    5 => center,
                    6 | 7 => center + extent,
                    // Orbit the completed preview in the wide layout.
                    8 | 9 => center,
                    10 => center - egui::vec2(23., 42.),
                    _ => center - egui::vec2(46., 84.),
                }
        } else if smoke.fillet {
            // Midpoint of the top front edge in the two fixed smoke layouts.
            rect.min
                + if rect.width() < 1030. {
                    egui::vec2(514., 369.)
                } else {
                    egui::vec2(768., 537.)
                }
        } else {
            rect.min + rect.size() * egui::vec2(x, 0.52)
        };
        let modifiers = if smoke.parts || smoke.fillet || smoke.sketch {
            egui::Modifiers::NONE
        } else {
            egui::Modifiers::CTRL
        };
        input.events.push(egui::Event::ModifiersChanged(modifiers));
        input.events.push(egui::Event::PointerMoved(pos));
        if matches!(smoke.step, 1 | 2 | 4 | 7 | 9 | 12) {
            input.events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: matches!(smoke.step, 1 | 4 | 9),
                modifiers,
            });
        }
        smoke.step += 1;
        ctx.request_repaint();
    }

    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if workbox_scad_ui::shell::close_request(ctx, || {
            self.batch.saving.is_none()
                && self.editor.can_close()
                && self
                    .custom
                    .as_ref()
                    .is_none_or(customizer::Design::can_close)
                && (!self.history.dirty() || confirm_discard())
        }) && let Some(session) = &self.session
        {
            session.disconnect();
        }
    }
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let old_tab = self.tab;
        if std::mem::take(&mut self.source.open_project) {
            let before = self.history.revision();
            self.error = self.open().err();
            if before != self.history.revision() {
                self.source.cancel();
                self.tab = Tab::Bins;
            }
        }
        tools::set_revision(ui, self.history.revision());
        slicer::notice(ui.ctx());
        self.download_progress(ui.ctx());
        if let Some(next) = shell::switch(ui.ctx()) {
            self.tab = next;
        }
        if self.batch.saving.is_some() {
            self.tab = Tab::Queue;
        } else if self.editor.project_busy() {
            self.tab = Tab::Scad;
        }
        if old_tab != self.tab {
            self.source.cancel();
            if self.tab == Tab::Queue {
                self.batch.scad_version = Some(self.editor.print_version());
            }
            if self.tab == Tab::Layout {
                self.planner.clear_selection();
            }
            self.error = None;
        }
        if let Some(session) = &self.session
            && !session.permits(self.tab)
        {
            session.disconnect();
        }
        if self.tab == Tab::Home {
            self.home_ui(ui);
            self.capture_frame(ui);
            return;
        }
        if matches!(self.tab, Tab::Gallery | Tab::Document) {
            self.customizer_ui(ui, frame);
            self.capture_frame(ui);
            return;
        }
        if self.tab != Tab::Scad {
            self.project_bar(ui);
        }
        if self.tab == Tab::Sbc {
            self.sbc_ui(ui, frame);
            self.printer_dialog(ui.ctx());
            self.capture_frame(ui);
            return;
        }
        if self.tab == Tab::Cases {
            self.case_ui(ui, frame);
            self.printer_dialog(ui.ctx());
            self.capture_frame(ui);
            return;
        }
        if self.tab != Tab::Bins {
            if self.tab == Tab::Labels {
                self.label_ui(ui, frame);
                self.printer_dialog(ui.ctx());
                self.capture_frame(ui);
                return;
            }
            if self.tab == Tab::Cuts {
                self.cut_ui(ui);
                self.capture_frame(ui);
                return;
            }
            if self.tab == Tab::Baseplates {
                self.baseplate_ui(ui, frame);
                self.printer_dialog(ui.ctx());
                self.capture_frame(ui);
                return;
            }
            if self.tab == Tab::Layout {
                self.layout_ui(ui, frame);
                self.printer_dialog(ui.ctx());
                self.capture_frame(ui);
                return;
            }
            if self.tab == Tab::Queue {
                self.queue_ui(ui, frame);
                self.printer_dialog(ui.ctx());
                self.capture_frame(ui);
                return;
            }
            let gpu = frame.wgpu_render_state().expect("wgpu renderer");
            let printer = self
                .history
                .project()
                .printer
                .as_ref()
                .unwrap_or(baseplate::default_profile());
            let active = printer.clone();
            let name = self.printer_label().to_owned();
            self.editor.set_project_printer(
                &name,
                [printer.width, printer.depth, printer.height],
                printer.nozzle,
                move |bytes| queue::export::with_profile(bytes, Some(&active)),
            );
            self.editor
                .show_hosted(ui, gpu, &shell::host(self.mark.id()));
            if self.editor.take_printer_request() {
                self.edit_printer();
            }
            self.printer_dialog(ui.ctx());
            if self.scad_queue_smoke && self.editor.ready() {
                self.editor.request_print_part().expect("queue SCAD solid");
                self.scad_queue_smoke = false;
                ui.ctx().request_repaint();
            }
            if let Some(part) = self.editor.take_print_part() {
                self.error = self.enqueue_scad(part).err();
                if self.split_scad_smoke {
                    self.separate_solids(1)
                        .expect("Separate the sample lid and base");
                    assert_eq!(self.history.project().jobs.len(), 3);
                    self.split_scad_smoke = false;
                }
                self.tab = Tab::Queue;
                ui.ctx().request_repaint();
                return;
            }
            if self.picture_smoke
                && self.editor.ready()
                && self
                    .surface_smoke
                    .as_ref()
                    .is_none_or(|s| s.selected.is_some())
                && !self.focus_finding
            {
                let path = self.capture.as_ref().unwrap().join("view.png");
                self.editor
                    .export_picture(ui.ctx(), gpu, path)
                    .expect("PNG export");
                self.picture_smoke = false;
                ui.ctx().request_repaint();
            }
            self.capture_frame(ui);
            return;
        }
        shell::tools(ui, self.mark.id(), Tab::Bins, |ui| {
            if ui.available_width() > 750. {
                ui.strong(
                    self.history
                        .bin()
                        .hf
                        .map_or("Gridfinity Extended", |h| h.case.name()),
                );
                ui.separator();
            }
            self.bin_commands(ui);
            ui.separator();
            if let Err(e) = self.tools(ui) {
                self.error = Some(e);
            }
        });

        egui::Panel::bottom("status")
            .frame(
                egui::Frame::new()
                    .fill(ui.visuals().panel_fill)
                    .inner_margin(egui::Margin::symmetric(14, 8)),
            )
            .show(ui, |ui| {
                // Keep the viewport height stable as status and mesh details change.
                ui.horizontal(|ui| {
                    if let Some(e) = &self.error {
                        ui.add(
                            egui::Label::new(RichText::new(e).color(ui.visuals().error_fg_color))
                                .truncate(),
                        )
                        .on_hover_text(e);
                    } else {
                        if let Some(Geometry::Solid(mesh)) = self.solid.as_deref() {
                            ui.label(
                                RichText::new(format!(
                                    "Ready  ·  {} triangles",
                                    mesh.triangles.len()
                                ))
                                .size(12.)
                                .color(workbox_cad_ui::theme::accent(ui)),
                            );
                        }
                        ui.add(egui::Label::new(RichText::new(&self.status).small()).truncate())
                            .on_hover_text(&self.status);
                    }
                });
            });
        let canvas = self.model_panel(ui, "settings", |app, ui| app.properties(ui));
        self.update_mesh(frame);
        let panel = canvas.show(ui, |ui| {
            let area = ui.max_rect();
            let mut bin = self.history.bin();
            // A bare label occupies less height than a horizontal row. Keep the
            // same row even when the mesh is temporarily unavailable.
            ui.horizontal(|ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                ui.label(RichText::new(bin.size_label()).size(16.).strong());
                if let Some(Geometry::Solid(mesh)) = self.solid.as_deref()
                    && let Some(bounds) = mesh.bounds()
                {
                    let [w, d, h] = bounds.size();
                    ui.small(format!("{w:.2} × {d:.2} × {h:.2} mm"));
                    self.printer_fit(ui, [w, d, h]);
                }
            });
            let revision = self.history.revision();
            if self.solid.is_some() && bin.tools.is_some() {
                let (_, changed) = tools::gizmo::show(
                    ui,
                    &mut self.view,
                    &mut bin,
                    Default::default(),
                    revision,
                    |ui, v| {
                        self.editor.show_model_view(ui, v);
                        None
                    },
                );
                if changed {
                    self.error = self.history.edit(revision, bin).err();
                }
            } else {
                shell::model_preview(
                    ui,
                    &mut self.editor,
                    &mut self.view,
                    self.solid.is_some() || self.error.is_some(),
                );
            }
            area
        });
        if let Some(session) = &mut self.session {
            if self.printer_draft.is_some() || panel.is_none() {
                session.pause_for_dialog(ui.ctx());
            } else {
                let ready = self.solid.is_some() && self.requested == Some(self.history.revision());
                session.dispatch(
                    ui.ctx(),
                    &mut self.history,
                    ready,
                    panel.map_or(egui::Rect::NOTHING, |p| p.inner),
                    None,
                );
            }
        }
        self.printer_dialog(ui.ctx());
        self.capture_frame(ui);
    }
}

impl Desktop {
    fn capture_frame(&mut self, ui: &egui::Ui) {
        if let Some(deadline) = self.deadline {
            if let Some(error) = self.error.as_ref().or_else(|| {
                if self.tab == Tab::Queue {
                    self.batch.failure.as_ref()
                } else {
                    None
                }
            }) {
                eprintln!("Smoke preview failed. {error}");
                std::process::exit(1);
            }
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                eprintln!("Smoke preview timed out.");
                std::process::exit(1);
            }
            ui.ctx().request_repaint_after(remaining);
        }
        if let Some(path) = self.next_frame.take() {
            Self::screenshot(ui, path.join("next.png"), true);
            return;
        }
        if self.settings_smoke {
            let now = ui.input(|i| i.time);
            if now - *self.hover_since.get_or_insert(now) < 0.4 {
                ui.ctx().request_repaint();
                return;
            }
        }
        if let Some(points) = &mut self.camera_smoke {
            let d = self
                .custom
                .as_mut()
                .expect("Use --document with --check-camera");
            if !d.check_projection(points) {
                ui.ctx().request_repaint();
                return;
            }
            self.camera_smoke = None;
        }
        if let Some(step) = self.pocket_smoke {
            if step >= 2 {
                let points = [[0., 0., 0.], [25., 0., 20.], [0., 30., 20.]].map(|p| {
                    self.view
                        .project_point(p)
                        .filter(|pos| pos.is_finite())
                        .expect("lost pocket projection")
                });
                let key = egui::Id::unique("pocket-camera-check");
                let baseline = ui.data_mut(|d| *d.get_temp_mut_or_insert_with(key, || points));
                let drift = points
                    .into_iter()
                    .zip(baseline)
                    .map(|(a, b)| a.distance(b))
                    .fold(0_f32, f32::max);
                if drift > 0.1 {
                    eprintln!(
                        "Pocket camera moved {drift} px during step {step}, ready {}",
                        self.solid.is_some()
                    );
                    std::process::exit(1);
                }
            }
            if step < 12 || self.requested != Some(self.history.revision()) || self.solid.is_none()
            {
                ui.ctx().request_repaint();
                return;
            }
            if step == 12 {
                // Exercise the same history path as a numeric pocket edit.
                let mut bin = self.history.bin();
                Arc::make_mut(bin.tools.as_mut().unwrap()).pockets[2].width += 1.;
                self.history.edit(self.history.revision(), bin).unwrap();
                self.pocket_smoke = Some(13);
                ui.ctx().request_repaint();
                return;
            }
            let bin = self.history.bin();
            let pocket = &bin.tools.as_ref().unwrap().pockets[2];
            assert_eq!(pocket.width, 20.);
            if (pocket.x, pocket.y, pocket.depth) != (15., -8., 10.) {
                eprintln!("Pocket drag missed: {pocket:?}");
                std::process::exit(1);
            }
        }
        if let Some(step) = self.cell_smoke {
            if step < 6
                || self.grip_smoke.is_some_and(|n| n < 8)
                || ui.input(|i| i.time)
                    - *self.hover_since.get_or_insert_with(|| ui.input(|i| i.time))
                    < 0.65
            {
                ui.ctx().request_repaint();
                return;
            }
            assert!(
                self.planner.test_selected(self.history.project()),
                "Click missed the requested cell"
            );
            if self.grip_smoke.is_some() {
                assert!(
                    self.planner.resized_fixture(self.history.project()),
                    "Expected a 2 × 1 bin after the edge drag"
                );
            }
        }
        if let Some(step) = self.picker_smoke {
            if step < 6 {
                return;
            }
            let now = ui.input(|i| i.time);
            if now - *self.hover_since.get_or_insert(now) < 0.4 {
                ui.ctx().request_repaint();
                return;
            }
            assert!(
                egui::Popup::is_any_open(ui.ctx()),
                "Workspace picker did not open"
            );
        }
        if let Some(step) = self.resize_smoke
            && (step < 4
                || !self
                    .editor
                    .solid_size()
                    .is_some_and(|s| (s[0] - 93.2).abs() < 0.01))
        {
            return;
        }
        if self.share_smoke && self.editor.share_url().is_none() {
            return;
        }
        if self.hover_smoke {
            if !self.editor.editor_help_visible() {
                self.hover_since = None;
                return;
            }
            let now = ui.input(|i| i.time);
            if now - *self.hover_since.get_or_insert(now) < 0.45 {
                ui.ctx().request_repaint();
                return;
            }
        }
        if self.open_modeling {
            if self.editor.ready() {
                if self.surface_smoke.as_ref().is_some_and(|s| s.parts) {
                    self.editor.toggle_parts();
                } else if self.surface_smoke.as_ref().is_some_and(|s| s.sketch) {
                    self.editor.toggle_sketch();
                } else {
                    self.editor.toggle_blend();
                }
                self.open_modeling = false;
                ui.ctx().request_repaint();
            }
            return;
        }
        if self.focus_finding {
            if self.editor.ready() {
                assert!(self.editor.select_finding(0), "Missing print-check finding");
                self.focus_finding = false;
                ui.ctx().request_repaint();
            }
            return;
        }
        if let Some(smoke) = &mut self.surface_smoke {
            let waiting = if smoke.parts && !smoke.part_drag {
                self.editor.selected_part().is_none()
            } else if smoke.fillet || smoke.sketch || smoke.part_drag {
                self.editor.modeling_calls().is_none()
            } else {
                self.editor.surface_calls().next().is_none()
            };
            if waiting {
                return;
            }
            // Allow the source selection and scroll offset to settle.
            let now = ui.input(|i| i.time);
            let selected = smoke.selected.get_or_insert(now);
            if now - *selected < 0.55 {
                ui.ctx().request_repaint();
                return;
            }
        }
        if self.picture_smoke || self.editor.project_busy() {
            return;
        }
        if (if self.tab == Tab::Home {
            true
        } else if self.tab == Tab::Sbc {
            self.sbc.ready() || (self.sbc.awaiting_library() && self.sbc_connect_smoke)
        } else if matches!(self.tab, Tab::Document | Tab::Gallery) {
            self.custom.as_ref().is_some_and(customizer::Design::ready)
        } else if self.tab == Tab::Scad {
            self.editor.ready()
        } else if self.tab == Tab::Baseplates {
            self.plates.mesh.is_some()
        } else if self.tab == Tab::Layout {
            self.planner.ready()
        } else if self.tab == Tab::Cuts {
            self.cutter.ready()
        } else if self.tab == Tab::Labels {
            self.labels.ready()
        } else if self.tab == Tab::Cases {
            self.case.ready()
        } else if self.tab == Tab::Queue {
            self.batch.mesh.is_some()
        } else {
            self.solid.is_some()
        }) && let Some(path) = self.capture.take()
        {
            if self.tab == Tab::Queue {
                self.batch
                    .packed
                    .as_ref()
                    .unwrap()
                    .export(self.history.project(), &path.join("plates.3mf"), None)
                    .unwrap();
                queue::export::parts(self.history.project(), &path.join("parts.zip"), None)
                    .unwrap();
            }
            if self.tab == Tab::Layout
                || self.tab == Tab::Cases
                || self.tab == Tab::Labels
                || self.tab == Tab::Cuts
                || (self.tab == Tab::Baseplates && self.plates.selected.is_none())
            {
                project::save(&path.join("bin.mwb"), self.history.project()).unwrap();
            } else if !matches!(
                self.tab,
                Tab::Scad | Tab::Gallery | Tab::Home | Tab::Document | Tab::Sbc
            ) {
                self.export(&path.join("bin.3mf"), Format::ThreeMf).unwrap();
                project::save(&path.join("bin.mwb"), self.history.project()).unwrap();
            }
            if self.tab == Tab::Labels {
                self.labels.capture(self.history.project(), &path).unwrap();
            }
            if self.tab == Tab::Cases {
                self.case.capture(&path).unwrap();
            }
            if matches!(
                self.tab,
                Tab::Queue | Tab::Labels | Tab::Cases | Tab::Layout
            ) {
                let reopened = project::open(&path.join("bin.mwb")).expect("Reopen project");
                assert_eq!(&reopened, self.history.project());
                self.history.mark_saved();
            }
            if self.pocket_smoke.is_some() {
                assert_eq!(
                    &project::open(&path.join("bin.mwb")).unwrap(),
                    self.history.project()
                );
                self.history.mark_saved();
            }
            if self.tab == Tab::Cuts {
                let reopened = project::open(&path.join("bin.mwb")).unwrap();
                assert_eq!(&reopened, self.history.project());
                self.cutter.plan_file(&path.join("plan.json")).unwrap();
                self.cutter
                    .save_report(&reopened, &path.join("cut-list.html"))
                    .unwrap();
                self.cutter
                    .export(&path.join("cuts.cutcraft.json"))
                    .unwrap();
                self.history.mark_saved();
            }
            if self.compare_frame {
                self.next_frame = Some(path.clone());
                ui.ctx().request_repaint();
            }
            Self::screenshot(ui, path.join("bin.png"), !self.compare_frame);
        }
    }
    fn screenshot(ui: &egui::Ui, path: PathBuf, close: bool) {
        let ctx = ui.ctx().clone();
        ui.ctx().request_screenshot(move |image| {
            let file = std::fs::File::create_new(path).unwrap();
            let mut png = png::Encoder::new(file, image.width() as u32, image.height() as u32);
            png.set_color(png::ColorType::Rgba);
            let pixels: Vec<_> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
            png.write_header()
                .unwrap()
                .write_image_data(&pixels)
                .unwrap();
            if close {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                ctx.request_repaint();
            }
        });
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1).peekable();
    if args.peek().is_some_and(|arg| arg == "mcp") {
        args.next();
        let folder = args.next().ok_or("Provide one SCAD project folder.")?;
        if args.next().is_some() {
            return Err("Provide only one SCAD project folder.".into());
        }
        return scad_agent::run(folder.into());
    }
    let mut flags = Vec::new();
    let mut capture = None;
    while let Some(arg) = args.next() {
        if arg == "--smoke" {
            capture = Some(PathBuf::from(
                args.next().ok_or("Provide a new output folder.")?,
            ));
        } else {
            flags.push(arg);
        }
    }
    let mcp = flags.iter().any(|v| v == "--mcp");
    if mcp && capture.is_some() {
        return Err("Choose either MCP or a smoke run.".into());
    }
    if let Some(dir) = &capture {
        std::fs::create_dir(dir)?;
    }
    let small = flags.iter().any(|v| v == "--compact");
    // Keep the logical layout fixed when checking fractional display scales.
    let scale = if capture.is_some() && flags.iter().any(|v| v == "--scale-125") {
        1.25
    } else if capture.is_some() && flags.iter().any(|v| v == "--scale-150") {
        1.5
    } else {
        1.
    };
    let portrait = capture.is_some() && flags.iter().any(|v| v == "--portrait");
    let size = if portrait {
        egui::vec2(390., 844.)
    } else if capture.is_some() && flags.iter().any(|v| v == "--1080p") {
        egui::vec2(1920., 1080.)
    } else if small {
        egui::vec2(780., 560.)
    } else {
        egui::vec2(1280., 900.)
    };
    let examples = !mcp && flags.iter().any(|v| v == "--examples");
    let fillet = capture.is_some() && flags.iter().any(|v| v == "--fillet");
    let sketch = capture.is_some() && flags.iter().any(|v| v == "--sketch");
    let part_drag = capture.is_some() && flags.iter().any(|v| v == "--part-drag");
    let parts = part_drag || capture.is_some() && flags.iter().any(|v| v == "--parts");
    let open_modeling =
        parts || sketch || fillet || (capture.is_some() && flags.iter().any(|v| v == "--edges"));
    let surface_smoke = (parts
        || sketch
        || fillet
        || (capture.is_some() && !examples && flags.iter().any(|v| v == "--surface-code")))
    .then_some(SurfaceSmoke {
        fillet,
        parts,
        part_drag,
        sketch,
        ..Default::default()
    });
    let section = capture.is_some() && flags.iter().any(|v| v == "--section");
    let libraries = capture.is_some() && !examples && flags.iter().any(|v| v == "--libraries");
    let animation = capture.is_some() && flags.iter().any(|v| v == "--animation");
    let diagnostics = capture.is_some() && flags.iter().any(|v| v == "--diagnostics");
    let print_check = capture.is_some() && flags.iter().any(|v| v == "--print-check");
    let settings = capture.is_some() && flags.iter().any(|v| v == "--settings");
    let projects = capture.is_some() && flags.iter().any(|v| v == "--projects");
    let share_smoke = capture.is_some() && flags.iter().any(|v| v == "--share");
    let picture_smoke = capture.is_some() && flags.iter().any(|v| v == "--picture");
    let commands = capture.is_some() && flags.iter().any(|v| v == "--commands");
    let find_smoke = capture.is_some() && flags.iter().any(|v| v == "--find");
    let fold_smoke =
        capture.is_some() && flags.iter().any(|v| v == "--folded" || v == "--unfolded");
    let hover_smoke = capture.is_some() && flags.iter().any(|v| v == "--hover");
    let files_smoke = capture.is_some() && flags.iter().any(|v| v == "--files");
    let assistant = capture.is_some() && flags.iter().any(|v| v == "--assistant");
    let split_scad_smoke = capture.is_some() && flags.iter().any(|v| v == "--split-scad");
    let scad_queue_smoke =
        split_scad_smoke || capture.is_some() && flags.iter().any(|v| v == "--scad-queue");
    let resize_smoke = capture.is_some() && flags.iter().any(|v| v == "--resize-scad");
    if resize_smoke && small {
        return Err("Use the full window for the SCAD width fixture.".into());
    }
    let scad = resize_smoke
        || fold_smoke
        || files_smoke
        || picture_smoke
        || scad_queue_smoke
        || assistant
        || find_smoke
        || hover_smoke
        || commands
        || share_smoke
        || projects
        || settings
        || open_modeling
        || print_check
        || diagnostics
        || animation
        || libraries
        || section
        || surface_smoke.is_some()
        || examples
        || (!mcp && flags.iter().any(|v| v == "--scad"));
    let preference = if flags.iter().any(|v| v == "--light") {
        egui::ThemePreference::Light
    } else {
        egui::ThemePreference::Dark
    };
    let msaa = !flags.iter().any(|v| v == "--no-msaa");
    let options = eframe::NativeOptions {
        depth_buffer: 32,
        multisampling: if msaa { 4 } else { 0 },
        renderer: eframe::Renderer::Wgpu,
        viewport: workbox_scad_ui::shell::viewport(egui::ViewportBuilder::default())
            .with_inner_size(size * scale)
            .with_min_inner_size(if portrait {
                size
            } else {
                egui::vec2(780., 560.)
            }),
        ..Default::default()
    };
    eframe::run_native(
        "Maker Workbox Desktop",
        options,
        Box::new(move |cc| {
            if msaa && let Some(gpu) = &cc.wgpu_render_state {
                workbox_cad_ui::register_msaa4(gpu);
            }
            workbox_cad_ui::theme::install(&cc.egui_ctx);
            shell::fonts(&cc.egui_ctx);
            cc.egui_ctx.set_theme(preference);
            if scale != 1. {
                cc.egui_ctx.set_zoom_factor(scale);
            }
            let mut history = History::default();
            if flags.iter().any(|v| v == "--snap-label") && !mcp {
                history.load(project::Project {
                    bin: bin::Bin::web_preset(),
                    ..Default::default()
                });
            }
            if capture.is_some() && flags.iter().any(|v| v == "--hf") {
                let mut bin = hf::Case::Medium.bin();
                bin.width = 2;
                bin.columns = 2;
                bin.depth = 2;
                bin.finish.label = bin::Label::Snap;
                bin.hf.as_mut().unwrap().distribution = hf::Distribution::Columns;
                if flags.iter().any(|v| v == "--hf-half") {
                    bin = hf::Case::Medium.bin();
                    bin.half[1] = true;
                }
                if flags.iter().any(|v| v == "--right-shelf") {
                    bin.width = 1;
                    bin.columns = 1;
                    bin.rows = 2;
                    bin.finish.set_wall(bin::Wall::Right);
                }
                history.load(project::Project {
                    bin,
                    ..Default::default()
                });
            }
            if capture.is_some() && flags.iter().any(|v| v == "--wall-slots") {
                let mut bin = history.bin();
                bin.width = 2;
                bin.columns = 2;
                bin.depth = 3;
                bin.rows = 3;
                bin.finish.label = bin::Label::Snap;
                bin.finish.set_wall(bin::Wall::Left);
                bin.finish.per_slot = bin.hf.is_none();
                history.load(project::Project {
                    bin,
                    ..Default::default()
                });
                if flags.iter().any(|v| v == "--individual-labels") {
                    let mut designs = ["M3", "M4", "M5"]
                        .into_iter()
                        .map(|name| {
                            history.project().label_defaults.bin_label(
                                name,
                                1,
                                flags.iter().any(|v| v == "--multicolor"),
                            )
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    if flags.iter().any(|v| v == "--symbol-preview") {
                        designs[0] = designs[0].clone().with_symbol();
                    }
                    history.set_bin_label(Some(designs[0].clone()))?;
                    history.set_slots(project::SlotLabels {
                        individual: true,
                        paused: None,
                        designs,
                    })?;
                    history.queue_bin()?;
                    history.mark_saved();
                }
            }
            if capture.is_some() && flags.iter().any(|v| v == "--pockets") {
                use tools::{Pocket, Shape, Tools};
                let mut bin = history.bin();
                bin.columns = 1;
                bin.finish.label = bin::Label::None;
                if bin.hf.is_none() {
                    bin.set_half_units([3, 4]);
                }
                let p = Pocket {
                    name: "Driver".into(),
                    shape: Shape::Capsule,
                    width: 18.,
                    length: 58.,
                    x: -12.,
                    y: 0.,
                    angle: 0.,
                    depth: 14.,
                    clearance: 0.3,
                };
                let q = Pocket {
                    name: "Socket".into(),
                    shape: Shape::Ellipse,
                    width: 19.,
                    length: 19.,
                    x: 12.,
                    y: 17.,
                    depth: 9.,
                    ..p.clone()
                };
                bin.tools = Some(std::sync::Arc::new(Tools {
                    pockets: vec![
                        p,
                        q.clone(),
                        Pocket {
                            y: -12.,
                            depth: 7.,
                            ..q
                        },
                    ],
                }));
                history.load(project::Project {
                    bin,
                    ..Default::default()
                });
            }
            if scad_queue_smoke {
                history.set_jobs(vec![queue::Job::Bin {
                    bin: bin::Bin::default(),
                    copies: 1,
                }])?;
            }
            let mut custom = None;
            let sbc_connect_smoke = capture.is_some() && flags.iter().any(|v| v == "--sbc-connect");
            let tab = if cfg!(feature = "customizer")
                && capture.is_some()
                && flags.iter().any(|v| v == "--document")
            {
                custom = Some(customizer::Design::sample(&cc.egui_ctx)?);
                Tab::Document
            } else if sbc_connect_smoke || flags.iter().any(|v| v == "--sbc") {
                Tab::Sbc
            } else if cfg!(feature = "customizer") && flags.iter().any(|v| v == "--gallery") {
                Tab::Gallery
            } else if cfg!(feature = "customizer") && flags.iter().any(|v| v == "--home") {
                Tab::Home
            } else if scad {
                Tab::Scad
            } else if capture.is_some() && flags.iter().any(|v| v == "--cases") {
                history.load(project::Project {
                    rugged: Some(cases::Design::fixture(flags.iter().any(|v| v == "--clear"))),
                    ..Default::default()
                });
                if flags.iter().any(|v| v == "--filled") {
                    history
                        .set_interior(history.project().rugged.as_ref().unwrap().fixture_plan())?;
                } else if flags.iter().any(|v| v == "--case-layout") {
                    history
                        .set_interior(history.project().rugged.as_ref().unwrap().blank_plan())?;
                }
                if flags.iter().any(|v| v == "--nameplate") {
                    let i = history.design_nameplate(true)?;
                    if !flags.iter().any(|v| v == "--edit-plate") {
                        history.apply_nameplate(history.project().labels[i].clone())?;
                    }
                }
                if flags.iter().any(|v| v == "--case-scad") {
                    Tab::Scad
                } else if flags.iter().any(|v| v == "--edit-plate")
                    && !history.project().labels.is_empty()
                {
                    Tab::Labels
                } else if flags.iter().any(|v| v == "--case-queue") {
                    if history.project().interior.is_some() {
                        history.queue_kit(true)?;
                    } else {
                        history.queue_case()?;
                    }
                    Tab::Queue
                } else if flags.iter().any(|v| v == "--case-layout") {
                    Tab::Layout
                } else {
                    Tab::Cases
                }
            } else if capture.is_some() && flags.iter().any(|v| v == "--labels") {
                let mut sample = labels::Label::sample();
                let printer = flags.iter().any(|v| v == "--label-plates").then(|| {
                    sample.qty = 3;
                    let mut p = baseplate::default_printer();
                    p.name = "Compact test printer".into();
                    p.width = 90.;
                    p.depth = 90.;
                    p.preset.clear();
                    p
                });
                history.load(project::Project {
                    labels: vec![sample],
                    accessory: flags
                        .iter()
                        .find_map(|v| v.to_str()?.strip_prefix("--accessory="))
                        .map(labels::accessory::Design::fixture),
                    printer,
                    bin: bin::Bin::web_preset(),
                    ..Default::default()
                });
                Tab::Labels
            } else if (capture.is_some() || mcp) && flags.iter().any(|v| v == "--cuts") {
                if capture.is_some() && flags.iter().any(|v| v == "--expand-cuts") {
                    cc.egui_ctx
                        .data_mut(|d| d.insert_temp(egui::Id::unique("cut-inspection"), true));
                }
                let mut cuts = cuts::Design::default();
                if flags.iter().any(|v| v == "--linear") {
                    cuts.job = cuts::Job::frame();
                }
                history.load(project::Project {
                    other_cuts: flags
                        .iter()
                        .any(|v| v == "--combined")
                        .then(|| cuts::Design {
                            job: if cuts.job.linear() {
                                cuts::Job::cabinet()
                            } else {
                                cuts::Job::frame()
                            },
                            choice: 0,
                        }),
                    cuts: Some(cuts),
                    ..Default::default()
                });
                Tab::Cuts
            } else if capture.is_some() && flags.iter().any(|v| v == "--queue-baseplate") {
                history.set_baseplate(baseplate::Baseplate {
                    size: [350., 168.],
                    ..Default::default()
                })?;
                history.queue_baseplate(None, false)?;
                Tab::Queue
            } else if capture.is_some() && flags.iter().any(|v| v == "--baseplate") {
                Tab::Baseplates
            } else if capture.is_some() && flags.iter().any(|v| v == "--layout") {
                history.load(project::Project {
                    bin: history.bin(),
                    layout: if flags.iter().any(|v| v == "--pick-cell") {
                        layout::Layout::default()
                    } else if flags.iter().any(|v| v == "--hf") {
                        if flags.iter().any(|v| v == "--hf-half") {
                            let mut plan = layout::Layout::for_case(hf::Case::Medium);
                            for _ in 0..2 {
                                plan.add(layout::Tile::new(0, 0, history.bin()))?;
                            }
                            plan
                        } else {
                            layout::Layout::hf_example()
                        }
                    } else {
                        let mut example = layout::Layout::example();
                        if flags.iter().any(|v| v == "--details") {
                            example.tiles[0].bin.columns = 3;
                            example.tiles[0].bin.rows = 2;
                            example.tiles[1].bin.finish = bin::Bin::web_preset().finish;
                            example.tiles[2].bin.scoop = true;
                            example.tiles[5].bin.rows = 4;
                            example.tiles[7].bin.columns = 2;
                            example.depth += 21.;
                            example.width += 21.;
                            example.half_edges = [true, false, false, true];
                        }
                        example
                    },
                    ..Default::default()
                });
                Tab::Layout
            } else if capture.is_some() && flags.iter().any(|v| v == "--queue") {
                if flags.iter().any(|v| v == "--matching-label") {
                    let mut bin = bin::Bin::web_preset();
                    bin.finish.units = 2;
                    history.load(project::Project {
                        bin,
                        bin_label: Some(labels::Label::sample()),
                        ..Default::default()
                    });
                    history.queue_bin()?;
                } else {
                    history.load(project::Project {
                        jobs: vec![
                            queue::Job::Bin {
                                bin: bin::Bin::default(),
                                copies: 5,
                            },
                            queue::Job::Bin {
                                bin: bin::Bin::web_preset(),
                                copies: 3,
                            },
                        ],
                        ..Default::default()
                    });
                }
                Tab::Queue
            } else if cfg!(feature = "customizer")
                && capture.is_none()
                && !mcp
                && !flags.iter().any(|v| v == "--bins")
            {
                Tab::Home
            } else {
                Tab::Bins
            };
            Ok(Box::new(Desktop {
                custom,
                source: customizer::Source::for_capture(
                    capture.is_some() && flags.iter().any(|v| v == "--model-github"),
                ),
                sbc_connect_smoke,
                sbc: if sbc_connect_smoke {
                    sbc::Workbench::connection_preview()
                } else {
                    Default::default()
                },
                mark: shell::mark(&cc.egui_ctx),
                tab,
                case: {
                    let mut bench =
                        cases::ui::Workbench::new(flags.iter().any(|v| v == "--case-base"));
                    if capture.is_some()
                        && history
                            .project()
                            .rugged
                            .as_ref()
                            .is_some_and(|d| d.inserted().is_some())
                    {
                        bench.applied();
                        if flags.iter().any(|v| v == "--inspect-plate") {
                            bench.inspect_insert();
                        }
                    }
                    bench
                },
                labels: if history.project().accessory.is_some() {
                    labels::Workbench::accessory_preview()
                } else if capture.is_some() && flags.iter().any(|v| v == "--label-grid") {
                    labels::Workbench::grid_preview(history.project())
                } else if capture.is_some() && flags.iter().any(|v| v == "--label-emboss") {
                    labels::Workbench::raised_preview()
                } else if capture.is_some() && flags.iter().any(|v| v == "--label-plates") {
                    labels::Workbench::plate_preview()
                } else if capture.is_none() && !mcp {
                    labels::Workbench::local()
                } else {
                    Default::default()
                },
                batch: queue_ui::QueueView::new(cc.egui_ctx.clone()),
                plates: baseplate_ui::Plates::new(flags.iter().any(|v| v == "--segment")),
                blades: if mcp {
                    None
                } else if let Some(folder) = capture.as_ref() {
                    Some(cuts::Blades::preview(
                        folder,
                        flags.iter().any(|v| v == "--blades"),
                    )?)
                } else {
                    Some(cuts::Blades::local())
                },
                cutter: if capture.is_some() && flags.iter().any(|v| v == "--sheet-settings") {
                    cuts::Workbench::sheet_preview()
                } else {
                    Default::default()
                },
                planner: if flags.iter().any(|v| v == "--case-layout") {
                    layout_ui::Planner::interior_preview(flags.iter().any(|v| v == "--3d"))
                } else {
                    layout_ui::Planner::new(
                        capture.is_none() || flags.iter().any(|v| v == "--3d" || v == "--split"),
                    )
                    .with_split(flags.iter().any(|v| v == "--split"))
                },
                editor: {
                    let mut editor = if fold_smoke {
                        let source = "// Flanged spacer
bore = 5;
height = 14;

module spacer(h, r) {
    difference() {
        union() {
            cylinder(h=h, r=9);
            cylinder(h=3, r=16);
        }
        translate([0,0,-1])
            cylinder(h=h+2, r=r);
    }
}

$fn = 64;
spacer(height, bore);";
                        let mut editor = workbox_scad_ui::Workbench::with_starter(
                            cc.egui_ctx.clone(),
                            source.into(),
                        );
                        editor.fold_all(flags.iter().any(|v| v == "--folded"));
                        editor
                    } else if find_smoke {
                        let source = "radius = 14;
difference() {
    cylinder(h=6, r=radius, $fn=64);
    translate([0,0,-1])
        cylinder(h=8, r=radius/2, $fn=64);
}";
                        let mut editor = workbox_scad_ui::Workbench::with_starter(
                            cc.egui_ctx.clone(),
                            source.into(),
                        );
                        editor.show_find(Some("radius"));
                        editor
                    } else if hover_smoke {
                        workbox_scad_ui::Workbench::with_starter(
                            cc.egui_ctx.clone(),
                            "cylinder(h=18, r=12, $fn=64);".into(),
                        )
                    } else if open_modeling {
                        workbox_scad_ui::Workbench::with_starter(
                            cc.egui_ctx.clone(),
                            "cube([20,15,10], center=true);".into(),
                        )
                    } else if print_check {
                        workbox_scad_ui::Workbench::with_starter(
                            cc.egui_ctx.clone(),
                            "cube([30,20,5]);\ntranslate([8,5,12]) cube([14,10,3]);".into(),
                        )
                    } else if diagnostics {
                        workbox_scad_ui::Workbench::with_starter(
                            cc.egui_ctx.clone(),
                            "echo(missing);\ncube([35,15,10],center=true);".into(),
                        )
                    } else if animation {
                        workbox_scad_ui::Workbench::with_starter(
                            cc.egui_ctx.clone(),
                            "rotate([0,0,360*$t])\n    cube([35,15,10],center=true);".into(),
                        )
                    } else {
                        workbox_scad_ui::Workbench::new(cc.egui_ctx.clone())
                    };
                    editor.enable_print_queue();
                    editor.add_font(labels::case_asset(labels::CASE_FACE)?)?;
                    if let Some(dir) = capture.as_ref()
                        && flags.iter().any(|v| v == "--case-scad")
                        && let Some(d) = history.project().rugged.as_ref()
                    {
                        std::fs::create_dir_all(dir)?;
                        let part = if flags.iter().any(|v| v == "--case-base") {
                            cases::Part::Base
                        } else if flags.iter().any(|v| v == "--inspect-plate") {
                            cases::Part::Label
                        } else {
                            cases::Part::Lid
                        };
                        let root = d.scad_copy(&std::path::absolute(dir)?, part)?;
                        editor.open_folder(&root, Some(&root.join("main.scad")))?;
                    }
                    editor.set_assistant_program(std::env::current_exe()?);
                    if capture.is_none() && !mcp {
                        editor.restore_preferences(&cc.egui_ctx);
                    }
                    if share_smoke || assistant || files_smoke {
                        let project =
                            std::path::absolute(capture.as_ref().unwrap().join("Bracket"))?;
                        std::fs::create_dir_all(project.join("parts"))?;
                        if files_smoke {
                            std::fs::write(project.join("README.md"), "Bracket fixture")?;
                            std::fs::write(project.join("profile.svg"), "<svg/>")?;
                        }
                        let main = project.join("main.scad");
                        std::fs::write(&main, "include <parts/size.scad>\ncube([width,5,6]);")?;
                        std::fs::write(project.join("parts/size.scad"), "width=8;")?;
                        std::fs::write(
                            project.join("sample.stl"),
                            "solid sample\nendsolid sample\n",
                        )?;
                        editor
                            .open_folder(&project, Some(&main))
                            .map_err(std::io::Error::other)?;
                        if assistant {
                            editor.show_assistant();
                        } else if share_smoke {
                            editor.show_share(&cc.egui_ctx);
                        }
                    }
                    if projects {
                        let output = capture.as_ref().unwrap();
                        for title in ["Sensor mount", "Gear housing", "Parts box"] {
                            let project = std::path::absolute(output.join(title))?;
                            std::fs::create_dir(&project)?;
                            let path = project.join("main.scad");
                            std::fs::write(&path, "cube([20,30,10]);")?;
                            editor
                                .open_folder(&project, Some(&path))
                                .map_err(std::io::Error::other)?;
                        }
                        editor.show_projects();
                    }
                    if settings {
                        editor.show_settings();
                    }
                    if commands {
                        editor.show_commands();
                    }
                    editor.set_section(section);
                    if print_check {
                        editor.check_print();
                    }
                    if libraries {
                        editor.show_libraries();
                    }
                    if examples {
                        editor.show_examples();
                    }
                    editor
                },
                session: mcp.then(|| agent::Session::start(cc.egui_ctx.clone(), tab)),
                history,
                printer_draft: (capture.is_some() && flags.iter().any(|v| v == "--printer"))
                    .then(crate::baseplate::default_printer),
                preview: Preview::new(cc.egui_ctx.clone()),
                view: SolidView::default(),
                requested: None,
                solid: None,
                bin_display: None,
                labels_ready: false,
                error: None,
                status: String::new(),
                title: "Untitled".into(),
                deadline: capture
                    .as_ref()
                    .map(|_| std::time::Instant::now() + std::time::Duration::from_secs(15)),
                focus_finding: print_check && flags.iter().any(|v| v == "--focus-finding"),
                open_modeling,
                scad_queue_smoke,
                split_scad_smoke,
                share_smoke,
                picture_smoke,
                hover_smoke,
                resize_smoke: resize_smoke.then_some(0),
                settings_smoke: settings
                    || (capture.is_some() && flags.iter().any(|v| v == "--printer"))
                    || (capture.is_some() && flags.iter().any(|v| v == "--model-github"))
                    || (capture.is_some() && flags.iter().any(|v| v == "--expand-cuts")),
                camera_smoke: (capture.is_some() && flags.iter().any(|v| v == "--check-camera"))
                    .then(Vec::new),
                grip_smoke: (capture.is_some() && flags.iter().any(|v| v == "--drag-bin"))
                    .then_some(0),
                pocket_smoke: (capture.is_some()
                    && flags.iter().any(|v| v == "--pockets")
                    && flags.iter().any(|v| v == "--drag-pocket"))
                .then_some(0),
                cell_smoke: (capture.is_some() && flags.iter().any(|v| v == "--pick-cell"))
                    .then_some(0),
                picker_smoke: (capture.is_some() && flags.iter().any(|v| v == "--workspaces"))
                    .then_some(0),
                hover_since: None,
                surface_smoke,
                next_frame: None,
                compare_frame: flags.iter().any(|v| v == "--compare-frame"),
                capture,
            }))
        }),
    )?;
    Ok(())
}
