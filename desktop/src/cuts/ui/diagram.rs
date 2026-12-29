use super::*;
use egui::{Align2, FontId, Stroke, StrokeKind, pos2, vec2};
use engine::{Layout, Rect};
impl Workbench {
    fn reveal_part(&mut self, job: &Job, part: usize, copy: usize) {
        self.section = 0;
        self.sheet_editor = false;
        self.selected = part;
        self.selected_copy = Some(copy);
        self.selected_id = Some(job.parts[part].id.clone());
        self.reveal = true;
    }

    pub(crate) fn plan_file(&self, path: &Path) -> Result<(), String> {
        let job = self.cached.as_ref().ok_or("Open a cut project.")?;
        let plan = &self.plans[self.chosen];
        let data = serde_json::json!({"version":1,"project":job,"plan":plan,"coordinates":"Millimeters from the original untrimmed lower-left corner. Trim cuts excluded. Offset is measured from the current blank edge. Kerf on positive side. Part and stock indexes start at 0. Linear layouts use unit height."});
        project::write(
            path,
            &serde_json::to_vec_pretty(&data).map_err(|e| e.to_string())?,
        )
    }
    pub(super) fn output(&mut self, ui: &mut Ui, job: &Job) {
        let p = &self.plans[self.chosen];
        let unit = job.unit();
        let linear = job.linear();
        let waste = (p.total - p.used).max(0.);
        let waste = if linear {
            format!("{} {unit}", job.dim(waste))
        } else if unit == "mm" && waste >= 100_000. {
            format!("{:.2} m²", waste / 1e6)
        } else {
            format!("{} {unit}²", job.dim(waste / job.scale()))
        };
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("{} parts", p.count()));
            ui.label(format!(
                "{} {}  ·  {} cuts  ·  {:.1}% used",
                p.layouts.len(),
                match (linear, p.layouts.len()) {
                    (true, 1) => "bar",
                    (true, _) => "bars",
                    (false, 1) => "sheet",
                    _ => "sheets",
                },
                p.cuts(),
                p.utilization()
            ));
            ui.label(format!("{waste} waste"))
                .on_hover_text("Includes reusable offcuts, trim and kerf");
        });
        if !p.unplaced.is_empty() {
            let mut counts = BTreeMap::new();
            for &i in &p.unplaced {
                *counts.entry(i).or_insert(0) += 1;
            }
            let details = counts
                .iter()
                .map(|(&i, n)| format!("{n} × {}", job.parts[i].label))
                .collect::<Vec<_>>()
                .join("\n");
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!(
                    "{} unplaced · Check stock, material, grain and kerf",
                    p.unplaced.len()
                ),
            )
            .on_hover_text(&details);
            if p.layouts.is_empty() {
                egui::ScrollArea::vertical().show(ui, |ui| ui.label(details));
                return;
            }
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            let prev = self.page;
            if ui.add_enabled(self.page > 0, Button::new("‹")).clicked() {
                self.page -= 1;
            }
            ui.strong(format!(
                "{} {} / {}",
                if linear { "Bar" } else { "Sheet" },
                self.page + 1,
                p.layouts.len()
            ));
            if ui
                .add_enabled(self.page + 1 < p.layouts.len(), Button::new("›"))
                .clicked()
            {
                self.page += 1;
            }
            if prev != self.page {
                self.step = None;
            }
            let l = &p.layouts[self.page];
            let s = &job.stock[l.stock];
            ui.label(format!(
                "{} · {} × {} × {} {unit}",
                s.material,
                job.dim(s.length),
                job.dim(s.width),
                job.dim(s.thickness)
            ))
            .on_hover_text(&s.label);
        });
        let layout = &p.layouts[self.page];
        let available = ui.available_height();
        let stock = &job.stock[layout.stock];
        let fit = ui.available_width() * (stock.width / stock.length) as f32 + 6.;
        let split = ui.scope_id().with(("sheet-split", linear));
        let ratio =
            ui.data(|d| d.get_temp::<f32>(split))
                .unwrap_or(if linear { 0.28 } else { 0.54 });
        let h = (available * ratio)
            .min(available - 185.)
            .min(if linear { 146. } else { fit.max(80.) })
            .max(48.);
        let selected = (self.section == 0).then_some(self.selected);
        let (view, mut picked, highlight) = diagram(ui, job, layout, h, selected);
        let bar = ui
            .allocate_response(
                vec2(ui.available_width(), 9.),
                egui::Sense::click_and_drag(),
            )
            .on_hover_cursor(egui::CursorIcon::ResizeVertical)
            .on_hover_text("Drag to resize. Double-click to reset.");
        if bar.double_clicked() {
            ui.data_mut(|d| d.remove::<f32>(split));
        } else if bar.dragged()
            && let Some(pos) = bar.interact_pointer_pos()
        {
            let next = ((pos.y - view.rect.top() - 10.) / available.max(1.)).clamp(0.18, 0.82);
            ui.data_mut(|d| d.insert_temp(split, next));
        }
        let center = bar.rect.center();
        ui.painter().hline(
            bar.rect.x_range(),
            center.y,
            ui.visuals().widgets.noninteractive.bg_stroke,
        );
        ui.painter().rect_filled(
            egui::Rect::from_center_size(center, vec2(40., 4.)),
            2.,
            if bar.hovered() || bar.dragged() {
                workbox_cad_ui::theme::accent(ui)
            } else {
                ui.visuals().weak_text_color()
            },
        );
        let mut preview = None;
        let id = egui::Id::unique("cut-inspection");
        let mut expanded = ui
            .ctx()
            .data(|d| d.get_temp::<bool>(id))
            .unwrap_or_default();
        if view.double_clicked() {
            expanded = true;
        }
        ui.horizontal_wrapped(|ui| {
            self.offcuts = crate::shell::tab_strip(
                ui,
                (ui.available_width() - 82.).clamp(200., 290.),
                &[
                    &format!("Cut sequence ({})", layout.cuts.len()),
                    &format!("Offcuts ({})", layout.free.len()),
                ],
                usize::from(self.offcuts),
            ) == 1;
            if self.offcuts {
                self.step = None;
            }
            if ui.button("Expand").clicked() {
                expanded = true;
            }
            if self.step.is_some() && ui.button("Show all").clicked() {
                self.step = None;
            }
        });
        if let Some(part) = selected {
            let mut copies = layout.placements.iter().filter(|p| p.part == part);
            if let Some(first) = copies.next() {
                let p = copies
                    .find(|p| Some(p.copy) == self.selected_copy)
                    .unwrap_or(first);
                let row = &job.parts[part];
                ui.label(format!(
                    "#{} · Copy {} · {} × {} {unit} · X {}{} · {}°",
                    part + 1,
                    p.copy,
                    job.dim(row.length),
                    job.dim(row.width),
                    job.dim(p.rect.x),
                    if linear {
                        String::new()
                    } else {
                        format!("  Y {}", job.dim(p.rect.y))
                    },
                    if p.rotated { 90 } else { 0 }
                ))
                .on_hover_text(&row.label);
            }
        }
        let width = (ui.available_width() - 16.).min(800.);
        if !self.offcuts {
            let trim = job.dim(job.settings.trim);
            let origin = if linear { "left" } else { "lower left" };
            let kerf = if linear { "right" } else { "right or up" };
            ui.label(format!(
                "Trim {trim} {unit} first. Measure from the original {origin}. Kerf extends {kerf}."
            ));
            if !layout.cuts.is_empty() {
                let span = if linear {
                    String::new()
                } else {
                    format!("Span ({unit})")
                };
                cut_row(
                    ui,
                    width,
                    linear,
                    [
                        "Cut",
                        "Direction",
                        &format!("Position ({unit})"),
                        &span,
                        &format!("Offset ({unit})"),
                    ],
                    None,
                );
            }
        }
        egui::ScrollArea::vertical()
            .id_salt((self.page, self.offcuts, self.chosen))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.;
                ui.spacing_mut().interact_size.y = 27.;
                if self.offcuts {
                    for (i, r) in layout.free.iter().enumerate() {
                        let w = if linear {
                            job.stock[layout.stock].width
                        } else {
                            r.h
                        };
                        ui.label(format!(
                            "{}   {} × {} {unit}    ·    at {}, {}   {}",
                            i + 1,
                            job.dim(r.w),
                            job.dim(w),
                            job.dim(r.x),
                            job.dim(r.y),
                            if layout.usable(job, *r) {
                                "Reusable"
                            } else {
                                ""
                            }
                        ));
                    }
                } else {
                    if layout.cuts.is_empty() {
                        ui.label("Exact fit after trim. No further cuts needed.");
                    }
                    for (i, c) in layout.cuts.iter().enumerate() {
                        let axis = if c.x_axis { "Vertical" } else { "Horizontal" };
                        let span = if linear {
                            String::new()
                        } else {
                            format!("{} – {}", job.dim(c.from), job.dim(c.to))
                        };
                        let selected = self.step == Some(i);
                        let row = cut_row(
                            ui,
                            width,
                            linear,
                            [
                                &format!("{:02}", i + 1),
                                axis,
                                &job.dim(c.at),
                                &span,
                                &job.dim(c.offset),
                            ],
                            Some(selected),
                        );
                        if row.clicked() {
                            self.step = (!selected).then_some(i);
                        }
                        if row.hovered() && !row.clicked() {
                            preview = Some(i);
                        }
                    }
                }
            });
        highlight(preview.or(self.step));
        if expanded {
            let modal = egui::Modal::new(id.with("sheet")).show(ui.ctx(), |ui| {
                let size = ui.ctx().content_rect().size();
                ui.set_width((size.x - 56.).max(200.));
                ui.horizontal(|ui| {
                    if ui.button("Close").clicked() {
                        ui.close();
                    }
                    ui.label(format!(
                        "{} {} · {} × {} {unit}",
                        if linear { "Bar" } else { "Sheet" },
                        self.page + 1,
                        job.dim(stock.length),
                        job.dim(stock.width)
                    ));
                });
                let (view, hit, highlight) =
                    diagram(ui, job, layout, (size.y - 102.).max(80.), selected);
                highlight(self.step);
                if hit.is_some() || view.double_clicked() {
                    picked = hit;
                    ui.close();
                }
            });
            expanded = !modal.should_close();
        }
        if let Some((part, copy)) = picked.filter(|_| !expanded) {
            self.reveal_part(job, part, copy);
            ui.data_mut(|d| {
                d.insert_temp(
                    egui::Id::unique("compact-workspace").with("cut-inputs"),
                    0usize,
                )
            });
            ui.ctx().request_repaint();
        }
        ui.ctx().data_mut(|d| d.insert_temp(id, expanded));
    }
}

