use super::*;
use crate::{
    bin::{Label, Placement},
    hf::Distribution,
};

/// Normalized bin coordinates, back left first. Handle bins rotate clockwise.
fn project(bounds: Rect, section: Section, [x, y, w, d]: [f32; 4]) -> Rect {
    let [x, y, w, d] = if section == Section::Main {
        [x, y, w, d]
    } else {
        [1. - y - d, x, d, w]
    };
    Rect::from_min_size(
        bounds.min + vec2(x * bounds.width(), y * bounds.height()),
        vec2(w * bounds.width(), d * bounds.height()),
    )
}

pub(super) fn draw(
    ui: &Ui,
    paint: &egui::Painter,
    t: &Tile,
    r: Rect,
    color: Color32,
    selected: bool,
) {
    if r.width().min(r.height()) < 3. {
        return;
    }
    let b = &t.bin;
    let [w, d] = b.units();
    let f = b.finish;
    let inner = r.shrink((r.width().min(r.height()) * 0.06).clamp(1., 4.));
    let panel = ui.visuals().panel_fill;
    paint.rect_filled(r, 6, panel);
    paint.rect(
        r,
        6,
        color.gamma_multiply(if selected { 0.76 } else { 0.52 }),
        Stroke::new(if selected { 2. } else { 1. }, color),
        StrokeKind::Inside,
    );
    let paint = paint.with_clip_rect(inner);
    let rect = |v| project(inner, t.section, v);
    let cols = f32::from(b.columns);
    let rows = f32::from(b.rows);
    let width = b.hf.map_or(42., |h| h.pitch_x as f32) * w as f32;
    let depth = b.hf.map_or(42., |h| h.pitch_y as f32) * d as f32;
    let scoop =
        b.hf.map_or(if b.scoop { 8. } else { 0. }, |h| h.scoop as f32);
    let front = f.front && f.label != Label::None;
    if let Some(tools) = &b.tools {
        for cut in tools.cuts() {
            let outline = cut
                .points
                .iter()
                .map(|&[x, y]| {
                    rect([0.5 + x as f32 / width, 0.5 - y as f32 / depth, 0., 0.]).center()
                })
                .collect::<Vec<_>>();
            let thickness = (2. * cut.clearance as f32 * inner.width() / width).max(1.5);
            paint.add(egui::Shape::closed_line(
                outline,
                Stroke::new(thickness, panel),
            ));
        }
    } else {
        for row in 0..b.rows {
            for col in 0..b.columns {
                let x = f32::from(col) / cols;
                let y = f32::from(row) / rows;
                let pocket = rect([x, y, 1. / cols, 1. / rows]).shrink(0.9);
                if !pocket.is_positive() {
                    continue;
                }
                paint.rect_filled(pocket, 4, panel);
                paint.rect(
                    pocket,
                    4,
                    color.gamma_multiply(0.14),
                    Stroke::new(1., color.gamma_multiply(0.55)),
                    StrokeKind::Inside,
                );
                if scoop > 0. {
                    let d = (scoop / depth).min(0.35 / rows);
                    let top = if front { y } else { y + 1. / rows - d };
                    let strip = if b.hf.is_some() && f.side.is_some() && f.label != Label::None {
                        let w = (scoop / width).min(0.35 / cols);
                        let left = if f.side == Some(crate::bin::Side::Left) {
                            x + 1. / cols - w
                        } else {
                            x
                        };
                        [left, y, w, 1. / rows]
                    } else {
                        [x, top, 1. / cols, d]
                    };
                    paint.rect_filled(rect(strip).shrink(1.), 3, color.gamma_multiply(0.30));
                }
            }
        }
    }
    if f.label != Label::None {
        use crate::bin::Wall;
        let (width, depth, along, across) = if f.side.is_some() {
            (depth, width, b.rows, b.columns)
        } else {
            (width, depth, b.columns, b.rows)
        };
        let rows = f32::from(across);
        let rect = |[x, y, w, d]: [f32; 4]| {
            rect(match f.wall() {
                Wall::Back => [x, y, w, d],
                Wall::Front => [1. - x - w, 1. - y - d, w, d],
                Wall::Left => [y, 1. - x - w, d, w],
                Wall::Right => [1. - y - d, x, d, w],
            })
        };
        let distribution = b.hf.map_or(
            if f.per_slot {
                Distribution::Columns
            } else {
                Distribution::One
            },
            |h| h.distribution,
        );
        let nx = if matches!(distribution, Distribution::Each | Distribution::Columns) {
            along
        } else {
            1
        };
        let ny = if matches!(distribution, Distribution::Each | Distribution::Rows) {
            across
        } else {
            1
        };
        let span = 1. / f32::from(nx);
        let continuous =
            b.hf.filter(|_| nx > 1 && f.placement == Placement::Fill)
                .and_then(|h| h.parameters(b.clone()).ok());
        let units =
            b.hf.map_or(f32::from(f.units), |h| f32::from(h.snap_tenths) / 10.);
        let tape =
            b.hf.and_then(|h| h.tape_width)
                .map_or(f32::from(f.tape), |v| v as f32);
        let d = (if f.label == Label::Snap {
            14.
        } else {
            tape + 4.
        } / depth)
            .min(0.75 / rows);
        let w = if f.placement == Placement::Fill {
            span
        } else if f.label == Label::Adhesive
            && let Some(h) = b.hf
        {
            (h.tape_length.unwrap_or(30.) as f32 + 2.) / width
        } else {
            units * 42. / width
        }
        .min(span);
        let offset = match f.local_placement() {
            Placement::Left => 0.,
            Placement::Right => span - w,
            _ => (span - w) / 2.,
        };
        for row in 0..ny {
            let y = f32::from(row) / rows;
            for col in 0..nx {
                if let Some(params) = &continuous {
                    if col == 0 {
                        paint.rect(
                            rect([0., y, 1., d]).shrink(1.),
                            2,
                            color,
                            Stroke::new(1., panel),
                            StrokeKind::Inside,
                        );
                    }
                    let center = params["centers"][usize::from(col)]
                        .as_f64()
                        .unwrap_or_default() as f32
                        / width
                        + 0.5;
                    let sw = params["pocketWidth"].as_f64().unwrap_or_default() as f32 / width;
                    let slot = rect([center - sw / 2., y, sw, d]).shrink(2.5);
                    if slot.is_positive() {
                        paint.rect_filled(slot, 1, panel.gamma_multiply(0.85));
                    }
                    continue;
                }
                let shelf = rect([f32::from(col) * span + offset, y, w, d]).shrink(1.);
                if !shelf.is_positive() {
                    continue;
                }
                paint.rect(shelf, 2, color, Stroke::new(1., panel), StrokeKind::Inside);
                let slot = if f.label == Label::Snap {
                    let sw = ((units * 42. - 5.7) / width).min(w);
                    rect([f32::from(col) * span + offset + (w - sw) / 2., y, sw, d]).shrink(2.5)
                } else {
                    shelf.shrink(2.)
                };
                if slot.is_positive() {
                    paint.rect_filled(slot, 1, panel.gamma_multiply(0.85));
                }
            }
        }
    }
    if inner.width() > 28. && inner.height() > 16. {
        let named = !t.name.is_empty() && inner.height() > 40.;
        let text = if named {
            format!("{}  ·  {} × {}", t.name, w, d)
        } else {
            format!("{} × {}", w, d)
        };
        let galley = paint.layout_no_wrap(
            text,
            FontId::proportional(12.),
            ui.visuals().strong_text_color(),
        );
        let galley = if galley.size().x + 8. > inner.width() {
            paint.layout_no_wrap(
                format!("{} × {}", w, d),
                FontId::proportional(11.),
                ui.visuals().strong_text_color(),
            )
        } else {
            galley
        };
        if galley.size().x > inner.width() {
            return;
        }
        let badge = Rect::from_center_size(
            if b.tools.is_some() {
                inner.center_bottom() - vec2(0., 10.)
            } else {
                inner.center()
            },
            galley.size() + vec2(8., 3.),
        );
        paint.rect_filled(badge, 4, panel.gamma_multiply(0.9));
        paint.galley(badge.min + vec2(4., 1.5), galley, ui.visuals().text_color());
    }
}

