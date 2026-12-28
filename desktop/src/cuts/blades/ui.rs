use super::*;
use eframe::egui::{self, Button, TextEdit, Ui};
use workbox_cad_ui::theme::primary;

impl Blades {
    pub fn preview(folder: &Path, open: bool) -> Result<Self, String> {
        let mut b = Self::load(Some(folder.join("kerfpath-tools.json")));
        if open {
            b.commit(vec![
                Blade {
                    id: "track".into(),
                    name: "Track saw · plywood".into(),
                    kerf: 1.6,
                },
                Blade {
                    id: "table".into(),
                    name: "Table saw · combination".into(),
                    kerf: 3.175,
                },
            ])?;
            b.reload()?;
            b.draft = Some(Draft {
                width: "1.6 mm".into(),
                ..Default::default()
            });
        }
        Ok(b)
    }
    pub(in crate::cuts) fn selector(&mut self, ui: &mut Ui, job: &mut Job) {
        let selected = self.profiles.iter().find(|b| b.matches(&job.settings));
        ui.horizontal(|ui| {
            ui.add_sized(
                [96., 26.],
                egui::Label::new("Saw / blade").halign(egui::Align::Min),
            );
            egui::ComboBox::from_id_salt("saw-blade")
                .selected_text(selected.map_or("Custom kerf", |b| &b.name))
                .width(157.)
                .truncate()
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(selected.is_none(), "Custom kerf")
                        .clicked()
                    {
                        job.settings.blade_profile_id = None;
                    }
                    for b in &self.profiles {
                        let label = format!("{} · {} {}", b.name, job.dim(b.kerf), job.unit());
                        if ui
                            .selectable_label(b.matches(&job.settings), label)
                            .clicked()
                        {
                            b.apply(&mut job.settings);
                        }
                    }
                });
        });
    }
    pub(in crate::cuts) fn button(&mut self, ui: &mut Ui, job: &Job) {
        if ui.button("Saws & blades").clicked() {
            if let Err(e) = self.reload() {
                self.load_error = Some(e);
            }
            self.draft = Some(Draft {
                width: job.dim(job.settings.kerf),
                ..Default::default()
            });
        }
    }
    pub(in crate::cuts) fn dialog(&mut self, ctx: &egui::Context, job: &mut Job) {
        let Some(mut draft) = self.draft.take() else {
            return;
        };
        let id = egui::Id::unique("blade-profiles");
        let modal = egui::Modal::new(id)
            .area(egui::Modal::default_area(id).fade_in(false))
            .show(ctx, |ui| {
                ui.set_width(500.);
                ui.horizontal(|ui| {
                    ui.heading("Saws & blades");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            ui.close();
                        }
                    });
                });
                egui::ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 105.).max(180.))
                    .show(ui, |ui| {
                        self.actions(ui, job, &mut draft);
                        self.rows(ui, job, &mut draft);
                        self.form(ui, job, &mut draft);
                    });
            });
        if !modal.should_close() {
            self.draft = Some(draft);
        }
    }

    fn actions(&mut self, ui: &mut Ui, job: &Job, draft: &mut Draft) {
        ui.label("Kerf is the width removed by the blade.");
        ui.horizontal(|ui| {
            if ui.button("Import profiles").clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("Tool library", &["json"])
                    .pick_file()
            {
                draft.error = self.import(&path).err();
            }
            if ui
                .add_enabled(!self.profiles.is_empty(), Button::new("Export profiles"))
                .clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("Tool library", &["json"])
                    .set_file_name("kerfpath-tools.json")
                    .save_file()
            {
                draft.error = encode(&self.profiles)
                    .and_then(|bytes| project::write(&path, &bytes))
                    .err();
            }
            if ui.button("Reload profiles").clicked() {
                match self.reload() {
                    Ok(()) => {
                        *draft = Draft {
                            width: job.dim(job.settings.kerf),
                            ..Default::default()
                        }
                    }
                    Err(e) => self.load_error = Some(e),
                }
            }
        });
        if let Some(e) = self.load_error.as_ref().or(draft.error.as_ref()) {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        ui.separator();
    }
    fn rows(&mut self, ui: &mut Ui, job: &mut Job, draft: &mut Draft) {
        if self.profiles.is_empty() {
            ui.label("No saved profiles.");
        }
        let mut remove = None;
        egui::ScrollArea::vertical()
            .id_salt("blade-rows")
            .max_height(160.)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for (i, b) in self.profiles.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(270.);
                            ui.add(
                                egui::Label::new(egui::RichText::new(&b.name).strong()).truncate(),
                            )
                            .on_hover_text(&b.name);
                            ui.small(format!("{} {} kerf", job.dim(b.kerf), job.unit()));
                        });
                        if ui.button("Use").clicked() {
                            b.apply(&mut job.settings);
                            ui.close();
                        }
                        if ui.button("Edit").clicked() {
                            *draft = Draft {
                                editing: Some(b.id.clone()),
                                name: b.name.clone(),
                                width: job.dim(b.kerf),
                                error: None,
                            };
                        }
                        if ui.button("Delete").clicked() {
                            remove = Some(i);
                        }
                    });
                }
            });
        if let Some(i) = remove {
            let mut next = self.profiles.clone();
            let removed = next.remove(i);
            draft.error = self.commit(next).err();
            if draft.error.is_none() && draft.editing.as_ref() == Some(&removed.id) {
                *draft = Draft {
                    width: job.dim(job.settings.kerf),
                    ..Default::default()
                };
            }
        }
        ui.separator();
    }
    fn form(&mut self, ui: &mut Ui, job: &Job, draft: &mut Draft) {
        let editing = draft.editing.is_some();
        ui.strong(if editing {
            "Edit profile"
        } else {
            "Add profile"
        });
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label("Saw / blade name");
                ui.add(
                    TextEdit::singleline(&mut draft.name)
                        .desired_width(300.)
                        .char_limit(100)
                        .hint_text("Track saw / thin-kerf blade"),
                );
            });
            ui.vertical(|ui| {
                ui.label(format!("Kerf ({})", job.unit()));
                ui.add(
                    TextEdit::singleline(&mut draft.width)
                        .desired_width(137.)
                        .char_limit(60),
                )
                .on_hover_text("Examples include 1.6 mm and 1/16 in.");
            });
        });
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    self.load_error.is_none(),
                    primary(if editing {
                        "Save changes"
                    } else {
                        "Save profile"
                    }),
                )
                .clicked()
            {
                match self.save(draft, job) {
                    Ok(()) => {
                        *draft = Draft {
                            width: job.dim(job.settings.kerf),
                            ..Default::default()
                        }
                    }
                    Err(e) => draft.error = Some(e),
                }
            }
            if editing && ui.button("Cancel edit").clicked() {
                *draft = Draft {
                    width: job.dim(job.settings.kerf),
                    ..Default::default()
                };
            }
        });
        ui.small("Profiles are saved on this device. Select Use to apply a blade to this project. Export profiles separately to transfer them.");
    }
}
