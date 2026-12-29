use super::*;
use egui_extras::{Column, TableBuilder};

fn header(ui: &mut Ui, label: &str) -> egui::Id {
    ui.add(
        egui::Label::new(egui::RichText::new(label).color(workbox_cad_ui::theme::accent(ui)))
            .truncate(),
    )
    .id
}

// Elide only the unfocused presentation. Keep the full edit buffer and cell ID
// intact so keyboard selection, copy and editing still use the original value.
fn short_name(ui: &Ui, text: &dyn egui::TextBuffer, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut layout = egui::text::LayoutJob::simple_singleline(
        text.as_str().to_owned(),
        egui::TextStyle::Body.resolve(ui.style()),
        ui.visuals().text_color(),
    );
    layout.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.));
    ui.fonts_mut(|fonts| fonts.layout_job(layout))
}

fn apply_cell(
    job: &mut Job,
    stock: bool,
    index: usize,
    column: usize,
    text: String,
) -> Result<(), String> {
    let scale = job.scale();
    let rows = if stock {
        &mut job.stock
    } else {
        &mut job.parts
    };
    match column {
        0 => rows[index].label = text,
        1 => {
            let n = text
                .trim()
                .parse::<usize>()
                .ok()
                .filter(|n| (1..=500).contains(n))
                .ok_or("Enter a quantity from 1 to 500.")?;
            if rows.iter().map(|r| r.quantity).sum::<usize>() - rows[index].quantity + n > 500 {
                return Err("Use at most 500 pieces in this list.".into());
            }
            rows[index].quantity = n;
        }
        2 | 3 => {
            let value = super::super::blades::parse_dimension(&text, scale)?;
            if value <= 0. {
                return Err("Enter a dimension greater than zero.".into());
            }
            if column == 2 {
                rows[index].length = value;
            } else {
                rows[index].width = value;
            }
        }
        _ => unreachable!(),
    }
    Ok(())
}

#[test]
fn long_part_name_survives_focus_and_blur() {
    use egui_kittest::{Harness, kittest::Queryable};
    let mut job = Job::cabinet();
    let name = "Upper drawer right side — plywood ".repeat(4);
    job.parts[0].label = name.clone();
    let mut h = Harness::new_ui_state(
        |ui, (editor, job): &mut (Workbench, Job)| {
            ui.set_width(330.);
            editor.rows(ui, job, false);
        },
        (Workbench::default(), job),
    );
    h.run();
    h.get_all_by_label("Part")
        .find(|n| n.value().is_some())
        .unwrap()
        .click();
    h.run();
    h.key_press(egui::Key::Tab);
    h.run();
    assert_eq!(h.state().1.parts[0].label, name);
}

#[test]
fn sidebar_edits_the_target_cell_and_escape_cancels() {
    use egui_kittest::{Harness, kittest::Queryable};
    for stock in [false, true] {
        let mut expected = Job::cabinet();
        let mut h = Harness::new_ui_state(
            move |ui, (editor, job): &mut (Workbench, Job)| editor.rows(ui, job, stock),
            (Workbench::default(), expected.clone()),
        );
        h.run();
        for (column, value, key) in [
            ("Length", "12 1/2 in", egui::Key::Enter),
            ("Qty", "9", egui::Key::Escape),
            ("Qty", "3", egui::Key::Tab),
        ] {
            h.get_all_by_label(column)
                .filter(|n| n.value().is_some())
                .nth(1)
                .unwrap()
                .click();
            h.run();
            h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            h.run();
            h.get_all_by_label(column)
                .filter(|n| n.value().is_some())
                .nth(1)
                .unwrap()
                .type_text(value);
            h.run();
            assert_eq!(h.state().1, expected);
            h.key_press(key);
            h.run();
            let row = if stock {
                &mut expected.stock[1]
            } else {
                &mut expected.parts[1]
            };
            match key {
                egui::Key::Enter => row.length = 317.5,
                egui::Key::Tab => row.quantity = 3,
                _ => {}
            }
            assert_eq!(h.state().0.selected, 1);
            assert_eq!(h.state().1, expected);
        }
    }
}

#[test]
fn compact_plan_uses_last_typed_length() {
    check_compact_length(false);
}

#[test]
fn resize_preserves_pending_length() {
    check_compact_length(true);
}