#[test]
fn picking_a_copy_reveals_the_matching_part_and_follows_other_sheets() {
    let mut editor = Workbench::sheet_preview();
    editor.refresh(&SAMPLE);
    let (part, copy) = {
        let plan = &editor.plans[editor.chosen];
        let placement = &plan.layouts[1].placements[0];
        (placement.part, placement.copy)
    };
    editor.reveal_part(&SAMPLE.job, part, copy);
    assert_eq!(editor.section, 0);
    assert!(editor.reveal && !editor.sheet_editor);
    assert_eq!(
        editor.selected_id.as_ref(),
        Some(&SAMPLE.job.parts[part].id)
    );
    assert_eq!(editor.selected_copy, Some(copy));
    editor.selected = editor.plans[editor.chosen].layouts[0].placements[0].part;
    editor.step = Some(0);
    editor.follow_part();
    assert_eq!(editor.page, 0);
    assert_eq!(editor.step, None);
    assert_eq!(editor.selected_copy, None);
}

fn cut_row(
    ui: &mut Ui,
    width: f32,
    linear: bool,
    cells: [&str; 5],
    selected: Option<bool>,
) -> egui::Response {
    let header = selected.is_none();
    let height = if header { 20. } else { 28. };
    let response = if let Some(selected) = selected {
        ui.add_sized([width, height], Button::selectable(selected, ""))
    } else {
        ui.allocate_exact_size(vec2(width, height), egui::Sense::hover())
            .1
    };
    let label = || {
        cells
            .iter()
            .filter(|v| !v.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join("  ·  ")
    };
    if let Some(selected) = selected {
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, response.enabled(), selected, label())
        });
    }
    let rest = (width - 122.).max(0.);
    let columns = if linear {
        [36., 86., rest * 0.5, 0., rest * 0.5]
    } else {
        [36., 86., rest * 0.3, rest * 0.36, rest * 0.34]
    };
    let mut x = response.rect.left();
    let mut clipped = false;
    for (column, (text, w)) in cells.into_iter().zip(columns).enumerate() {
        if w <= 0. {
            continue;
        }
        let color = if header {
            workbox_cad_ui::theme::accent(ui)
        } else {
            ui.visuals().text_color()
        };
        let galley = ui.painter().layout_no_wrap(
            text.into(),
            FontId::proportional(if header { 13. } else { 14. }),
            color,
        );
        let y = response.rect.center().y - galley.size().y * 0.5;
        if galley.size().x <= w - 6. {
            let left = if column >= 2 {
                x + w - galley.size().x - 4.
            } else {
                x + 4.
            };
            ui.painter().galley(pos2(left, y), galley, color);
        } else {
            clipped = true;
            ui.painter().text(
                pos2(x + 4., response.rect.center().y),
                Align2::LEFT_CENTER,
                "…",
                FontId::proportional(14.),
                color,
            );
        }
        x += w;
    }
    if clipped {
        response.on_hover_text(label())
    } else if header {
        response.on_hover_text("Offset is measured from the current blank edge.")
    } else {
        response
    }
}

