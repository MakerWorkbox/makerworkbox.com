use super::*;
use crate::{
    hf::shape::{self, Cell},
    layout::{Layout as Plan, Section},
};
#[test]
fn hf_rectangle_uses_real_sections() {
    use egui_kittest::{Harness, kittest::Queryable};
    let mut h = Harness::new_ui_state(rectangle, Case::Legacy.bin());
    assert!(h.query_by_label("Main · 1 × 5").is_none());
    h.get_by_label("Main · 10 × 4").click();
    h.run();
    assert_eq!(h.state().units(), [10., 4.]);
    h.get_by_label("Front right · 1 × 2").click();
    h.run();
    assert_eq!(h.state().units(), [1., 2.]);
}

fn caption(c: &Cell) -> String {
    let [w, d] = c.section.orient([c.x + 1, c.y + 1]);
    let location = match c.section {
        Section::Main => "Main",
        Section::Left => "Front left",
        Section::Right => "Front right",
    };
    format!("{location} · {w} × {d}")
}

pub(super) fn rectangle(ui: &mut Ui, b: &mut Bin) {
    let case = b.hf.unwrap().case;
    let id = ui.scope_id().with(("section", case as u8));
    let mut section = ui.data(|d| d.get_temp::<Section>(id)).unwrap_or_default();
    if b.width > 2 || b.depth > 2 {
        section = Section::Main;
    }
    let [w, d] = section.orient([b.width, b.depth]);
    let mask = shape::cells(case, u64::MAX)
        .iter()
        .filter(|c| c.section == section && c.x < w && c.y < d)
        .fold(0, |m, c| m | c.bit);
    if let Some(c) = grid(ui, case, mask, 0, Some((section, b.half[1]))) {
        [b.width, b.depth] = c.section.orient([c.x + 1, c.y + 1]);
        b.half = [false; 2];
        ui.data_mut(|d| d.insert_temp(id, c.section));
    }
}

fn grid(
    ui: &mut Ui,
    case: Case,
    mask: u64,
    blocked: u64,
    rectangle: Option<(Section, bool)>,
) -> Option<Cell> {
    let plan = Plan::for_case(case);
    let [w, h] = plan.area();
    let width = ui.available_width();
    let scale = width / w as f32;
    let (area, _) = ui.allocate_exact_size(vec2(width, h as f32 * scale), Sense::hover());
    let point = |x: f64, y: f64| area.min + vec2(x as f32, y as f32) * scale;
    let bounds = |c: &Cell| {
        let [x, y, a, b] = c.rect;
        egui::Rect::from_min_max(point(x, y), point(x + a, y + b))
    };
    let cells = shape::cells(case, u64::MAX);
    let hover = ui
        .input(|i| i.pointer.hover_pos())
        .filter(|_| ui.rect_contains_pointer(area))
        .and_then(|p| cells.iter().find(|c| bounds(c).contains(p)));
    let mut clicked = None;
    for c in &cells {
        let r = bounds(c);
        let enabled = blocked & c.bit == 0;
        let response = ui.interact(
            r,
            ui.scope_id().with(("hf", c.bit)),
            if enabled {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        let selected = mask & c.bit != 0;
        let active = match (rectangle, hover) {
            (Some(_), Some(h)) => c.section == h.section && c.x <= h.x && c.y <= h.y,
            _ => selected,
        };
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                if rectangle.is_some() {
                    egui::Role::RadioButton
                } else {
                    egui::Role::CheckBox
                },
                enabled,
                selected,
                caption(c),
            )
        });
        if enabled && response.clicked() {
            clicked = Some(*c);
        }
        let style = ui.visuals().widgets.inactive;
        let mut tile = r.shrink(1.5);
        ui.painter()
            .rect(tile, 4, style.bg_fill, style.bg_stroke, StrokeKind::Inside);
        if active {
            if let Some((section, true)) = rectangle
                && hover.is_none()
            {
                let next = if section == Section::Main {
                    shape::bit(section, c.x, c.y + 1)
                } else {
                    shape::bit(section, c.x + 1, c.y)
                };
                if mask & next == 0 {
                    if section == Section::Main {
                        tile.max.y = tile.center().y;
                    } else {
                        tile.max.x = tile.center().x;
                    }
                }
            }
            ui.painter().rect(
                tile,
                4,
                accent(ui).gamma_multiply(0.38),
                egui::Stroke::new(1., accent(ui)),
                StrokeKind::Inside,
            );
        }
        if !enabled {
            ui.painter()
                .line_segment([tile.left_bottom(), tile.right_top()], style.bg_stroke);
        }
        if enabled && (response.hovered() || response.has_focus()) {
            ui.painter().rect_stroke(
                tile,
                4,
                egui::Stroke::new(2., accent(ui)),
                StrokeKind::Inside,
            );
        }
    }
    ui.painter().text(
        point(w / 2., (h + plan.regions()[0].size()[1]) / 2.),
        egui::Align2::CENTER_CENTER,
        "Handle",
        egui::FontId::proportional(12.),
        ui.visuals().weak_text_color(),
    );
    if rectangle.is_some() {
        ui.small(hover.map_or_else(|| "Select the opposite corner".to_owned(), caption));
    }
    clicked
}

pub(crate) fn editor(ui: &mut Ui, case: Case, original: Option<u64>, blocked: u64) -> Option<u64> {
    let id = ui.scope_id().with(("shape", case as u8, original, blocked));
    let mut draft = ui.data(|d| d.get_temp::<u64>(id));
    let result = draw(ui, case, original, blocked, &mut draft);
    ui.data_mut(|d| {
        if let Some(mask) = draft {
            d.insert_temp(id, mask);
        } else {
            d.remove::<u64>(id)
        }
    });
    result
}

pub(crate) fn draw(
    ui: &mut Ui,
    case: Case,
    original: Option<u64>,
    blocked: u64,
    draft: &mut Option<u64>,
) -> Option<u64> {
    let Some(mut mask) = *draft else {
        if ui
            .button(if original.is_some() {
                "Edit footprint"
            } else {
                "Draw custom bin"
            })
            .clicked()
        {
            *draft = Some(original.unwrap_or(0));
            ui.ctx().request_repaint();
        }
        return None;
    };
    ui.small("Click cells to add or remove them. Join adjacent cells for one open bin.");
    if let Some(c) = grid(ui, case, mask, blocked, None) {
        mask ^= c.bit;
        ui.ctx().request_repaint();
    }
    let check = shape::tile(case, mask).bin.validate();
    if let Err(e) = &check {
        ui.small(e);
    } else {
        ui.small(format!(
            "{} cells · One open compartment",
            mask.count_ones()
        ));
    }
    let mut result = None;
    let mut close = false;
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                check.is_ok(),
                egui::Button::new(if original.is_some() {
                    "Apply footprint"
                } else {
                    "Create bin"
                }),
            )
            .clicked()
        {
            result = Some(mask);
            close = true;
        }
        if ui.button("Clear").clicked() {
            mask = 0;
            ui.ctx().request_repaint();
        }
        close |= ui.button("Cancel").clicked();
    });
    *draft = (!close).then_some(mask);
    if close {
        ui.ctx().request_repaint();
    }
    result
}