#[cfg(test)]
fn check_compact_length(resize: bool) {
    use egui_kittest::{Harness, kittest::Queryable};
    let mut h = Harness::new_ui_state(
        |ui, (editor, job): &mut (Workbench, Job)| {
            let canvas = crate::shell::sidebar(ui, "cut-inputs", |ui| editor.rows(ui, job, false));
            canvas.show(ui, |ui| {
                ui.label("Drawing");
            });
        },
        (Workbench::default(), Job::cabinet()),
    );
    h.set_size(egui::vec2(if resize { 1280. } else { 780. }, 800.));
    h.run();
    if !resize {
        h.get_by_label("Cut list").click();
        h.run();
    }
    h.get_all_by_label("Length")
        .find(|n| n.value().is_some())
        .unwrap()
        .click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.get_all_by_label("Length")
        .find(|n| n.value().is_some())
        .unwrap()
        .type_text("321");
    h.run();
    if resize {
        h.set_size(egui::vec2(780., 800.));
        h.run();
    }
    if h.query_by_label("Drawing").is_none() {
        h.get_by_label("Cutting plan").click();
    }
    h.run();
    assert_eq!(h.state().1.parts[0].length, 321.);
}
#[test]
fn drag_between_groups_and_add_parts() {
    use egui_kittest::{Harness, kittest::Queryable};
    let job = Job::cabinet();
    let target = job.stock_name(1);
    let mut h = Harness::new_ui_state(
        |ui, (editor, job): &mut (Workbench, Job)| editor.rows(ui, job, false),
        (Workbench::default(), job),
    );
    h.run();
    let from = h.get_by_label("1").rect().center();
    let to = h.get_by_label(&target).rect().center();
    h.hover_at(from);
    h.run();
    h.drag_at(from);
    h.run();
    h.hover_at(from.lerp(to, 0.4));
    h.run();
    h.hover_at(to);
    h.run();
    h.drop_at(to);
    h.run();
    assert_eq!(h.state().1.group(&h.state().1.parts[0]), Some(1));
    h.get_all_by_label("+").nth(1).unwrap().click();
    h.run();
    let (editor, job) = h.state();
    assert_eq!(editor.selected, 19);
    assert_eq!(job.group(&job.parts[19]), Some(1));
}

#[test]
fn grain_popup_only_changes_the_chosen_panel() {
    use egui_kittest::{Harness, kittest::Queryable};
    let mut expected = Job::cabinet();
    let mut h = Harness::new_ui_state(
        |ui, (editor, job): &mut (Workbench, Job)| editor.rows(ui, job, false),
        (Workbench::default(), expected.clone()),
    );
    h.run();
    h.get_all_by_label("Along length").next().unwrap().click();
    h.run();
    assert!(egui::Popup::is_any_open(&h.ctx));
    h.get_all_by_label("Either direction")
        .last()
        .unwrap()
        .click();
    h.run();
    expected.parts[0].grain = Grain::None;
    assert_eq!(h.state().1, expected);
}
fn direction(ui: &mut Ui, grain: Grain, selected: bool) -> egui::Response {
    let name = match grain {
        Grain::None => "Either direction",
        Grain::Length => "Along length",
        Grain::Width => "Along width",
    };
    let response = ui
        .add_sized([36., 24.], Button::selectable(selected, "").frame(false))
        .on_hover_text(name);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, response.enabled(), selected, name)
    });
    let center = response.rect.center();
    let stroke = egui::Stroke::new(
        1.4,
        if response.hovered() || selected {
            workbox_cad_ui::theme::accent(ui)
        } else {
            ui.visuals().text_color()
        },
    );
    let axis = |v: egui::Vec2| {
        let end = center + v * 7.5;
        ui.painter().line_segment([center - v * 7.5, end], stroke);
        for sign in [-1., 1.] {
            let tip = center + v * 7.5 * sign;
            for side in [-1., 1.] {
                ui.painter()
                    .line_segment([tip, tip - v * 3. * sign + v.rot90() * side * 3.], stroke);
            }
        }
    };
    if grain != Grain::Width {
        axis(egui::Vec2::X);
    }
    if grain != Grain::Length {
        axis(egui::Vec2::Y);
    }
    response
}

fn grain_picker(ui: &mut Ui, grain: &mut Grain) -> bool {
    let response = direction(ui, *grain, false);
    let mut clicked = response.clicked();
    egui::Popup::menu(&response).width(36.).show(|ui| {
        for value in [Grain::None, Grain::Length, Grain::Width] {
            if direction(ui, value, *grain == value).clicked() {
                *grain = value;
                clicked = true;
                ui.close();
            }
        }
    });
    clicked
}

#[derive(Clone)]
struct DragPart(String);

enum Line {
    Heading(usize),
    Item(usize),
}

fn lines(job: &Job, stock: bool) -> Vec<Line> {
    if stock {
        return (0..job.stock.len()).map(Line::Item).collect();
    }
    let mut lines = Vec::new();
    for (g, parts) in job.groups().into_iter().enumerate() {
        if g == job.stock.len() && parts.is_empty() {
            continue;
        }
        lines.push(Line::Heading(g));
        lines.extend(parts.into_iter().map(Line::Item));
    }
    lines
}

