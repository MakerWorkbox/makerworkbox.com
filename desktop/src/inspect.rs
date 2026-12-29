//! Bin inspection stays local to the viewport. The print mesh and project are unchanged.
mod print;
mod regions;

use crate::{Desktop, bin::Bin, shell, tools};
use eframe::egui::{self, Ui};
pub(crate) use print::{Metrics, Print};
use regions::Regions;
pub(crate) use regions::Target;
use scad_engine::Geometry;
use workbox_cad_ui::{Axis, FaceMark, Section, SolidView};

#[derive(Default)]
pub(crate) struct Inspect {
    pub(crate) print: Print,
    cached: Option<(u64, Metrics)>,
    measure: bool,
    cut: bool,
    section: Section,
    selected: Option<Target>,
    jump: bool,
}

impl Inspect {
    pub(crate) fn selection(&mut self, revision: u64) -> Option<(Target, bool)> {
        self.cached.filter(|(id, _)| *id == revision)?;
        Some((self.selected?, std::mem::take(&mut self.jump)))
    }

    fn toolbar(&mut self, ui: &mut Ui, view: &mut SolidView, tools: bool) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            if ui.available_width() < 620. {
                ui.spacing_mut().button_padding.x = 5.;
            }
            ui.selectable_value(&mut self.measure, false, "Edit")
                .on_hover_text("Select a feature to open its controls");
            ui.selectable_value(&mut self.measure, true, "Measure")
                .on_hover_text("Click two points to measure their distance. Press Esc to clear.");
            ui.separator();
            ui.toggle_value(&mut self.cut, "Cutaway")
                .on_hover_text("Look inside without changing the print");
            if self.cut {
                let s = &mut self.section;
                let names = [(Axis::X, "Side"), (Axis::Y, "Front"), (Axis::Z, "Top")];
                egui::ComboBox::from_label("Plane")
                    .width(80.)
                    .selected_text(names[s.axis as usize].1)
                    .show_ui(ui, |ui| {
                        for (axis, name) in names {
                            if ui.selectable_value(&mut s.axis, axis, name).changed() {
                                s.flip = axis == Axis::Y;
                            }
                        }
                    });
                let width = (ui.available_width() - 380.).clamp(65., 190.);
                workbox_cad_ui::theme::range_slider(ui, &mut s.position, 0.0..=1., 0.005, width)
                    .on_hover_text("Move the cutting plane");
                if ui
                    .button("Flip")
                    .on_hover_text("Show the other side")
                    .clicked()
                {
                    s.flip ^= true;
                }
                if let Some(at) = view.section(Some(*s))
                    && ui.available_width() >= 175.
                {
                    ui.monospace(format!("{at:.2} mm"));
                }
            } else {
                view.section(None);
                if ui.available_width() > 400. {
                    ui.small(if self.measure {
                        "Click two points · Esc to clear"
                    } else if tools {
                        "Drag a pocket to move it"
                    } else if let Some(target) = self.selected {
                        target.title()
                    } else {
                        "Click a feature to edit"
                    });
                }
            }
            if let Some((_, metrics)) = self.cached {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.print.button(ui, metrics);
                });
            }
        });
    }
}

impl Desktop {
    pub(crate) fn bin_view(&mut self, ui: &mut Ui, bin: &mut Bin) {
        let revision = self.history.revision();
        let inspect = &mut self.inspect;
        let mesh = match self.solid.as_deref() {
            Some(Geometry::Solid(mesh)) if self.requested == Some(revision) => Some(mesh),
            _ => None,
        };
        if inspect.cached.map(|(id, _)| id) != mesh.map(|_| revision) {
            inspect.cached = mesh.map(|m| (revision, Metrics::from(m)));
            inspect.selected = None;
            inspect.jump = false;
            let _ = self.view.mark_faces([]);
        }
        // The strip occupies the same space during rebuilds and while slicing.
        inspect.toolbar(ui, &mut self.view, bin.tools.is_some());
        let Some(mesh) = mesh else {
            shell::model_preview(ui, &mut self.editor, &mut self.view, self.error.is_some());
            return;
        };
        if inspect.selected.is_some()
            && (inspect.measure || ui.input(|i| i.key_pressed(egui::Key::Escape)))
        {
            inspect.selected = None;
            let _ = self.view.mark_faces([]);
        }
        if inspect.measure {
            self.editor.show_model_view(ui, &mut self.view);
        } else if bin.tools.is_some() && inspect.cut {
            // Clipped faces are not safe handles for moving tool pockets.
            let _ = self.editor.pick_model_view(ui, &mut self.view);
        } else if bin.tools.is_some() {
            let (_, changed) = tools::gizmo::show(
                ui,
                &mut self.view,
                bin,
                Default::default(),
                revision,
                |ui, v| {
                    self.editor.show_model_view(ui, v);
                    None
                },
            );
            if changed {
                self.error = self.history.edit(revision, bin.clone()).err();
            }
        } else if let Some(hit) = self.editor.pick_model_view(ui, &mut self.view)
            && let Some(regions) = Regions::new(bin, mesh)
        {
            let target = regions.at(hit.point);
            let faces = regions.faces(mesh, target);
            if let Err(e) = self.view.mark_faces([FaceMark {
                faces: &faces,
                color: [33, 175, 155],
                selected: false,
            }]) {
                self.error = Some(e.into());
            }
            inspect.selected = Some(target);
            inspect.jump = true;
            self.source.show_controls();
            if !cfg!(feature = "customizer") {
                let key = egui::Id::unique("compact-workspace").with("settings");
                ui.data_mut(|d| d.insert_temp(key, 0usize));
            }
            ui.ctx().request_repaint();
        }
    }
}

#[test]
fn viewport_height_stays_fixed_across_inspection_modes() {
    use egui_kittest::{Harness, kittest::Queryable};
    let mut h = Harness::builder()
        .with_size(egui::vec2(530., 360.))
        .with_context_setup(crate::shell::fonts)
        .build_ui_state(
            |ui, (inspect, y): &mut (Inspect, f32)| {
                inspect.toolbar(ui, &mut SolidView::default(), false);
                *y = ui.next_widget_position().y;
            },
            (Inspect::default(), 0.),
        );
    h.run();
    let y = h.state().1;
    h.state_mut().0.cached = Some((0, Metrics::from(&scad_engine::Mesh::new(vec![], vec![]))));
    for label in ["Measure", "Cutaway", "Flip", "Edit", "Cutaway"] {
        h.get_by_label(label).click();
        h.run();
        assert_eq!(h.state().1, y);
    }
}

#[test]
fn sidebar_jump_is_single_use_and_revision_bound() {
    let mut inspect = Inspect {
        cached: Some((1, Metrics::from(&scad_engine::Mesh::new(vec![], vec![])))),
        selected: Some(Target::Interior),
        jump: true,
        ..Default::default()
    };
    assert_eq!(inspect.selection(1), Some((Target::Interior, true)));
    assert_eq!(inspect.selection(1), Some((Target::Interior, false)));
    assert_eq!(inspect.selection(2), None);
}
