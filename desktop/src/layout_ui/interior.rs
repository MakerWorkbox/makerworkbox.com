use super::*;
use crate::project::Project;

impl Planner {
    pub(crate) fn interior() -> Self {
        Self {
            interior: true,
            ..Default::default()
        }
    }
    pub(super) fn plan<'a>(&self, p: &'a Project) -> &'a Layout {
        if self.interior
            && let Some(plan) = &p.interior
        {
            plan
        } else {
            &p.layout
        }
    }
    pub(crate) fn jobs(&self, p: &Project) -> Result<Vec<crate::queue::Job>, String> {
        let plan = self.plan(p);
        if self.interior {
            let case = p.rugged.as_ref().ok_or("Open the linked case first.")?;
            case.check_plan(p.interior.as_ref().ok_or("Design an interior first.")?)?;
        }
        plan.jobs(&p.jobs)
    }
    pub(crate) fn interior_preview(preview: bool) -> Self {
        Self {
            interior: true,
            ..Self::new(preview)
        }
    }
    pub(super) fn case_actions(
        &mut self,
        ui: &mut Ui,
        p: &Project,
        plan: &mut Layout,
    ) -> Result<bool, String> {
        if self.interior {
            let d = p.rugged.as_ref().ok_or("Open a case first.")?;
            let size = d.blank_plan();
            ui.strong("Case interior");
            ui.label(format!(
                "{} × {} mm  ·  {} U bins",
                size.width, size.depth, size.height
            ));
            if let Err(e) = d.check_plan(plan) {
                ui.colored_label(ui.visuals().warn_fg_color, e);
            }
            if (plan.grid() != size.grid() || plan.height > size.height)
                && ui.button("Fit interior to case").clicked()
            {
                *plan = d.fit_plan(plan)?;
                self.clear_selection();
            }
            ui.horizontal(|ui| {
                let id = ui.label("New bins (U)").id;
                ui.add(
                    DragValue::new(&mut plan.height)
                        .range(3..=size.height)
                        .clamp_existing_to_range(false),
                )
                .labelled_by(id);
            });
            ui.small("Named bins with snap holders include matching labels when you queue the case with bins.");
        } else if plan.case.is_none() {
            let pending = plan.half_edges.contains(&true)
                || self
                    .dimensions
                    .is_some_and(|dims| dims != (plan.width, plan.depth, plan.height));
            let button = ui
                .add_enabled(!pending, Button::new("Build a case around this grid"))
                .on_disabled_hover_text(if plan.half_edges.contains(&true) {
                    "Turn off half cells before building a case."
                } else {
                    "Apply your size changes first."
                });
            if button.clicked() {
                if p.interior.as_ref().is_some_and(|old| !old.tiles.is_empty()) {
                    self.confirm_replace = true;
                } else {
                    return Ok(true);
                }
            }
            if self.confirm_replace {
                ui.label("Replace the existing case interior with a copy of this grid?");
                let mut replace = false;
                ui.horizontal(|ui| {
                    replace = ui
                        .add_enabled(!pending, Button::new("Replace interior"))
                        .clicked();
                    if ui.button("Cancel").clicked() || replace {
                        self.confirm_replace = false;
                    }
                });
                return Ok(replace);
            }
        }
        Ok(false)
    }
}
#[test]
fn case_interior_controls_edit_and_resize_without_losing_bins() {
    use egui_kittest::{Harness, kittest::Queryable};
    let d = crate::cases::Design::default();
    let p = Project {
        rugged: Some(d.clone()),
        ..Default::default()
    };
    let mut grid = d.blank_plan();
    grid.width += 42.;
    let mut h = Harness::new_ui_state(
        |ui, (planner, plan): &mut (Planner, Layout)| {
            planner.case_actions(ui, &p, plan).unwrap();
            planner.setup(ui, plan, Bin::default()).unwrap();
            planner.edit(ui, plan).unwrap();
        },
        (Planner::interior(), grid),
    );
    h.run();
    h.get_by_label("Add 1 × 1").click();
    h.run();
    h.get_by_label("Snap label holder").click();
    h.run();
    h.get_by_label("Fit interior to case").click();
    h.run();
    let plan = &h.state().1;
    assert_eq!(plan.grid(), [6, 5]);
    assert_eq!(plan.tiles.len(), 1);
    assert_eq!(plan.tiles[0].bin.finish.label, crate::bin::Label::Snap);
}