impl Workbench {
    pub(super) fn rows(&mut self, ui: &mut Ui, job: &mut Job, stock: bool) {
        let linear = job.linear();
        let rows = if stock { &job.stock } else { &job.parts };
        let h = (ui.available_height() - if stock { 174. } else { 115. }).max(100.);
        let lines = lines(job, stock);
        let mut add = None;
        let mut transfer = None;

        let mut edit = None;
        let mut grain_change = None;
        let mut headers = Vec::new();
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4., 1.);
            ui.spacing_mut().interact_size = egui::vec2(20., 24.);
            let mut table = TableBuilder::new(ui)
                .id_salt(("cut-table", stock))
                .striped(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .max_scroll_height(h)
                .min_scrolled_height(h)
                .column(Column::exact(23.))
                .column(Column::remainder().clip(true))
                .column(Column::exact(28.))
                .column(Column::exact(if linear { 66. } else { 48. }));
            if !linear {
                table = table.column(Column::exact(44.)).column(Column::exact(38.));
            }
            if self.reveal {
                table = table.scroll_to_row(
                    lines
                        .iter()
                        .position(|l| matches!(l,Line::Item(i) if *i==self.selected))
                        .unwrap_or(0),
                    None,
                );
                self.reveal = false;
            }
            table
                .header(24., |mut row| {
                    for title in [
                        "#",
                        if stock { "Stock" } else { "Part" },
                        "Qty",
                        "Length",
                        "Width",
                        "Grain",
                    ]
                    .iter()
                    .take(if linear { 4 } else { 6 })
                    {
                        row.col(|ui| {
                            let id = if matches!(*title, "Qty" | "Length" | "Width") {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.add_space(2.);
                                        header(ui, title)
                                    },
                                )
                                .inner
                            } else {
                                header(ui, title)
                            };
                            headers.push(id);
                        });
                    }
                })
                .body(|mut body| {
                    if egui::DragAndDrop::has_payload_of_type::<DragPart>(body.ui_mut().ctx()) {
                        let ui = body.ui_mut();
                        if let Some(p) = ui.input(|i| i.pointer.interact_pos()) {
                            let clip = ui.clip_rect();
                            if clip.x_range().contains(p.x) {
                                let dy = if p.y < clip.top() {
                                    6.
                                } else if p.y > clip.bottom() {
                                    -6.
                                } else {
                                    0.
                                };
                                if dy != 0. {
                                    ui.scroll_with_delta(egui::vec2(0., dy));
                                    ui.ctx().request_repaint();
                                }
                            }
                        }
                    }
                    // Draw every editor so scrolling cannot drop an uncommitted value.
                    for line in lines {
                        let i = match line {
                            Line::Item(i) => i,
                            Line::Heading(g) => {
                                let mut rect = egui::Rect::NOTHING;
                                body.row(30., |mut row| {
                                    for _ in 0..if linear { 4 } else { 6 } {
                                        row.col(|ui| {
                                            rect = rect.union(ui.max_rect());
                                        });
                                    }
                                });
                                let ui = body.ui_mut();
                                let mut head = ui.new_child(
                                    egui::UiBuilder::new()
                                        .id_salt(("group", g))
                                        .max_rect(rect)
                                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                                );
                                head.shrink_clip_rect(rect);
                                if g < job.stock.len() {
                                    let label = job.stock_name(g);
                                    let available = (rect.width() - 43.).max(50.);
                                    head.allocate_ui_with_layout(
                                        egui::vec2(available, 28.),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.set_width(available);
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(&label)
                                                        .color(workbox_cad_ui::theme::accent(ui)),
                                                )
                                                .truncate(),
                                            )
                                            .on_hover_text(format!(
                                                "{} · {}\nDrop a part here to assign stock.",
                                                label, job.stock[g].label
                                            ));
                                        },
                                    );
                                    if head
                                        .add_sized([34., 24.], Button::new("+"))
                                        .on_hover_text(format!("Add part to {label}"))
                                        .clicked()
                                    {
                                        add = Some(g);
                                    }
                                    let target = head.interact(
                                        rect,
                                        head.scope_id().with("drop"),
                                        egui::Sense::hover(),
                                    );
                                    if target.dnd_hover_payload::<DragPart>().is_some() {
                                        head.painter().rect_stroke(
                                            rect,
                                            3.,
                                            (2., workbox_cad_ui::theme::accent(&head)),
                                            egui::StrokeKind::Inside,
                                        );
                                    }
                                    if let Some(drag) = target.dnd_release_payload::<DragPart>() {
                                        transfer = Some((drag.0.clone(), g));
                                    }
                                } else {
                                    head.colored_label(
                                        head.visuals().warn_fg_color,
                                        "Choose stock",
                                    );
                                }
                                continue;
                            }
                        };
                        let r = &rows[i];
                        body.row(26., |mut row| {
                            row.set_selected(self.selected == i);
                            row.col(|ui| {
                                let handle = ui.add_sized(
                                    [23., 24.],
                                    egui::Label::new((i + 1).to_string())
                                        .selectable(false)
                                        .sense(if stock {
                                            egui::Sense::CLICK
                                        } else {
                                            egui::Sense::click_and_drag()
                                        }),
                                );
                                if handle.clicked() || handle.drag_started() {
                                    self.selected = i;
                                }
                                if !stock {
                                    handle.dnd_set_drag_payload(DragPart(r.id.clone()));
                                    handle
                                        .on_hover_cursor(egui::CursorIcon::Grab)
                                        .on_hover_text("Drag this number to a stock group");
                                }
                            });
                            for (column, original) in [
                                r.label.clone(),
                                r.quantity.to_string(),
                                job.dim(r.length),
                                job.dim(r.width),
                            ]
                            .into_iter()
                            .take(if linear { 3 } else { 4 })
                            .enumerate()
                            {
                                row.col(|ui| {
                                    let id =
                                        ui.make_persistent_id(("cut-cell", stock, &r.id, column));
                                    let focused = ui.memory(|m| m.has_focus(id));
                                    let mut text = ui
                                        .data_mut(|d| d.remove_temp::<(String, String)>(id))
                                        .filter(|(base, _)| *base == original)
                                        .map_or_else(|| original.clone(), |(_, text)| text);
                                    if column == 0 {
                                        ui.set_width((ui.available_width() - 6.).max(20.));
                                    }
                                    let mut elide = short_name;
                                    let mut field = egui::TextEdit::singleline(&mut text)
                                        .id(id)
                                        .align(if column == 0 {
                                            egui::Align2::LEFT_CENTER
                                        } else {
                                            egui::Align2::RIGHT_CENTER
                                        })
                                        .char_limit(if column == 0 { 200 } else { 32 })
                                        .desired_width(f32::INFINITY)
                                        .min_size(egui::vec2(0., 24.))
                                        .margin(egui::Margin::symmetric(2, 3));
                                    if !focused {
                                        field = field.frame(egui::Frame::NONE);
                                        if column == 0 {
                                            field = field.layouter(&mut elide);
                                        }
                                    }
                                    let response = ui
                                        .add(field)
                                        .labelled_by(headers[column + 1])
                                        .on_hover_text(&original);
                                    if response.clicked() || response.gained_focus() {
                                        self.selected = i;
                                        if response.gained_focus() {
                                            response.scroll_to_me(None);
                                            if let Some(mut state) =
                                                egui::TextEdit::load_state(ui.ctx(), id)
                                            {
                                                use egui::text::{CCursor, CCursorRange};
                                                state.cursor.set_char_range(Some(
                                                    CCursorRange::two(
                                                        CCursor::new(0),
                                                        CCursor::new(text.chars().count()),
                                                    ),
                                                ));
                                                state.store(ui.ctx(), id);
                                            }
                                        }
                                    }
                                    if response.changed()
                                        || response.lost_focus()
                                            && ui.input(|i| i.key_pressed(egui::Key::Escape))
                                    {
                                        self.cell_error = None;
                                    }
                                    if response.lost_focus()
                                        && !ui.input(|i| i.key_pressed(egui::Key::Escape))
                                        && text != original
                                    {
                                        edit = Some((i, column, text, id, original));
                                    } else if response.has_focus() {
                                        ui.data_mut(|d| d.insert_temp(id, (original, text)));
                                    }
                                });
                            }
                            if !linear {
                                row.col(|ui| {
                                    let mut value = r.grain;
                                    if grain_picker(ui, &mut value) {
                                        self.selected = i;
                                    }
                                    if value != r.grain {
                                        grain_change = Some((i, value));
                                    }
                                });
                            }
                        });
                    }
                });
        });
        if let Some((i, value)) = grain_change {
            (if stock {
                &mut job.stock
            } else {
                &mut job.parts
            })[i]
                .grain = value;
        }
        if let Some((i, column, text, id, original)) = edit {
            self.cell_error = apply_cell(job, stock, i, column, text.clone())
                .err()
                .map(|e| format!("Row {}. {e}", i + 1));
            if self.cell_error.is_some() {
                ui.data_mut(|d| d.insert_temp(id, (original, text)));
                ui.memory_mut(|m| m.request_focus(id));
            }
        }
        if let Some((id, g)) = transfer
            && let Some(i) = job.parts.iter().position(|r| r.id == id)
        {
            job.assign(i, g);
            self.selected = i;
            self.reveal = true;
        }
        if let Some(g) = add {
            self.selected = job.add_part(g);
            self.reveal = true;
        }
        if let Some(message) = &self.cell_error {
            ui.colored_label(ui.visuals().error_fg_color, message);
        }
    }
}
