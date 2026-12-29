//! Cells are measured in the plane of the selected rim, including rotated HF sections.
use super::*;
use crate::project::Project;
use egui::{CursorIcon, Pos2};

#[derive(Clone, Copy)]
pub(super) struct Drag {
    edge: usize,
    tile: usize,
    revision: u64,
    start: egui::Pos2,
}

fn resized(t: &Tile, region: Region, edge: usize, steps: i32, step: u8) -> Tile {
    let mut next = t.clone();
    let mut span = t.span();
    let mut origin = t.start();
    let axis = edge % 2;
    let [lo, hi] = region.bounds();
    let end = origin[axis] + span[axis];
    let lower = if edge < 2 {
        i32::from(lo[axis]) - i32::from(origin[axis])
    } else {
        1 - i32::from(span[axis])
    };
    let upper = if edge < 2 {
        i32::from(span[axis]) - 1
    } else {
        i32::from(hi[axis]) - i32::from(end)
    };
    let step = i32::from(step);
    let delta = steps.clamp(lower / step, upper / step) * step;
    if edge < 2 {
        origin[axis] = (i32::from(origin[axis]) + delta) as u8;
        span[axis] = end - origin[axis];
    } else {
        span[axis] = (i32::from(span[axis]) + delta) as u8;
    }
    next.set_start(origin);
    next.bin.set_half_units(next.section.orient(span));
    next
}

fn rim(project: &Project, interior: bool, t: &Tile) -> f64 {
    let base = if interior {
        project.rugged.as_ref().map_or(0., |c| c.bin_origin_z())
    } else {
        0.
    };
    base + t
        .bin
        .hf
        .map_or(f64::from(t.bin.height) * 7. + 3.74, |hf| hf.height)
}

fn grips(plan: &Layout, r: Region, t: &Tile, z: f64) -> [[f64; 3]; 4] {
    let [w, d] = plan.area();
    let [x, y, a, b] = r.rect(t);
    let x = x - w / 2.;
    let y = d / 2. - y;
    [
        [x, y - b / 2., z],
        [x + a / 2., y, z],
        [x + a, y - b / 2., z],
        [x + a / 2., y - b, z],
    ]
}

fn cursor(direction: egui::Vec2) -> CursorIcon {
    if direction.x.abs() > direction.y.abs() * 2. {
        CursorIcon::ResizeHorizontal
    } else if direction.y.abs() > direction.x.abs() * 2. {
        CursorIcon::ResizeVertical
    } else if direction.x * direction.y > 0. {
        CursorIcon::ResizeNwSe
    } else {
        CursorIcon::ResizeNeSw
    }
}

impl Planner {
    pub(crate) fn grip_smoke(&self, p: &Project, step: u8) -> Option<Pos2> {
        if !self.ready() {
            return None;
        }
        let plan = self.plan(p);
        let t = plan.tiles.get(self.selected?)?;
        let r = plan
            .regions()
            .into_iter()
            .find(|r| r.section == t.section)?;
        let mut pos = grips(plan, r, t, rim(p, self.interior, t))[2];
        pos[0] += r.pitch[0] * f64::from(step.saturating_sub(2).min(3)) / 3.;
        self.view.project_point(pos)
    }

