use crate::{
    Desktop,
    preview::{Preview, Request},
    queue::{Batch, Bed, Job},
};
use eframe::egui::{self, Button, Ui};
use scad_engine::{Format, Geometry};
use std::sync::Arc;
use workbox_cad_ui::SolidView;

pub struct QueueView {
    pub scad_version: Option<(u64, u64)>,
    pub failure: Option<String>,
    worker: Preview,
    generation: u64,
    requested: Option<(u64, usize)>,
    pub(crate) page: usize,
    pub packed: Option<Arc<Batch>>,
    pub saving: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    saved: Option<String>,
    pub mesh: Option<Arc<Geometry>>,
    metrics: Option<crate::inspect::Metrics>,
    view: SolidView,
}
impl QueueView {
    pub fn new(ctx: egui::Context) -> Self {
        Self {
            worker: Preview::new(ctx),
            scad_version: None,
            failure: None,
            generation: 0,
            requested: None,
            page: 0,
            packed: None,
            saving: None,
            saved: None,
            mesh: None,
            metrics: None,
            view: SolidView::default(),
        }
    }
}

fn job_label(
    project: &crate::project::Project,
    ui: &mut Ui,
    job: &Job,
    i: usize,
    active: Option<(u64, u64)>,
) -> bool {
    let mut split = false;
    match job {
        Job::Case { case, part, .. } => {
            ui.label(format!("{}.   Case · {}", i + 1, part.title()));
            if let Some(p) = case.pause_for(*part) {
                ui.small(format!(
                    "Pause after layer {} · {} mm layers",
                    p.after, p.layer
                ));
            }
            if project.rugged.as_ref().is_none_or(|d| d.shell() != **case) {
                ui.weak("Keeps the queued case design.");
            }
        }
        Job::GridClick { gridclick: g, .. } => {
            ui.label(format!("{}.   {}", i + 1, g.name()));
            let [w, d] = g.plate.size;
            ui.small(format!("Drawer {w} × {d} mm"));
            if g.plate != project.baseplate
                || g.bed != crate::baseplate::bed(project.printer.as_ref())
            {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "Design or bed changed. This copy keeps the queued shape.",
                );
            }
        }
        Job::Bin { bin: b, .. } => {
            let family = if b.hf.is_some() { "HF " } else { "" };
            ui.label(format!(
                "{}.   {family}{}   ·   {} × {} compartments",
                i + 1,
                b.size_label(),
                b.columns,
                b.rows
            ));
        }
        Job::Label { label, .. } => {
            ui.label(format!("{}.   Label · {}", i + 1, label.title()));
            let [x, y, _] = label.size();
            ui.small(format!(
                "{x:.1} × {y:.1} mm · {}",
                if label.flush() && label.marked() {
                    "Face down · AMS"
                } else {
                    "Single material"
                }
            ));
        }
        Job::Scad { scad, .. } => {
            ui.label(format!("{}.   SCAD · {}", i + 1, scad.name));
            let [x, y, z] = scad.size();
            ui.small(format!("{x:.2} × {y:.2} × {z:.2} mm"));
            let (count, raised) = scad.pieces();
            if raised {
                ui.colored_label(ui.visuals().warn_fg_color, "Some solids are above the bed.");
            }
            if count > 1
                && ui
                    .button("Separate solids")
                    .on_hover_text(
                        "Pack disconnected solids individually. Undo restores the assembly.",
                    )
                    .clicked()
            {
                split = true;
            }
            if active.is_some_and(|(source, v)| source == scad.source && v != scad.version) {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "Design changed or needs a render. This copy keeps the queued shape.",
                );
            } else {
                ui.small("Snapshot · independent of the source");
            }
        }
    }

    split
}

impl Desktop {
    pub fn enqueue(&mut self) {
        self.error = self.history.queue_bin().err();
        if self.error.is_none() {
            self.status = "Added to print queue".into();
        }
    }

    pub fn enqueue_scad(&mut self, part: workbox_scad_ui::PrintPart) -> Result<(), String> {
        let version = (part.source, part.version);
        let mut jobs = self.history.project().jobs.clone();
        let scad = crate::queue::Snapshot::new(part)?;
        Job::add(&mut jobs, Job::Scad { scad, copies: 1 });
        self.history.set_jobs(jobs)?;
        self.batch.scad_version = Some(version);
        Ok(())
    }

