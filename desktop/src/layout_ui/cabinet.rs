use super::*;
use crate::project::{History, cabinet::Action};

#[derive(Default)]
pub(super) struct Panel {
    edit: Option<(Action, String)>,
    error: Option<String>,
}

impl Panel {
    fn csv_menu(&mut self, ui: &mut Ui, plan: &mut Layout, interior: bool) {
        use crate::labels::sheets;
        let Some(result) = sheets::menu(
            ui,
            "bins",
            |path| sheets::bins(path, plan),
            |path| sheets::save_bins(path, plan),
        ) else {
            return;
        };
        match result {
            Ok(Some(next)) => {
                let target = if interior { "case interior" } else { "layout" };
                let message = format!(
                    "Replace {} bins in the current {target} with {} imported bins? You can undo this change.",
                    plan.tiles.len(),
                    next.tiles.len()
                );
                if plan.tiles.is_empty()
                    || rfd::MessageDialog::new()
                        .set_title("Replace bins?")
                        .set_description(message)
                        .set_buttons(rfd::MessageButtons::OkCancel)
                        .show()
                        == rfd::MessageDialogResult::Ok
                {
                    *plan = next;
                    *self = Self::default();
                }
            }
            Ok(None) => self.error = None,
            Err(e) => self.error = Some(e),
        }
    }
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        h: &mut History,
        plan: &mut Layout,
        interior: bool,
    ) -> bool {
        let p = h.project();
        let c = &p.cabinet;
        let mut action = None;
        let count = c.others().count() + 1;
        ui.horizontal(|ui| {
            let caption = ui.small(format!("Cabinet · {count}")).id;
            egui::ComboBox::from_id_salt("cabinet")
                .width((ui.available_width() - 80.).max(90.))
                .truncate()
                .selected_text(&c.active)
                .show_ui(ui, |ui| {
                    let bins =
                        p.layout.tiles.len() + p.interior.as_ref().map_or(0, |l| l.tiles.len());
                    let mut entries = c
                        .others()
                        .chain([(c.active.as_str(), bins)])
                        .collect::<Vec<_>>();
                    entries.sort_by_key(|(n, _)| n.to_lowercase());
                    for (name, n) in entries {
                        if ui
                            .selectable_label(name == c.active, format!("{name}  ·  {n} bins"))
                            .clicked()
                            && name != c.active
                        {
                            action = Some((Action::Switch, name.to_owned()));
                        }
                    }
                })
                .response
                .labelled_by(caption)
                .on_hover_text(&c.active);
            ui.menu_button("Manage", |ui| {
                self.csv_menu(ui, plan, interior);
                ui.separator();
                for (kind, title) in [
                    (Action::New, "New drawer…"),
                    (Action::Duplicate, "Duplicate drawer…"),
                    (Action::Rename, "Rename drawer…"),
                    (Action::Delete, "Delete drawer…"),
                ] {
                    if ui
                        .add_enabled(count > 1 || kind != Action::Delete, Button::new(title))
                        .clicked()
                    {
                        self.edit = Some((
                            kind,
                            if kind == Action::Rename {
                                c.active.clone()
                            } else {
                                String::new()
                            },
                        ));
                        self.error = None;
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text("Manage drawers");
        });
        if let Some((kind, name)) = &mut self.edit {
            let caption = (*kind != Action::Delete).then(|| ui.small("Drawer name").id);
            let mut cancel = false;
            ui.horizontal(|ui| {
                let verb = match kind {
                    Action::New => "Create",
                    Action::Duplicate => "Duplicate",
                    Action::Rename => "Rename",
                    _ => "Delete",
                };
                let enter = if *kind == Action::Delete {
                    ui.label("Delete this drawer?");
                    false
                } else {
                    let r = ui.add(
                        egui::TextEdit::singleline(name)
                            .hint_text("Drawer name")
                            .char_limit(80)
                            .desired_width((ui.available_width() - 151.).max(70.)),
                    );
                    let r = r.labelled_by(caption.unwrap());
                    r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
                };
                if ui.button(verb).clicked() || enter {
                    action = Some((*kind, name.clone()))
                }
                cancel = ui.button("Cancel").clicked();
            });
            if cancel {
                *self = Self::default();
            }
        }
        if let Some((kind, name)) = action {
            match h.drawer(kind, &name) {
                Ok(()) => {
                    *self = Self::default();
                    return true;
                }
                Err(e) => self.error = Some(e),
            }
        }
        if let Some(e) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        false
    }
}

#[test]
fn drawer_menu() {
    use egui_kittest::{Harness, kittest::Queryable};
    let mut h = Harness::new_ui_state(
        |ui, state: &mut (Panel, History, Layout)| {
            state.0.show(ui, &mut state.1, &mut state.2, false);
        },
        (Panel::default(), History::default(), Layout::default()),
    );
    h.run();
    h.get_by_label("Manage").click();
    h.run();
    h.get_by_label("New drawer…").click();
    h.run();
    h.get_by_label("Drawer name").click();
    h.run();
    h.get_by_label("Drawer name").type_text("Bolts");
    h.run();
    h.get_by_label("Create").click();
    h.run();
    assert_eq!(h.state().1.project().cabinet.active, "Bolts");
}