type Diagram<F> = (egui::Response, Option<(usize, usize)>, F);

fn diagram<'a>(
    ui: &mut Ui,
    job: &Job,
    l: &'a Layout,
    height: f32,
    selected: Option<usize>,
) -> Diagram<impl FnOnce(Option<usize>) + 'a> {
    let (response, painter) =
        ui.allocate_painter(vec2(ui.available_width(), height), egui::Sense::click());
    let mut bounds = response.rect.shrink(3.);
    // Keep the hidden-marker count out of the selected cut's drawing area.
    bounds.min.y += if height > 90. { 20. } else { 0. };
    bounds.min.x += if job.linear() { 10. } else { 56. };
    bounds.max.x -= 24.;
    bounds.max.y -= 20.;
    let s = &job.stock[l.stock];
    let linear = job.linear();
    let w = s.length;
    let h = if linear { 1. } else { s.width };
    let scale = (bounds.width() / w as f32).min(bounds.height() / h as f32);
    let sx = if linear {
        bounds.width() / w as f32
    } else {
        scale
    };
    let sy = if linear {
        bounds.height().min(140.)
    } else {
        scale
    };
    let board = egui::Rect::from_center_size(bounds.center(), vec2(sx * w as f32, sy * h as f32));
    let point =
        move |x: f64, y: f64| pos2(board.left() + sx * x as f32, board.bottom() - sy * y as f32);
    let rect = |r: Rect| egui::Rect::from_two_pos(point(r.x, r.y), point(r.x + r.w, r.y + r.h));
    painter.rect_filled(board, 2., Color32::from_rgb(63, 73, 80));
    painter.rect_filled(rect(l.initial), 0., Color32::from_rgb(45, 54, 59));
    let free = if ui.visuals().dark_mode {
        Color32::from_rgb(43, 49, 55)
    } else {
        Color32::from_rgb(232, 237, 241)
    };
    let ink = ui.visuals().text_color();
    let mut occupied = Vec::new();
    let mut picked = None;
    for vertical in [false, true] {
        if vertical && linear {
            continue;
        }
        let (length, pixels) = if vertical {
            (h, board.height())
        } else {
            (w, board.width())
        };
        let count = (pixels / if vertical { 36. } else { 90. })
            .floor()
            .clamp(1., 12.) as usize;
        for i in 0..=count {
            let n = length * i as f64 / count as f64;
            let (start, delta, align) = if vertical {
                (point(0., n), vec2(-4., 0.), Align2::RIGHT_CENTER)
            } else {
                (point(n, 0.), vec2(0., 4.), Align2::CENTER_TOP)
            };
            painter.line_segment([start, start + delta], Stroke::new(1., ink));
            painter.text(
                start + delta * 1.5,
                align,
                job.dim(n),
                FontId::proportional(11.),
                ink,
            );
        }
    }
    for (i, r) in l.free.iter().enumerate() {
        let b = rect(*r);
        painter.rect_filled(b, 0., free);
        painter.rect_stroke(
            b,
            0.,
            Stroke::new(1., ui.visuals().weak_text_color()),
            StrokeKind::Inside,
        );
        let dim = if linear {
            job.dim(r.w)
        } else {
            format!("{} × {}", job.dim(r.w), job.dim(r.h))
        };
        if b.width() > 76. && b.height() > 20. {
            occupied.push(painter.text(
                b.center(),
                Align2::CENTER_CENTER,
                if b.height() > 44. && b.width() > dim.len() as f32 * 8. + 10. {
                    format!("Offcut {}\n{dim}", i + 1)
                } else {
                    format!("Offcut {}", i + 1)
                },
                FontId::proportional(14.),
                ink,
            ));
        }
        if response.hover_pos().is_some_and(|p| b.contains(p)) {
            response.clone().on_hover_text(format!(
                "Offcut {} · {dim} {}\nX {}   Y {}",
                i + 1,
                job.unit(),
                job.dim(r.x),
                job.dim(r.y)
            ));
        }
    }
    let color = job
        .material_colors
        .get(&s.material.trim().to_lowercase())
        .and_then(|v| Color32::from_hex(v).ok())
        .unwrap_or(Color32::from_rgb(126, 203, 182));
    let fg = if color.r() as u16 * 3 + color.g() as u16 * 6 + color.b() as u16 > 1400 {
        Color32::from_rgb(24, 34, 39)
    } else {
        Color32::WHITE
    };
    for p in &l.placements {
        let b = rect(p.rect);
        let part = &job.parts[p.part];
        let name = part
            .label
            .split_once(" — ")
            .map_or(part.label.as_str(), |(name, _)| name);
        let dim = if linear {
            job.dim(part.length)
        } else {
            format!("{} × {}", job.dim(part.length), job.dim(part.width))
        };
        let rotation = if p.rotated { " · 90°" } else { "" };
        let index = format!("#{}", p.part + 1);
        let labels = [
            format!("{name}\n{dim}{rotation}"),
            format!("{index}\n{dim}{rotation}"),
            format!("{dim}{rotation}"),
            index,
        ];
        let text = labels.iter().find_map(|label| {
            [17., 15., 13., 12.].into_iter().find_map(|size| {
                let galley = painter.layout_no_wrap(label.clone(), FontId::proportional(size), fg);
                (galley.size().x <= b.width() - 10. && galley.size().y <= b.height() - 2.)
                    .then_some(galley)
            })
        });
        let hover = response.hover_pos().is_some_and(|pos| b.contains(pos));
        painter.rect_filled(
            b,
            0.,
            if hover {
                color.gamma_multiply(0.83)
            } else {
                color
            },
        );
        painter.rect_stroke(
            b,
            0.,
            Stroke::new(1., Color32::from_rgb(42, 55, 60)),
            StrokeKind::Inside,
        );
        if selected == Some(p.part) {
            painter.rect_stroke(
                b,
                0.,
                Stroke::new(5., Color32::from_rgb(18, 45, 51)),
                StrokeKind::Inside,
            );
            painter.rect_stroke(
                b.shrink(1.),
                0.,
                Stroke::new(3., Color32::from_rgb(112, 252, 221)),
                StrokeKind::Inside,
            );
        }
        if let Some(text) = text {
            occupied.push(egui::Rect::from_center_size(b.center(), text.size()));
            painter.galley(b.center() - text.size() * 0.5, text, fg);
        }
        if hover {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            if response.clicked() {
                picked = Some((p.part, p.copy));
            }
            response.clone().on_hover_text(format!(
                "{} · copy {}\n{} {}{rotation}\nX {}   Y {}",
                part.label,
                p.copy,
                dim,
                job.unit(),
                job.dim(p.rect.x),
                job.dim(p.rect.y)
            ));
        }
    }
    let caption = response.rect.right_top();
    (response, picked, move |step: Option<usize>| {
        let mut shown = 0;
        // Reserve the active marker first, then place quieter numbers only in
        // free space along each cut. Dense layouts still expose every cut on hover.
        let cuts = step
            .into_iter()
            .chain((0..l.cuts.len()).filter(|&i| Some(i) != step));
        for i in cuts {
            let Some(c) = l.cuts.get(i) else { continue };
            let active = step == Some(i);
            let line = if c.x_axis {
                [point(c.at, c.from), point(c.at, c.to)]
            } else {
                [point(c.from, c.at), point(c.to, c.at)]
            };
            if active {
                painter.line_segment(line, Stroke::new(5., Color32::from_rgb(51, 35, 35)));
                painter.line_segment(line, Stroke::new(3., Color32::from_rgb(255, 113, 99)));
            } else if line[0].distance(line[1]) < 60. {
                continue;
            }
            let radius = if i >= 99 {
                14.
            } else if active {
                12.
            } else {
                10.
            };
            let marker = [0.5, 0.25, 0.75]
                .into_iter()
                .map(|t| line[0].lerp(line[1], t))
                .find(|&p| {
                    let area = egui::Rect::from_center_size(p, vec2(2., 2.) * radius);
                    bounds.contains_rect(area)
                        && !occupied.iter().any(|r| r.expand(3.).intersects(area))
                });
            let Some(marker) = marker.or_else(|| {
                let inset = bounds.shrink(radius);
                (active && !inset.is_negative()).then(|| inset.clamp(line[0].lerp(line[1], 0.5)))
            }) else {
                continue;
            };
            shown += 1;
            occupied.push(egui::Rect::from_center_size(marker, vec2(2., 2.) * radius));
            painter.circle_filled(
                marker,
                radius,
                if active {
                    Color32::from_rgb(113, 34, 26)
                } else {
                    Color32::from_rgb(42, 55, 60)
                },
            );
            painter.circle_stroke(
                marker,
                radius,
                Stroke::new(1., Color32::from_white_alpha(185)),
            );
            painter.text(
                marker,
                Align2::CENTER_CENTER,
                format!("{:02}", i + 1),
                FontId::proportional(if active { 14. } else { 12. }),
                Color32::WHITE,
            );
        }
        if shown < l.cuts.len() {
            let text = format!(
                "{} cut numbers hidden · Select a cut below",
                l.cuts.len() - shown
            );
            let galley = painter.layout_no_wrap(text, FontId::proportional(12.), Color32::WHITE);
            let pos = caption - vec2(galley.size().x + 6., -3.);
            painter.rect_filled(
                egui::Rect::from_min_size(pos, galley.size()).expand(3.),
                3.,
                Color32::from_rgb(42, 55, 60),
            );
            painter.galley(pos, galley, Color32::WHITE);
        }
    })
}
