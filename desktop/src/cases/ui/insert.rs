use super::*;
use crate::labels::Label;
use workbox_cad_ui::theme::primary;

pub(super) struct Prompt {
    revision: u64,
    draft: Label,
    icon: bool,
}

impl Prompt {
    fn show(&mut self, ctx: &egui::Context) -> Option<bool> {
        let mut result = None;
        let modal = egui::Modal::new(egui::Id::unique("nameplate-prompt")).show(ctx, |ui| {
            ui.set_width(335.);
            ui.heading("Slide-in nameplate");
            let [width, height, _] = self.draft.size();
            ui.weak(format!("{width} × {height} × 2 mm"));
            ui.separator();
            ui.strong(self.draft.title());
            ui.label("Edit the lettering and material in Labels, then choose Apply to case.");
            ui.checkbox(&mut self.icon, "Include a fastener icon");
            ui.horizontal(|ui| {
                if ui.add(primary("Add label")).clicked() {
                    result = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    result = Some(false);
                }
            });
        });
        if modal.should_close() {
            Some(false)
        } else {
            result
        }
    }
}
impl Desktop {
    pub(super) fn nameplate_handoff(&mut self, ui: &mut Ui, start: bool) {
        let p = self.history.project();
        let mut open = None;
        if start {
            let design = p.rugged.clone().unwrap_or_default();
            if design.inserted().is_some() {
                open = Some(false);
            } else {
                match design.draft(&p.label_defaults, p.printer.as_ref().is_none_or(|p| p.ams)) {
                    Ok(draft) => {
                        self.case.prompt = Some(Prompt {
                            revision: self.history.revision(),
                            draft,
                            icon: false,
                        })
                    }
                    Err(e) => self.error = Some(e),
                }
            }
        }
        if let Some(prompt) = &mut self.case.prompt {
            if prompt.revision != self.history.revision() {
                self.case.prompt = None;
            } else if let Some(add) = prompt.show(ui.ctx()) {
                if add {
                    open = Some(prompt.icon);
                }
                self.case.prompt = None;
            }
        }
        if let Some(icon) = open {
            match self.history.design_nameplate(icon) {
                Ok(index) => {
                    self.labels.select_insert(index);
                    self.tab = crate::Tab::Labels;
                    self.error = None;
                    ui.ctx().request_repaint();
                }
                Err(e) => self.error = Some(e),
            }
        }
    }
}
impl Workbench {
    pub(crate) fn applied(&mut self) {
        self.reset();
        self.part = Part::Closed;
    }
    pub(crate) fn inspect_insert(&mut self) {
        self.part = Part::Label;
    }
    pub(super) fn nameplate_controls(
        &mut self,
        ui: &mut Ui,
        d: &mut Design,
        defaults: &crate::labels::Defaults,
        ams: bool,
    ) -> bool {
        if !d.label() {
            return false;
        }
        if let Some(label) = d.insert.as_deref_mut() {
            let [x, y, _] = label.size();
            ui.strong(format!("Applied · {}", label.title()));
            ui.weak(format!(
                "{x} × {y} mm · {}",
                if label.flush() {
                    "Multicolor (flush)"
                } else {
                    "Single material"
                }
            ));
            label.case_markings(ui);
            let mut edit = false;
            ui.horizontal_wrapped(|ui| {
                edit = ui.button("Edit in Labels").clicked();
                if ui.button("Inspect").clicked() {
                    self.inspect_insert();
                }
                if ui
                    .button("Remove")
                    .on_hover_text("Restore the original lettering without changing saved labels.")
                    .clicked()
                {
                    d.insert = None;
                    self.detached = false;
                }
            });
            edit
        } else {
            if self.detached {
                ui.weak(
                    "Case changed. Choose symbols again or apply a matching nameplate from Labels.",
                );
            }
            match Label::choose_symbols(ui, || d.draft(defaults, ams)) {
                Ok(Some(label)) => {
                    d.insert = Some(Box::new(label));
                    self.detached = false;
                }
                Ok(None) => {}
                Err(e) => self.notice = Some(e),
            }
            ui.button("Design in Labels").clicked()
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};
    #[test]
    fn inline_symbols_fit_the_holder_and_keep_the_same_insert() {
        let mut h = Harness::new_ui_state(
            |ui, (w, d): &mut (Workbench, Design)| {
                w.nameplate_controls(ui, d, &Default::default(), false);
            },
            (Workbench::default(), Design::default()),
        );
        h.run();
        assert!(h.state().1.inserted().is_none());
        h.get_by_label("Fastener symbol").click();
        h.run();
        let first = h.state().1.inserted().unwrap().clone();
        assert!(!first.flush());
        assert_eq!(first.title(), "Tool kit");
        h.get_by_label("Flange").click();
        h.run();
        let design = &h.state().1;
        let label = design.inserted().unwrap();
        assert_eq!(label.id, first.id);
        let data = serde_json::to_value(label).unwrap();
        assert_eq!(data["fastener"]["show"], true);
        assert_eq!(data["fastener"]["flange"], true);
        design.verify_insert().unwrap();
        h.get_by_label("Remove").click();
        h.run();
        assert_eq!(h.state().1, Design::default());
    }

    #[test]
    fn nameplate_prompt_and_remove() {
        let mut d = Design::default();
        let mut prompt = Prompt {
            draft: d.draft(&Default::default(), true).unwrap(),
            revision: 0,
            icon: false,
        };
        let mut add = false;
        {
            let mut h = Harness::new_ui(|ui| {
                if let Some(done) = prompt.show(ui.ctx()) {
                    add = done;
                }
            });
            h.run();
            h.get_by_label("Include a fastener icon").click();
            h.run();
            h.get_by_label("Add label").click();
            h.run();
        }
        assert!(add && prompt.icon);
        d.apply(prompt.draft.with_symbol()).unwrap();
        let mut h = Harness::new_ui_state(
            |ui, (w, d): &mut (Workbench, Design)| {
                w.nameplate_controls(ui, d, &Default::default(), true);
            },
            (Workbench::default(), d),
        );
        h.run();
        h.get_by_label("Inspect").click();
        h.run();
        assert_eq!(h.state().0.part, Part::Label);
        h.get_by_label("Remove").click();
        h.run();
        assert!(h.state().1.inserted().is_none());
        h.get_by_label("Design in Labels");
    }
}