pub(super) enum Action {
    Customize,
    Delete,
}

pub(super) fn actions(ui: &Ui, r: Rect, i: usize) -> Option<Action> {
    let side = ((r.width() - 2.) / 2.)
        .min(r.height() * 0.4)
        .clamp(8., if r.width() < 60. { 16. } else { 24. });
    let mut clicked = None;
    for (index, label) in ["Customize", "Delete"].into_iter().enumerate() {
        let pos = r.right_top() + vec2(-side * (2 - index) as f32 - 2. * (1 - index) as f32, 0.);
        let button = Rect::from_min_size(pos, vec2(side, side));
        let response = ui.interact(
            button,
            ui.scope_id().with(("bin-actions", i, index)),
            Sense::click(),
        );
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        let visuals = *ui.style().interact(&response);
        let paint = ui.painter();
        paint.rect_filled(button, 4, ui.visuals().panel_fill);
        paint.rect(
            button,
            4,
            visuals.bg_fill,
            visuals.bg_stroke,
            StrokeKind::Inside,
        );
        let stroke = Stroke::new(
            1.6,
            if index == 1 {
                ui.visuals().error_fg_color
            } else {
                visuals.text_color()
            },
        );
        let point = |x, y| button.min + vec2(x, y) * side;
        let line = |a, b| paint.line_segment([a, b], stroke);
        if index == 0 {
            line(point(0.24, 0.73), point(0.68, 0.29));
            line(point(0.33, 0.8), point(0.77, 0.36));
            line(point(0.24, 0.73), point(0.33, 0.8));
            line(point(0.68, 0.29), point(0.77, 0.36));
        } else {
            paint.rect_stroke(
                Rect::from_min_max(point(0.32, 0.39), point(0.68, 0.8)),
                1,
                stroke,
                StrokeKind::Middle,
            );
            line(point(0.24, 0.27), point(0.76, 0.27));
            line(point(0.44, 0.17), point(0.56, 0.17));
        }
        if response.on_hover_text(label).clicked() {
            clicked = Some(if index == 0 {
                Action::Customize
            } else {
                Action::Delete
            });
        }
    }
    clicked
}

#[test]
fn rotated_back_shelf_is_on_the_right() {
    let r = Rect::from_min_size(egui::Pos2::ZERO, vec2(100., 200.));
    assert_eq!(
        project(r, Section::Left, [0., 0., 0.5, 0.25]),
        Rect::from_min_max(egui::pos2(75., 0.), egui::pos2(100., 100.))
    );
}
