//! Pocket editing in bin coordinates. A drag draws a draft and commits once on release.
use super::{Pocket, ui as controls};
use crate::bin::Bin;
use eframe::egui::{self, Color32, Pos2, Stroke, Ui, Vec2};
use std::sync::Arc;
use workbox_cad_ui::{SolidView, SurfaceHit};

#[derive(Clone, Copy, Default)]
pub(crate) struct Placement {
    pub center: [f64; 3],
    pub turned: bool,
}
impl Placement {
    fn world(self, [x, y]: [f64; 2], z: f64) -> [f64; 3] {
        let [x, y] = if self.turned { [y, -x] } else { [x, y] };
        [self.center[0] + x, self.center[1] + y, self.center[2] + z]
    }
    fn local(self, view: &SolidView, pos: Pos2, z: f64) -> Option<[f64; 2]> {
        let [x, y] = view.point_on_plane(pos, z + self.center[2])?;
        let (x, y) = (x - self.center[0], y - self.center[1]);
        Some(if self.turned { [-y, x] } else { [x, y] })
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Axis {
    Plane,
    X,
    Y,
    Depth,
}
#[derive(Clone, Copy)]
struct Drag {
    start: Pos2,
    axis: Axis,
    revision: u64,
    frame: u64,
    index: usize,
}
#[derive(Default, Clone)]
struct State {
    selected: usize,
    drag: Option<Drag>,
    controls: Option<egui::Id>,
}
const INK: Color32 = Color32::from_rgb(13, 33, 41);
const MINT: Color32 = Color32::from_rgb(127, 255, 216);
const BLUE: Color32 = Color32::from_rgb(112, 196, 255);

fn contains(p: &Pocket, [x, y]: [f64; 2]) -> bool {
    let path = p.cut().points;
    let mut odd = false;
    let mut a = path[path.len() - 1];
    for b in path {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let t = (((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
        if (x - a[0] - t * dx).hypot(y - a[1] - t * dy) <= p.clearance + 1e-7 {
            return true;
        }
        if (a[1] > y) != (b[1] > y) && x < a[0] + dx * (y - a[1]) / dy {
            odd = !odd;
        }
        a = b;
    }
    odd
}

struct Handles {
    center: Pos2,
    ends: [(Axis, Pos2, Color32, &'static str); 3],
    depth_scale: f32,
}
impl Handles {
    fn new(view: &SolidView, place: Placement, p: &Pocket, z: f64) -> Option<Self> {
        let project = |x, y| view.project_point(place.world([x, y], z));
        let center = project(p.x, p.y)?;
        let x = project(p.x + 1., p.y)? - center;
        let y = project(p.x, p.y + 1.)? - center;
        if x.rot90().dot(y).abs() < 0.03 * x.length() * y.length() || x.x * y.y - x.y * y.x >= 0. {
            return None;
        }
        // Keep the depth handle usable even directly overhead.
        let mut depth = Vec2::UP;
        for dir in [
            Vec2::UP,
            Vec2::DOWN,
            egui::vec2(-0.707, -0.707),
            egui::vec2(0.707, -0.707),
        ] {
            depth = dir;
            if [x, y].iter().all(|v| v.normalized().dot(dir) < 0.85) {
                break;
            }
        }
        Some(Self {
            center,
            ends: [
                (
                    Axis::X,
                    center + x.normalized() * 52.,
                    Color32::from_rgb(255, 142, 124),
                    "X",
                ),
                (Axis::Y, center + y.normalized() * 52., MINT, "Y"),
                (Axis::Depth, center + depth * 66., BLUE, "Z"),
            ],
            depth_scale: x.length().max(y.length()).clamp(3., 20.),
        })
    }
    fn hit(&self, pos: Pos2) -> Option<Axis> {
        for (axis, end, _, _) in self.ends {
            if end.distance(pos) < 12. {
                return Some(axis);
            }
        }
        (self.center.distance(pos) < 9.).then_some(Axis::Plane)
    }
    fn paint(&self, paint: &egui::Painter, hot: Option<Axis>) {
        for (axis, end, c, name) in self.ends {
            let active = hot == Some(axis);
            let color = if active { Color32::WHITE } else { c };
            paint.line_segment([self.center, end], Stroke::new(4., INK));
            paint.line_segment([self.center, end], Stroke::new(2., color));
            paint.circle(
                end,
                if active { 11. } else { 9. },
                color,
                Stroke::new(1.5, INK),
            );
            paint.text(
                end,
                egui::Align2::CENTER_CENTER,
                name,
                egui::FontId::proportional(12.),
                INK,
            );
        }
        paint.circle(self.center, 6., Color32::WHITE, Stroke::new(2., INK));
    }
}
fn translated(p: &Pocket, delta: [f64; 2], space: [f64; 3]) -> Pocket {
    let mut next = p.clone();
    let path = p.cut().points;
    let [x, y] = [0, 1].map(|i| {
        let limit = space[i] / 2. - p.clearance;
        let min = path.iter().map(|v| v[i]).fold(f64::INFINITY, f64::min);
        let max = path.iter().map(|v| v[i]).fold(f64::NEG_INFINITY, f64::max);
        let start = [p.x, p.y][i];
        if delta[i] == 0. {
            return start;
        }
        let target = ((start + delta[i]) * 10.).round() / 10.;
        start + (target - start).clamp((-limit - min).min(0.), (limit - max).max(0.))
    });
    next.x = x;
    next.y = y;
    next
}
fn draw_outline(
    paint: &egui::Painter,
    view: &SolidView,
    place: Placement,
    p: &Pocket,
    z: f64,
    active: bool,
) {
    let points = p.cut().points;
    let contours = if p.clearance > 0. {
        manifold3d::CrossSection::from_polygons(&[points])
            .offset(p.clearance, manifold3d::JoinType::Round, 2., 32)
            .to_polygons()
    } else {
        vec![points]
    };
    for points in contours {
        let ring = |height| {
            points
                .iter()
                .filter_map(|&point| view.project_point(place.world(point, height)))
                .collect::<Vec<_>>()
        };
        let rim = ring(z);
        if rim.len() != points.len() {
            return;
        }
        if active {
            let floor = ring(z - p.depth);
            for (&a, &b) in rim.iter().zip(&floor).step_by((rim.len() / 6).max(1)) {
                paint.line_segment([a, b], Stroke::new(1., BLUE));
            }
            if floor.len() == rim.len() {
                paint.add(egui::Shape::closed_line(floor, Stroke::new(1.6, BLUE)));
            }
        }
        paint.add(egui::Shape::closed_line(rim.clone(), Stroke::new(4., INK)));
        paint.add(egui::Shape::closed_line(
            rim,
            Stroke::new(2., if active { MINT } else { Color32::WHITE }),
        ));
    }
}

pub(crate) fn show(
    ui: &mut Ui,
    view: &mut SolidView,
    bin: &mut Bin,
    place: Placement,
    revision: u64,
    draw: impl FnOnce(&mut Ui, &mut SolidView) -> Option<SurfaceHit>,
) -> (Option<SurfaceHit>, bool) {
    let Some(tools) = bin.tools.as_ref().filter(|t| !t.pockets.is_empty()) else {
        return (draw(ui, view), false);
    };
    let z = bin
        .hf
        .map_or(f64::from(bin.height) * 7. - 0.01, |h| h.height);
    let size = bin.tool_space();
    let key = ui.scope_id().with((
        "pocket-gizmo",
        place.center.map(f64::to_bits),
        bin.hf.is_some(),
    ));
    let mut state = ui.data(|d| d.get_temp::<State>(key)).unwrap_or_default();
    if let Some((id, index, pending)) = controls::controls(ui) {
        if pending {
            ui.data_mut(|d| d.remove::<State>(key));
            return (draw(ui, view), false);
        }
        state.controls = Some(id);
        state.selected = index;
    }
    state.selected = state.selected.min(tools.pockets.len() - 1);
    let frame = ui.ctx().cumulative_frame_nr();
    let (pointer, pressed, down, released, cancel, alt) = ui.input(|i| {
        (
            i.pointer.interact_pos(),
            i.pointer.primary_pressed(),
            i.pointer.primary_down(),
            i.pointer.primary_released(),
            !i.focused || i.key_pressed(egui::Key::Escape),
            i.modifiers.alt,
        )
    });
    if cancel
        || state.drag.is_some_and(|d| {
            d.revision != revision || d.frame + 1 < frame || d.index != state.selected
        })
    {
        state.drag = None;
    }
    let rect = ui.available_rect_before_wrap();
    let handles = |v: &SolidView, i: usize| Handles::new(v, place, &tools.pockets[i], z);
    let hover = pointer
        .filter(|p| !alt && rect.contains(*p) && ui.rect_contains_pointer(rect))
        .and_then(|pos| {
            let h = handles(view, state.selected)?;
            if let Some(axis) = h.hit(pos) {
                return Some((state.selected, axis));
            }
            let pt = place.local(view, pos, z)?;
            tools
                .pockets
                .iter()
                .rposition(|p| contains(p, pt))
                .map(|i| (i, Axis::Plane))
        });
    if state.drag.is_some() || (hover.is_some() && (pressed || released)) {
        view.reserve_primary();
    }
    let hit = draw(ui, view);
    if !cancel
        && view.primary_pressed()
        && let Some((index, axis)) = hover
        && let Some(start) = pointer
    {
        state.selected = index;
        if let Some(id) = state.controls {
            controls::select(ui, id, index);
        }
        state.drag = Some(Drag {
            start,
            axis,
            revision,
            frame,
            index,
        });
        ui.ctx().request_repaint();
    }
    let index = state.selected;
    let original = &tools.pockets[index];
    let mut next = original.clone();
    let mut commit = false;
    let active = state.drag.map(|d| d.axis);
    if let Some(d) = &mut state.drag {
        d.frame = frame;
        if let Some(pos) = pointer
            && pos.distance(d.start) > 2.
        {
            if d.axis == Axis::Depth {
                if let Some(h) = handles(view, index) {
                    let dir = (h.ends[2].1 - h.center).normalized();
                    let mm = original.depth - f64::from((pos - d.start).dot(dir) / h.depth_scale);
                    next.depth = ((mm * 10.).round() / 10.).clamp(0.1, size[2]);
                }
            } else if let (Some(a), Some(b)) =
                (place.local(view, d.start, z), place.local(view, pos, z))
            {
                let delta = [
                    if d.axis == Axis::Y { 0. } else { b[0] - a[0] },
                    if d.axis == Axis::X { 0. } else { b[1] - a[1] },
                ];
                next = translated(original, delta, size);
            }
            commit = released && next != *original && next.validate(size).is_ok();
        }
        if !down || released {
            state.drag = None;
        }
    }
    let paint = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    if let Some(h) = Handles::new(view, place, &next, z) {
        let hot = active.or(hover.filter(|(i, _)| *i == index).map(|(_, axis)| axis));
        if let Some((other, _)) = hover
            && other != index
            && active.is_none()
        {
            draw_outline(&paint, view, place, &tools.pockets[other], z, false);
        }
        draw_outline(&paint, view, place, &next, z, active.is_some());
        h.paint(&paint, hot);
        if let Some(axis) = active.or(hover.map(|(_, a)| a)) {
            ui.ctx().set_cursor_icon(if axis == Axis::Depth {
                egui::CursorIcon::ResizeVertical
            } else {
                egui::CursorIcon::Move
            });
        }
        if active.is_some() || hover.is_some() {
            let text = format!(
                "X {:.1}   Y {:.1}   Depth {:.1} mm",
                next.x, next.y, next.depth
            );
            let galley =
                paint.layout_no_wrap(text, egui::FontId::proportional(13.), Color32::WHITE);
            let pos = rect.left_top() + egui::vec2(14., 15.);
            paint.rect_filled(
                egui::Rect::from_min_size(pos, galley.size()).expand(6.),
                5.,
                INK,
            );
            paint.galley(pos, galley, Color32::WHITE);
        }
    }
    ui.data_mut(|d| d.insert_temp(key, state));
    if commit {
        Arc::make_mut(bin.tools.as_mut().unwrap()).pockets[index] = next;
        ui.ctx().request_repaint();
    }
    (hit, commit)
}

/// Exercise the real camera, input routing, and history in --smoke runs.
pub(crate) fn smoke(view: &SolidView, bin: &Bin, step: &mut u8, input: &mut egui::RawInput) {
    if *step >= 12 {
        return;
    }
    let p = &bin.tools.as_ref().unwrap().pockets[2];
    let z = bin.hf.map_or(27.99, |h| h.height);
    let Some(h) = Handles::new(view, Placement::default(), p, z) else {
        return;
    };
    let k = *step % 6;
    let pos = if *step < 6 {
        let [x, y] = if k < 3 { [12., -12.] } else { [15., -8.] };
        view.project_point([x, y, z]).unwrap()
    } else {
        let end = h.ends[2].1;
        end - (end - h.center).normalized() * if k < 3 { 0. } else { 3. * h.depth_scale }
    };
    input.events.push(egui::Event::PointerMoved(pos));
    if k == 2 || k == 4 {
        input.events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: k == 2,
            modifiers: egui::Modifiers::NONE,
        });
    }
    if k == 5 {
        input.events.push(egui::Event::PointerGone);
    }
    *step += 1;
}

#[test]
fn axis_drag_preserves_precise_orthogonal_position() {
    let size = [60., 50., 20.];
    let p = Pocket {
        y: 12.34,
        x: 1.23,
        ..Pocket::new(size, super::Shape::Rectangle)
    };
    assert_eq!(translated(&p, [5., 0.], size).y, p.y);
    assert_eq!(translated(&p, [0., 5.], size).x, p.x);
    assert!(translated(&p, [500., -500.], size).validate(size).is_ok());
}