    fn queue_sidebar(&mut self, ui: &mut Ui) {
        let p = self.history.project().printer.as_ref();
        let bed = Bed::new(p);
        let mut jobs = self.history.project().jobs.clone();
        let total = jobs.iter().map(Job::copies).sum::<u16>();
        crate::shell::section(ui, &format!("Queued parts  ·  {total} copies"));
        if self
            .history
            .project()
            .jobs
            .iter()
            .any(|j| matches!(j, Job::GridClick { .. }))
        {
            ui.small("GridClick bed limits apply to all parts · 4 mm gaps");
        } else {
            ui.small(format!(
                "{} mm left margin · 5 mm other edges · 4 mm gaps",
                bed.left
            ));
        }
        ui.separator();

        let mut remove = None;
        let mut split = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (i, j) in jobs.iter_mut().enumerate() {
                ui.push_id(i, |ui| {
                    if job_label(self.history.project(), ui, j, i, self.batch.scad_version) {
                        split = Some(i);
                    }
                    ui.horizontal(|ui| {
                        let id = ui.label("Copies").id;
                        ui.add_sized(
                            [76., 30.],
                            egui::DragValue::new(j.copies_mut())
                                .update_while_editing(false)
                                .range(1..=576)
                                .speed(0.1),
                        )
                        .labelled_by(id);
                        if ui
                            .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.button("Remove")
                            })
                            .inner
                            .clicked()
                        {
                            remove = Some(i);
                        }
                    });
                    ui.separator();
                });
            }
        });
        if let Some(i) = split {
            self.error = self.separate_solids(i).err();
            return;
        }
        if let Some(i) = remove {
            jobs.remove(i);
        }
        if jobs != self.history.project().jobs {
            self.error = self.history.set_jobs(jobs).err();
        }
    }

    pub fn separate_solids(&mut self, i: usize) -> Result<(), String> {
        let mut jobs = self.history.project().jobs.clone();
        let Some(Job::Scad { scad, copies }) = jobs.get(i) else {
            return Err("Select a SCAD part.".into());
        };
        let parts = scad.split(*copies)?;
        jobs.splice(i..=i, parts);
        self.history.set_jobs(jobs)
    }

    fn update_plate(&mut self, frame: &eframe::Frame) {
        let q = &mut self.batch;
        let revision = self.history.revision();
        if q.requested.is_none_or(|(r, _)| r != revision) {
            q.page = 0;
            q.packed = None;
            q.saved = None;
        }
        let key = (revision, q.page);
        if q.requested != Some(key) {
            q.generation += 1;
            q.mesh = None;
            q.metrics = None;
            if q.requested.is_some_and(|(_, page)| page != q.page) {
                q.view.fit();
            }
            q.requested = Some(key);
            let project = self.history.project();
            q.failure = None;
            if project.jobs.is_empty() {
                q.worker.cancel(q.generation);
                return;
            }
            q.failure = q
                .worker
                .start(
                    q.generation,
                    Request::Plate(
                        project.jobs.clone(),
                        Bed::new(project.printer.as_ref()),
                        q.page,
                    ),
                )
                .err();
        }
        if let Some((outcome, packed)) = q.worker.poll(q.generation) {
            q.packed = packed;
            let bed = Bed::new(self.history.project().printer.as_ref());
            q.view.set_build_plate(Some([bed.width, bed.depth]));
            q.failure = outcome
                .and_then(|mesh| {
                    q.view.replace(
                        frame.wgpu_render_state().ok_or("GPU unavailable.")?,
                        mesh.clone(),
                    )?;
                    if let Geometry::Solid(m) = mesh.as_ref() {
                        q.metrics = Some(m.into());
                    }
                    q.mesh = Some(mesh);

                    Ok(())
                })
                .err();
        }
    }

    pub fn queue_ui(&mut self, ui: &mut Ui, frame: &eframe::Frame) {
        crate::shell::tools(ui, self.mark.id(), crate::Tab::Queue, |ui| {
            let bed = Bed::new(self.history.project().printer.as_ref());
            ui.weak(format!("{} × {} × {} mm", bed.width, bed.depth, bed.height));
            crate::shell::output_tools(ui, |ui| {
                let q = &self.batch;
                let current = q.requested == Some((self.history.revision(), q.page));
                let mut plate = false;
                let mut batch = None;
                crate::shell::export_dropdown(
                    ui,
                    !self.history.project().jobs.is_empty() && q.saving.is_none(),
                    |ui| {
                        plate = ui
                            .add_enabled(
                                current && q.mesh.is_some(),
                                Button::new("3MF · Current plate…"),
                            )
                            .clicked();
                        if ui
                            .add_enabled(
                                current && q.packed.is_some(),
                                Button::new("3MF · All plates…"),
                            )
                            .clicked()
                        {
                            batch = Some(false);
                        }
                        if ui.button("ZIP · Separate files…").clicked() {
                            batch = Some(true);
                        }
                        if plate || batch.is_some() {
                            ui.close();
                        }
                    },
                );
                if plate
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("3MF", &["3mf"])
                        .set_file_name(format!("{}-plate-{}.3mf", self.title, q.page + 1))
                        .save_file()
                {
                    self.error = self.export(&path, Format::ThreeMf).err();
                }
                if let Some(separate) = batch {
                    self.save_batch(ui, separate);
                }
                self.printer_button(ui);
            });
        });
        let canvas = crate::shell::sidebar(ui, "queue-list", |ui| self.queue_sidebar(ui));
        self.update_plate(frame);
        self.batch_exports(ui);
        canvas
            .show(ui, |ui| {
                if let Some(e) = &self.error {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
                if self.history.project().jobs.is_empty() {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            "Add parts from the model you’re editing. In SCAD Editor, choose Export > Add to print queue.",
                        )
                    });
                    return;
                }
                let q = &mut self.batch;
                if let Some(message) = &q.failure {
                    ui.colored_label(ui.visuals().error_fg_color, message);
                } else if q.mesh.is_none() {
                    ui.label("Building plates…");
                }
                if let Some(message) = &q.saved {
                    ui.small(message);
                }
                let Some(count) = q.packed.as_ref().map(|b| b.count()) else {
                    return;
                };
                let mut page = q.page;

                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(page > 0, Button::new("Previous")).clicked() {
                        page -= 1;
                    }
                    ui.strong(format!("Plate {} of {}", q.page + 1, count));
                    if ui
                        .add_enabled(page + 1 < count, Button::new("Next"))
                        .clicked()
                    {
                        page += 1;
                    }
                    if let Some(metrics) = q.metrics {
                        self.inspect.print.button(ui, metrics);
                    }

                });
                if q.mesh.is_some() {
                    self.editor.show_model_view(ui, &mut q.view);
                }
                if page != q.page {
                    q.page = page;
                    ui.ctx().request_repaint();

                }
            });
    }
}