    pub(super) fn handles(&mut self, ui: &Ui, p: &Project, plan: &mut Layout, rev: u64) {
        let Some(i) = self
            .selected
            .filter(|&i| !self.moving && i < plan.tiles.len() && plan.tiles[i].bin.shape.is_none())
        else {
            self.resize = None;
            return;
        };
        let t = &plan.tiles[i];
        let Some(region) = plan.regions().into_iter().find(|r| r.section == t.section) else {
            return;
        };
        let z = rim(p, self.interior, t);
        let centers = grips(plan, region, t, z).map(|v| self.view.project_point(v));
        let cancelled = ui.input(|i| i.key_pressed(egui::Key::Escape) || !i.focused)
            || self
                .resize
                .is_some_and(|d| d.tile != i || d.revision != rev);
        if cancelled {
            self.resize = None;
        }
        let mint = Color32::from_rgb(134, 255, 214);
        let ink = Color32::from_rgb(14, 47, 47);
        for (edge, point) in centers.iter().enumerate() {
            let Some(pos) = *point else {
                continue;
            };
            let Some(other) = centers[(edge + 2) % 4] else {
                continue;
            };
            let dir = pos - other;
            let side = (dir.length() * 0.65).clamp(10., 22.);
            let id = ui.scope_id().with(("resize-bin", i, edge));
            let response = ui.interact(
                Rect::from_center_size(pos, egui::Vec2::splat(side)),
                id,
                Sense::click_and_drag(),
            );
            let active = self.resize.is_some_and(|d| d.edge == edge);
            if response.hovered() || active {
                ui.ctx().set_cursor_icon(cursor(dir));
            }
            if !cancelled
                && response.drag_started_by(egui::PointerButton::Primary)
                && let Some(press) = ui.input(|i| i.pointer.press_origin())
                && self.view.point_on_plane(press, z).is_some()
            {
                self.resize = Some(Drag {
                    edge,
                    tile: i,
                    revision: rev,
                    start: press,
                });
                self.placement_error = None;
            }
            let radius = if active || response.hovered() { 7. } else { 5. };
            ui.painter().circle(
                pos,
                radius,
                if active { Color32::WHITE } else { mint },
                Stroke::new(2., ink),
            );
        }
        let Some(drag) = self.resize else {
            return;
        };
        let (pos, released, down) = ui.input(|i| {
            (
                i.pointer.interact_pos(),
                i.pointer.primary_released(),
                i.pointer.primary_down(),
            )
        });
        if !down {
            self.resize = None;
        }
        let Some(pos) = pos else {
            return;
        };
        let Some(now) = self.view.point_on_plane(pos, z) else {
            return;
        };
        let axis = drag.edge % 2;
        let Some(start) = self.view.point_on_plane(drag.start, z) else {
            return;
        };
        let delta = (now[axis] - start[axis]) * if axis == 0 { 1. } else { -1. };
        let step = self.steps(plan, region.section)[axis];
        let steps = (2. * delta / (region.pitch[axis] * f64::from(step)))
            .round()
            .clamp(-50., 50.) as i32;
        let mut draft = plan.clone();
        draft.tiles[i] = resized(t, region, drag.edge, steps, step);
        let trial = &draft.tiles[i];
        let validation = draft.validate();
        let color = if validation.is_ok() {
            mint
        } else {
            Color32::from_rgb(255, 134, 100)
        };
        let [w, d] = plan.area();
        let [x, y, a, b] = region.rect(trial);
        if let Some(points) = [[x, y], [x + a, y], [x + a, y + b], [x, y + b]]
            .into_iter()
            .map(|[x, y]| self.view.project_point([x - w / 2., d / 2. - y, z]))
            .collect::<Option<Vec<_>>>()
        {
            ui.painter().add(egui::Shape::convex_polygon(
                points,
                color.gamma_multiply(0.22),
                Stroke::new(2.5, color),
            ));
        }
        let text = format!(
            "{} × {} cells{}",
            trial.bin.units()[0],
            trial.bin.units()[1],
            if validation.is_ok() {
                ""
            } else {
                " · Cannot fit"
            }
        );
        let galley = ui
            .painter()
            .layout_no_wrap(text, FontId::proportional(14.), color);
        let size = galley.size() + vec2(18., 10.);
        let clip = ui.clip_rect();
        if !clip.is_positive() {
            return;
        }
        let pad = (size * 0.5 + vec2(4., 4.)).min(clip.size().max(egui::Vec2::ZERO) * 0.49);
        let center = clip.shrink2(pad).clamp(pos - vec2(0., 30.));
        let rect = Rect::from_center_size(center, size);
        ui.painter().rect_filled(rect, 5., ink);
        ui.painter().galley(rect.min + vec2(9., 5.), galley, color);
        if released {
            match validation {
                Ok(()) => *plan = draft,
                Err(e) => self.placement_error = Some(e),
            }
            self.resize = None;
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn half_resize_locks_opposite_edge_on_both_axes() {
        let p = Layout::default();
        let r = p.regions()[0];
        let t = Tile::new(1, 1, p.new_bin(1, 1));
        for (edge, rect) in [
            (0, [63., 42., 21., 42.]),
            (1, [42., 63., 42., 21.]),
            (2, [42., 42., 63., 42.]),
            (3, [42., 42., 42., 63.]),
        ] {
            let next = resized(&t, r, edge, 1, 1);
            assert_eq!(r.rect(&next), rect);
            assert_eq!(resized(&next, r, edge, -1, 1), t);
        }
    }

    #[test]
    fn edges_preserve_opposite_side_and_rotated_pitch() {
        let p = Layout::default();
        let t = Tile::new(2, 2, p.new_bin(2, 2));
        let r = p.regions()[0];
        for (edge, delta, x, y, span) in [
            (0, -1, 1, 2, [3, 2]),
            (1, 1, 2, 3, [2, 1]),
            (2, 2, 2, 2, [4, 2]),
            (3, 8, 2, 2, [2, 5]),
        ] {
            let next = resized(&t, r, edge, delta, 2);
            assert_eq!((next.x, next.y, next.span()), (x, y, span.map(|n| n * 2)));
        }
        let p = Layout::for_case(Case::Medium);
        for r in p.regions().into_iter().skip(1) {
            let tile = Tile {
                section: r.section,
                ..Tile::new(0, 0, p.new_bin(1, 1))
            };
            let next = resized(&tile, r, 2, 1, 2);
            assert_eq!((next.bin.width, next.bin.depth), (1, 2));
        }
    }
}