impl Desktop {
    fn batch_exports(&mut self, ui: &mut Ui) {
        let q = &mut self.batch;
        if let Some(rx) = &q.saving {
            match rx.try_recv() {
                Ok(Ok(message)) => {
                    q.saved = Some(message);
                    q.saving = None;
                }
                Ok(Err(e)) => {
                    self.error = Some(e);
                    q.saving = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.error = Some("The export worker stopped.".into());
                    q.saving = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    egui::Modal::new(egui::Id::unique("batch-writing")).show(ui.ctx(), |ui| {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Writing print files…");
                        });
                    });
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(100));
                    return;
                }
            }
        }
        if self
            .history
            .project()
            .jobs
            .iter()
            .any(|j| matches!(j, Job::Scad { .. }))
        {
            egui::Panel::bottom("batch-notice").show(ui, |ui| {
                ui.small("SCAD parts use slot 1. Separate files retain SCAD colors.");
            });
        }
    }
    fn save_batch(&mut self, ui: &Ui, separate: bool) {
        let q = &mut self.batch;
        let ext = if !separate { "3mf" } else { "zip" };
        let Some(path) = rfd::FileDialog::new()
            .add_filter(ext, &[ext])
            .set_file_name(format!("{}-queue.{ext}", self.title))
            .save_file()
        else {
            return;
        };
        let before = match crate::project::stamp(&path) {
            Ok(before) => before,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        let packed = q.packed.clone();
        let project = self.history.project().clone();
        let (tx, rx) = std::sync::mpsc::channel();
        q.saving = Some(rx);
        q.saved = None;
        self.error = None;
        std::thread::spawn(move || {
            let result = if separate {
                crate::queue::export::parts(&project, &path, before)
            } else {
                packed
                    .ok_or_else(|| "Wait for the plate preview.".to_string())
                    .and_then(|b| b.export(&project, &path, before))
            };
            let _ = tx.send(result.map(|_| format!("Saved {}", path.display())));
        });
        ui.ctx().request_repaint();
    }
}
