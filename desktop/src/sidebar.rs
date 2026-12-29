pub(crate) mod hf_picker;
use crate::{
    Desktop,
    bin::{Bin, Label, Lip, Placement},
    hf::{Case, Distribution},
    inspect::Target,
};
use eframe::egui::{self, Align, Color32, Frame, Layout, RichText, Sense, StrokeKind, Ui, vec2};
use workbox_cad_ui::theme::{accent, stepper, toggle};

fn section(ui: &mut Ui, title: &str, summary: String, content: impl FnOnce(&mut Ui)) {
    let key = ui.scope_id().with("bin-selection");
    let selected = ui.data(|d| d.get_temp::<(Target, bool)>(key));
    let start = ui.next_widget_position();
    let active = selected.is_some_and(|(target, _)| target.title() == title);
    if !crate::shell::group(
        ui,
        title,
        summary,
        active && selected.is_some_and(|(_, jump)| jump),
    ) {
        return;
    }
    content(ui);
    if active {
        ui.painter().vline(
            start.x - 5.,
            start.y + 5. ..=ui.next_widget_position().y,
            (2., accent(ui)),
        );
    }
}

#[test]
fn select_footprint_without_changing_height() {
    use egui_kittest::{Harness, kittest::Queryable};
    let mut h = Harness::new_ui_state(footprint, Bin::default());
    let height = h.state().height;
    h.get_by_label("5 × 4").click();
    h.run();
    let bin = h.state();
    assert_eq!((bin.width, bin.depth, bin.height), (5, 4, height));
}

pub(crate) fn grid_size(cols: &mut [Ui], bin: &mut Bin) {
    let mut span = bin.half_units();
    for (i, label) in ["Width", "Depth"].into_iter().enumerate() {
        workbox_cad_ui::theme::scaled_stepper(&mut cols[i], label, &mut span[i], 14, 2);
    }
    bin.set_half_units(span);
}

pub(crate) fn tool_editor(ui: &mut Ui, bin: &mut Bin) -> bool {
    let mut solid = bin.tools.is_some();
    toggle(ui, "Solid bin with tool pockets", &mut solid);
    if !solid {
        bin.tools = None;
        return false;
    }
    if bin.tools.is_none() {
        bin.columns = 1;
        bin.rows = 1;
        bin.finish.label = Label::None;
        bin.finish.per_slot = false;
        bin.finish.set_wall(crate::bin::Wall::Back);
        bin.finish.units = 1;
        bin.scoop = false;
        if let Some(h) = &mut bin.hf {
            h.scoop = 0.;
        } else {
            bin.height = bin.height.max(2);
        }
    }
    bin.finish.units = 1;
    let size = bin.tool_space();
    let tools = bin.tools.get_or_insert_with(Default::default);
    ui.push_id(bin.hf.map(|h| h.case as u8), |ui| {
        std::sync::Arc::make_mut(tools).ui(ui, size)
    });
    true
}

pub(crate) fn grid_half_sizes(ui: &mut Ui, current: Option<[u8; 2]>) -> Option<[u8; 2]> {
    ui.small(if current.is_some() {
        "Half-cell sizes"
    } else {
        "Add a half-cell bin"
    });
    let mut picked = None;
    ui.columns(3, |cols| {
        for (col, span) in cols.iter_mut().zip([[1u8, 2], [2, 1], [1, 1]]) {
            let [w, d] = span.map(|n| f32::from(n) / 2.);
            let button = egui::Button::selectable(current == Some(span), format!("{w} × {d}"));
            if col
                .add_sized([col.available_width(), 28.], button)
                .on_hover_text(format!(
                    "{} × {} mm grid space · 21 mm feet",
                    w * 42.,
                    d * 42.
                ))
                .clicked()
            {
                picked = Some(span);
            }
        }
    });
    picked
}

fn footprint(ui: &mut Ui, bin: &mut Bin) {
    if let Some(span) = grid_half_sizes(ui, Some(bin.half_units())) {
        bin.set_half_units(span);
    }
    let width = ui.available_width();
    let gap = 5.;
    let n = 7u8;
    let side = f32::from(n);
    let cell = vec2((width - gap * (side - 1.)) / side, 21.);
    let (area, _) = ui.allocate_exact_size(
        vec2(width, cell.y * side + (side - 1.) * gap),
        Sense::hover(),
    );
    let rect = |x: u8, y: u8| {
        egui::Rect::from_min_size(
            area.min
                + vec2(
                    (x - 1) as f32 * (cell.x + gap),
                    (y - 1) as f32 * (cell.y + gap),
                ),
            cell,
        )
    };
    let pointer = ui
        .rect_contains_pointer(area)
        .then(|| ui.input(|i| i.pointer.hover_pos()))
        .flatten();
    let coords = (1..=n).flat_map(|y| (1..=n).map(move |x| (x, y)));
    let hover = pointer.and_then(|p| coords.clone().find(|&(x, y)| rect(x, y).contains(p)));
    let (width, depth) = hover.unwrap_or((bin.width, bin.depth));
    for (x, y) in coords {
        let mut r = rect(x, y);
        let response = ui.interact(r, ui.scope_id().with(("footprint", x, y)), Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::Role::RadioButton,
                true,
                [2 * x, 2 * y] == bin.half_units(),
                format!("{x} × {y}"),
            )
        });
        if response.clicked() {
            bin.half = [false; 2];
            bin.width = x;
            bin.depth = y;
        }
        let active = x <= width && y <= depth;
        let corner = (x, y) == (width, depth);
        if hover.is_none() && active && (bin.half[0] && x == width || bin.half[1] && y == depth) {
            let style = ui.visuals().widgets.inactive;
            ui.painter()
                .rect(r, 4, style.bg_fill, style.bg_stroke, StrokeKind::Inside);
            if bin.half[0] && x == width {
                r.max.x = r.center().x;
            }
            if bin.half[1] && y == depth {
                r.max.y = r.center().y;
            }
        }
        let bg = if corner {
            Color32::from_rgb(8, 102, 81)
        } else if active {
            if ui.visuals().dark_mode {
                Color32::from_rgb(54, 100, 90)
            } else {
                Color32::from_rgb(194, 236, 223)
            }
        } else {
            ui.visuals().widgets.inactive.bg_fill
        };
        let border = if active || response.has_focus() {
            egui::Stroke::new(1., accent(ui))
        } else {
            ui.visuals().widgets.inactive.bg_stroke
        };
        ui.painter().rect(r, 4, bg, border, StrokeKind::Inside);
    }
    ui.horizontal(|ui| {
        ui.small("Select the opposite corner");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(if hover.is_some() {
                    format!("{width} × {depth} cells")
                } else {
                    format!("{} × {} cells", bin.units()[0], bin.units()[1])
                })
                .color(accent(ui))
                .strong()
                .size(12.),
            );
        });
    });
}

fn choice<T: PartialEq + Copy>(ui: &mut Ui, label: &str, current: &mut T, items: &[(T, &str)]) {
    let selected = items
        .iter()
        .find(|(value, _)| value == current)
        .map_or("", |(_, s)| *s);
    crate::shell::field_response(ui, label, |ui| {
        egui::ComboBox::from_id_salt(label)
            .width(ui.available_width())
            .selected_text(selected)
            .show_ui(ui, |ui| {
                for &(value, name) in items {
                    ui.selectable_value(current, value, name);
                }
            })
            .response
    });
}

impl Desktop {
    pub(super) fn bin_commands(&mut self, ui: &mut Ui) {
        let mut bin = self.history.bin();
        ui.menu_button("Presets", |ui| {
            for (label, preset) in [
                ("2 × 1 · Snap label", Bin::web_preset()),
                ("2 × 3 · Open bin", Bin::default()),
                (
                    "3 × 2 · Six compartments",
                    Bin {
                        width: 3,
                        depth: 2,
                        columns: 3,
                        rows: 2,
                        ..Bin::default()
                    },
                ),
            ] {
                if ui.button(label).clicked() {
                    bin = preset;
                    ui.close();
                }
            }
        });

        if ui.button("Reset bin").clicked() {
            bin = bin.hf.map_or_else(Bin::default, |h| h.case.bin());
        }
        if bin != self.history.bin() {
            self.error = self.history.edit(self.history.revision(), bin).err();
        }
    }
    fn bin_label_controls(&mut self, ui: &mut Ui, bin: &Bin) {
        if *bin != self.history.bin() || bin.finish.label != Label::Snap {
            return;
        }
        let revision = self.history.revision();
        if self.deadline.is_some() && self.history.project().slot_labels.is_some() {
            ui.scroll_to_cursor_animation(Some(Align::Min), egui::style::ScrollAnimation::none());
        }
        let result = inline_label(ui, &mut self.history);
        if revision != self.history.revision() || result.is_err() {
            self.error = result.err();
        }
        if ui
            .button("Edit copies in Labels…")
            .on_hover_text("Create separate copies in the label library.")
            .clicked()
        {
            self.error = self.labels.matching(self.history.project()).err();
            if self.error.is_none() {
                self.tab = crate::Tab::Labels;
            }
        }
    }

    pub(super) fn properties(&mut self, ui: &mut Ui) {
        let mut bin = self.history.bin();
        if let Some(session) = &self.session {
            session.controls(ui, self.history.revision());
        }
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                Frame::new().show(ui, |ui| {
                    let previous = bin.hf.map(|h| h.case);
                    // The same section helpers also draw the Planner. Scope the
                    // selection to this bin editor and scroll only on a new pick.
                    let key = ui.scope_id().with("bin-selection");
                    let selection = self.inspect.selection(self.history.revision());
                    ui.data_mut(|d| {
                        d.remove::<(Target, bool)>(key);
                        if let Some(selected) = selection {
                            d.insert_temp(key, selected);
                        }
                        if let Some((Target::Shelf(Some(index)), true)) = selection {
                            d.insert_temp(
                                ui.scope_id().with(("bin-label-index", previous.is_some())),
                                index,
                            );
                        }
                    });
                    let mut system = previous;
                    choice(
                        ui,
                        "System",
                        &mut system,
                        &[
                            (None, "Gridfinity"),
                            (Some(Case::Medium), Case::Medium.name()),
                            (Some(Case::Legacy), Case::Legacy.name()),
                            (Some(Case::Large), Case::Large.name()),
                        ],
                    );
                    if system != previous {
                        bin = self.history.bin_for_case(system);
                    }
                    if bin.hf.is_some() {
                        hf_controls(ui, &mut bin);
                        self.bin_label_controls(ui, &bin);
                        return;
                    }
                    section(ui, "Dimensions", bin.size_label(), |ui| {
                        ui.columns(3, |cols| {
                            grid_size(cols, &mut bin);
                            stepper(&mut cols[2], "Height", &mut bin.height, 20);
                        });
                        footprint(ui, &mut bin);
                        ui.small("½-cell steps · 42 mm grid · 7 mm height units");
                    });
                    grid_details(ui, &mut bin);
                    self.bin_label_controls(ui, &bin);
                    base_and_rim(ui, &mut bin);
                });
            });
        if bin != self.history.bin() {
            self.error = self.history.edit(self.history.revision(), bin).err();
        }
    }
}

fn number(ui: &mut Ui, label: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>, speed: f64) {
    crate::shell::field_response(ui, label, |ui| {
        ui.add_sized(
            [ui.available_width(), 30.],
            egui::DragValue::new(v)
                .range(range)
                .speed(speed)
                .max_decimals(5),
        )
    });
}

pub(crate) fn hf_size(cols: &mut [Ui], b: &mut Bin) {
    let [w, d] = crate::layout::Layout::for_case(b.hf.unwrap().case).grid();
    let w = w.max(b.width);
    stepper(&mut cols[0], "Width", &mut b.width, w);
    if !b.hf.unwrap().case.offers_half_depth() && !b.half[1] {
        let d = d.max(b.depth);
        stepper(&mut cols[1], "Depth", &mut b.depth, d);
        return;
    }
    let mut span = b.half_units();
    let max = (2 * d).max(span[1]);
    workbox_cad_ui::theme::scaled_stepper(&mut cols[1], "Depth", &mut span[1], max, 2);
    b.set_half_units(span);
}

pub(crate) fn half_bin_preset(ui: &mut Ui, b: &mut Bin) -> bool {
    if b.hf.unwrap().case.offers_half_depth()
        && ui
            .selectable_label(b.half_units() == [2, 1], "Half bin · 1 × 0.5")
            .on_hover_text("Set the bin to one cell wide and half a cell deep.")
            .clicked()
    {
        b.set_half_units([2, 1]);
        return true;
    }
    false
}

fn hf_controls(ui: &mut Ui, b: &mut Bin) {
    let case = b.hf.unwrap().case;
    if b.shape.is_some() {
        section(ui, "Dimensions", b.size_label(), |ui| {
            ui.label(b.size_label());
        });
        if let Some(mask) = hf_picker::editor(ui, case, b.shape, 0) {
            b.shape = Some(mask);
        }
        if ui.button("New rectangular bin").clicked() {
            *b = case.bin();
        }
        return;
    }
    section(ui, "Dimensions", b.size_label(), |ui| {
        ui.columns(2, |cols| hf_size(cols, b));
        half_bin_preset(ui, b);
        hf_picker::rectangle(ui, b);
        let h = b.hf.as_ref().unwrap();
        ui.small(format!(
            "{} × {} mm pitch  ·  {} mm high",
            h.pitch_x, h.pitch_y, h.height
        ));
    });
    if let Some(mask) = hf_picker::editor(ui, case, None, 0) {
        *b = crate::hf::shape::tile(case, mask).bin;
        return;
    }
    hf_details(ui, b);
}

fn shelf_position(ui: &mut Ui, f: &mut crate::bin::Finish) {
    let (start, end) = if f.side.is_some() {
        ("Front", "Back")
    } else {
        ("Left", "Right")
    };
    choice(
        ui,
        "Position",
        &mut f.placement,
        &[
            (Placement::Fill, "Fill"),
            (Placement::Left, start),
            (Placement::Center, "Center"),
            (Placement::Right, end),
        ],
    );
}
fn label_wall(ui: &mut Ui, f: &mut crate::bin::Finish) {
    use crate::bin::Wall;
    let mut wall = f.wall();
    choice(
        ui,
        "Wall",
        &mut wall,
        &[
            (Wall::Back, "Back"),
            (Wall::Front, "Front"),
            (Wall::Left, "Left"),
            (Wall::Right, "Right"),
        ],
    );
    f.set_wall(wall);
}

pub(crate) fn grid_shelf(ui: &mut Ui, bin: &mut Bin) {
    let spans = bin.half_units();
    let f = &mut bin.finish;
    label_wall(ui, f);
    let axis = f.axis();
    let divisions = [bin.columns, bin.rows][axis];
    let available = spans[axis] / 2;
    if f.label == Label::Snap && divisions > 1 {
        let can_repeat = available >= divisions;
        if !can_repeat {
            f.per_slot = false;
        }
        ui.add_enabled_ui(can_repeat, |ui| {
            choice(
                ui,
                "Slots",
                &mut f.per_slot,
                &[
                    (false, "Shared"),
                    (true, if axis == 0 { "Each column" } else { "Each row" }),
                ],
            );
        });
        if !can_repeat {
            ui.small("Each slot needs at least 1 U along the wall.");
        }
    } else {
        f.per_slot = false;
    }
    let max_units = (available / f.slots(bin.columns, bin.rows)).max(1);
    f.units = f.units.min(max_units);
    shelf_position(ui, f);
    if f.label == Label::Snap || f.placement != Placement::Fill {
        stepper(ui, "Label width (U)", &mut f.units, max_units);
    }
}

pub(crate) fn hf_details(ui: &mut Ui, b: &mut Bin) {
    let solid = tool_editor(ui, b);
    if !solid {
        let h = b.hf.as_mut().unwrap();
        section(
            ui,
            "Interior",
            format!("{} × {} sections", b.columns, b.rows),
            |ui| {
                ui.columns(2, |cols| {
                    stepper(&mut cols[0], "Columns", &mut b.columns, 10);
                    stepper(&mut cols[1], "Rows", &mut b.rows, 10);
                });
                let mut scoop = h.scoop > 0.;
                toggle(ui, "Finger scoop", &mut scoop);
                if scoop {
                    if h.scoop == 0. {
                        h.scoop = 5.;
                    }
                    number(ui, "Radius (mm)", &mut h.scoop, 5.0..=40., 0.5);
                } else {
                    h.scoop = 0.;
                }
            },
        );
        let before = b.clone();
        let h = b.hf.as_mut().unwrap();
        let f = &mut b.finish;
        section(ui, "Label shelf", format!("{:?}", f.label), |ui| {
            choice(
                ui,
                "Type",
                &mut f.label,
                &[
                    (Label::None, "None"),
                    (Label::Snap, "Snap labels"),
                    (Label::Adhesive, "Adhesive labels"),
                ],
            );
            if f.label == Label::None {
                if before.finish.label != Label::None {
                    f.set_wall(crate::bin::Wall::Back);
                }
                return;
            }
            label_wall(ui, f);
            if (f.label != before.finish.label || f.wall() != before.finish.wall())
                && h.parameters(Bin {
                    finish: *f,
                    ..before
                })
                .is_err()
            {
                h.distribution = Distribution::One;
                if f.label == Label::Snap {
                    h.snap_tenths = 5;
                } else {
                    h.tape_length = None;
                    h.tape_width = Some(6.);
                }
            }
            choice(
                ui,
                "Layout",
                &mut h.distribution,
                &[
                    (Distribution::One, "Shared"),
                    (
                        Distribution::Columns,
                        if f.axis() == 0 {
                            "Each column"
                        } else {
                            "Each row"
                        },
                    ),
                    (
                        Distribution::Rows,
                        if f.axis() == 0 {
                            "Each row"
                        } else {
                            "Each column"
                        },
                    ),
                    (Distribution::Each, "Each compartment"),
                ],
            );
            shelf_position(ui, f);
            if f.label == Label::Snap {
                let mut units = f64::from(h.snap_tenths) / 10.;
                number(ui, "Label width (U)", &mut units, 0.5..=8., 0.1);
                h.snap_tenths = (units * 10.).round() as u8;
            } else {
                let mut width = h.tape_width.unwrap_or(f64::from(f.tape));
                number(ui, "Tape width (mm)", &mut width, 1.0..=36., 0.1);
                if width != f64::from(f.tape) {
                    h.tape_width = Some(width);
                } else {
                    h.tape_width = None;
                }
                if f.placement != Placement::Fill {
                    let mut fixed = h.tape_length.is_some();
                    toggle(ui, "Set tape length", &mut fixed);
                    if fixed {
                        number(
                            ui,
                            "Length (mm)",
                            h.tape_length.get_or_insert(5.),
                            5.0..=440.,
                            0.1,
                        );
                    } else {
                        h.tape_length = None;
                    }
                }
            }
            number(ui, "Angle (°)", &mut h.slope, 45.0..=60., 1.);
        });
    }
    let h = b.hf.as_mut().unwrap();
    ui.collapsing("Case fit and walls", |ui| {
        number(ui, "Width pitch (mm)", &mut h.pitch_x, 36.0..=44., 0.05);
        number(ui, "Depth pitch (mm)", &mut h.pitch_y, 50.0..=60., 0.05);
        number(ui, "Height (mm)", &mut h.height, 20.0..=105., 0.05);
        number(ui, "Draft (°)", &mut h.draft, 0.0..=3., 0.01);
        let mut floor = h.floor();
        number(ui, "Walls and dividers (mm)", &mut h.wall, 0.8..=2.4, 0.05);
        number(ui, "Floor (mm)", &mut floor, 1.0..=2.4, 0.05);
        h.set_floor(floor);
        number(ui, "Rim (mm)", &mut h.reinforcement, 0.0..=1.2, 0.05);
        number(ui, "Width gap (mm)", &mut h.gap, 0.1..=8., 0.05);
        number(ui, "Depth gap (mm)", &mut h.gap_y, 0.1..=8., 0.05);
    });
}

pub(crate) fn grid_details(ui: &mut Ui, bin: &mut Bin) {
    if tool_editor(ui, bin) {
        return;
    }
    bin.columns = bin.columns.min(bin.width);
    bin.rows = bin.rows.min(bin.depth);

    section(
        ui,
        "Interior",
        format!("{} × {} sections", bin.columns, bin.rows),
        |ui| {
            ui.columns(2, |cols| {
                stepper(&mut cols[0], "Columns", &mut bin.columns, bin.width);
                stepper(&mut cols[1], "Rows", &mut bin.rows, bin.depth);
            });
            toggle(ui, "Finger scoop", &mut bin.scoop);
        },
    );
    section(ui, "Label shelf", format!("{:?}", bin.finish.label), |ui| {
        let f = &mut bin.finish;
        let previous = f.label;
        choice(
            ui,
            "Type",
            &mut f.label,
            &[
                (Label::None, "None"),
                (Label::Snap, "Snap labels"),
                (Label::Adhesive, "Adhesive labels"),
            ],
        );
        if f.label == Label::None {
            if previous != Label::None {
                f.set_wall(crate::bin::Wall::Back);
            }
            f.per_slot = false;
            f.units = f.units.min(bin.width);
            return;
        }
        grid_shelf(ui, bin);
        let across = 1 - bin.finish.axis();
        let max_tape = (bin.height * 7).saturating_sub(10).min(
            (u16::from(bin.half_units()[across]) * 21 / u16::from([bin.columns, bin.rows][across]))
                .saturating_sub(14)
                .min(36) as u8,
        );
        let f = &mut bin.finish;
        if previous != Label::Adhesive && f.label == Label::Adhesive {
            f.tape = f.tape.min(max_tape);
        }
        if f.label == Label::Adhesive {
            stepper(ui, "Tape width (mm)", &mut f.tape, 36);
            ui.small(format!("Maximum for this bin  ·  {max_tape} mm"));
        }
    });
}
pub(crate) fn base_and_rim(ui: &mut Ui, bin: &mut Bin) {
    section(
        ui,
        "Base and rim",
        format!("{:?} lip", bin.finish.lip),
        |ui| {
            choice(
                ui,
                "Stacking lip",
                &mut bin.finish.lip,
                &[
                    (Lip::Standard, "Standard"),
                    (Lip::Reduced, "Reduced"),
                    (Lip::Minimum, "Minimum"),
                    (Lip::None, "None"),
                ],
            );
            if bin.finish.lip != Lip::None {
                toggle(ui, "Anti-slide notches", &mut bin.finish.notches);
            }
            toggle(ui, "Magnet pockets  ·  6.5 × 2.4 mm", &mut bin.magnets);
            toggle(ui, "Screw holes  ·  3 × 6 mm", &mut bin.screws);
        },
    );
}

fn inline_label(ui: &mut Ui, history: &mut crate::project::History) -> Result<(), String> {
    let mut include = history.project().bin_label.is_some();
    if ui
        .checkbox(&mut include, "Make a label with this bin")
        .changed()
        && !include
    {
        return history.set_bin_label(None);
    }
    if !include {
        return Ok(());
    }
    let (mut label, count) = crate::labels::Label::for_bin(history.project())?;
    if history.project().bin_label.is_none() {
        history.set_bin_label(Some(label.clone()))?;
    }
    let mut individual = history
        .project()
        .slot_labels
        .as_ref()
        .is_some_and(|s| s.individual);
    if (count > 1 || history.project().slot_labels.is_some())
        && ui
            .checkbox(&mut individual, "Customize each label")
            .changed()
    {
        let mut slots =
            history
                .project()
                .slot_labels
                .clone()
                .unwrap_or_else(|| crate::project::SlotLabels {
                    individual: true,
                    paused: None,
                    designs: vec![label.clone(); usize::from(count)],
                });
        slots.individual = individual;
        history.set_slots(slots)?;
    }
    let mut index = 0;
    if individual {
        let labels = crate::labels::Label::bin_designs(history.project())?;
        let bin = &history.project().bin;
        let key = ui.scope_id().with(("bin-label-index", bin.hf.is_some()));
        index = ui
            .data(|d| d.get_temp::<usize>(key))
            .unwrap_or_default()
            .min(labels.len() - 1);
        // Slot order follows the grid viewed from above, starting at the front left.
        let (cols, rows) = if let Some(h) = bin.hf {
            let (along, across) = if bin.finish.side.is_some() {
                (bin.rows, bin.columns)
            } else {
                (bin.columns, bin.rows)
            };
            let a = if matches!(h.distribution, Distribution::Each | Distribution::Columns) {
                along
            } else {
                1
            };
            let b = if matches!(h.distribution, Distribution::Each | Distribution::Rows) {
                across
            } else {
                1
            };
            if bin.finish.side.is_some() {
                (b, a)
            } else {
                (a, b)
            }
        } else if bin.finish.side.is_some() {
            (1, bin.rows)
        } else {
            (bin.columns, 1)
        };
        let caption = |i: usize| {
            let l = &labels[i];
            let name = if l.marked() { l.title() } else { "Blank" };
            let col = i % usize::from(cols) + 1;
            let row = i / usize::from(cols) + 1;
            let slot = if cols > 1 && rows > 1 {
                format!("R{row} C{col}")
            } else if rows > 1 {
                format!("Row {row}")
            } else {
                format!("Column {col}")
            };
            let mut title = name.chars().take(18).collect::<String>();
            if title.len() < name.len() {
                title.push('…');
            }
            format!("{slot}  ·  {title}")
        };
        let caption_id = ui.small("Label slot").id;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(index > 0, egui::Button::new("‹"))
                .on_hover_text("Previous label")
                .clicked()
            {
                index -= 1;
            }
            egui::ComboBox::from_id_salt(key)
                .width((ui.available_width() - 42.).max(90.))
                .selected_text(caption(index))
                .show_ui(ui, |ui| {
                    for i in 0..labels.len() {
                        ui.selectable_value(&mut index, i, caption(i));
                    }
                })
                .response
                .labelled_by(caption_id);
            if ui
                .add_enabled(index + 1 < labels.len(), egui::Button::new("›"))
                .on_hover_text("Next label")
                .clicked()
            {
                index += 1;
            }
        });
        ui.data_mut(|d| d.insert_temp(key, index));
        label = labels[index].clone();
        let done = labels.iter().filter(|l| l.marked()).count();
        let order = if cols > 1 && rows > 1 {
            "From front left"
        } else if rows > 1 {
            "Front to back"
        } else {
            "Left to right"
        };
        ui.weak(format!("{order}   ·   {done} of {count} marked"));
    }
    let before = label.clone();
    let [width, height, _] = label.size();
    if !individual {
        ui.weak(format!("Quantity {count} · {width:.1} × {height} mm"));
    }
    ui.small("Add to queue includes the labels. Direct export saves only the bin.");
    ui.push_id(("bin-label", individual, index), |ui| {
        label.marking_controls(ui)
    });
    if !label.marked() {
        ui.weak("Enter text or select a symbol before adding to the queue.");
    }
    if label != before {
        if individual {
            let mut slots = history.project().slot_labels.clone().unwrap();
            if slots.designs.len() < usize::from(count) {
                slots.designs.resize(
                    usize::from(count),
                    history.project().bin_label.clone().unwrap(),
                );
            }
            slots.designs[index] = label;
            history.set_slots(slots)?;
        } else {
            history.set_bin_label(Some(label))?;
        }
    }
    Ok(())
}

#[test]
fn inline_bin_label_is_optional_and_undoable() {
    use crate::project::History;
    use egui_kittest::{Harness, kittest::Queryable};
    let mut history = History::default();
    history.edit(history.revision(), Bin::web_preset()).unwrap();
    let mut h = Harness::new_ui_state(|ui, state| inline_label(ui, state).unwrap(), history);
    h.run();
    assert!(h.state().project().bin_label.is_none());
    h.get_by_label("Make a label with this bin").click();
    h.run();
    h.get_by_label("Fastener symbol").click();
    h.run();
    assert!(h.state().project().bin_label.as_ref().unwrap().marked());
    h.get_by_label("Raised").click();
    h.run();
    assert!(!h.state().project().bin_label.as_ref().unwrap().flush());
    h.get_by_label("Multicolor").click();
    h.run();
    assert!(h.state().project().bin_label.as_ref().unwrap().flush());
    h.get_by_label("Make a label with this bin").click();
    h.run();
    assert!(h.state().project().bin_label.is_none());
    h.state_mut().undo();
    assert!(h.state().project().bin_label.as_ref().unwrap().marked());
}

#[test]
fn customize_two_bin_slots_independently() {
    use crate::project::History;
    use egui_kittest::{Harness, kittest::Queryable};
    let mut b = Bin::web_preset();
    b.columns = 2;
    b.finish.per_slot = true;
    let mut history = History::default();
    history.edit(history.revision(), b).unwrap();
    let mut h = Harness::new_ui_state(|ui, state| inline_label(ui, state).unwrap(), history);
    h.run();
    for name in [
        "Make a label with this bin",
        "Customize each label",
        "Fastener symbol",
        "›",
    ] {
        h.get_by_label(name).click();
        h.run();
    }
    let designs = crate::labels::Label::bin_designs(h.state().project()).unwrap();
    assert!(designs[0].marked() && !designs[1].marked());
    h.get_by_label("Fastener symbol").click();
    h.run();
    h.get_by_label("‹").click();
    h.run();
    h.get_by_label("Fastener symbol").click();
    h.run();
    let designs = crate::labels::Label::bin_designs(h.state().project()).unwrap();
    assert!(!designs[0].marked() && designs[1].marked());
}

#[test]
fn changing_hf_walls_keeps_the_floor() {
    use egui_kittest::{Harness, kittest::Queryable};
    let mut b = crate::hf::Case::Medium.bin();
    b.hf.as_mut().unwrap().wall = 1.6;
    let mut h = Harness::builder()
        .with_size(egui::vec2(300., 760.))
        .build_ui_state(|ui, b| hf_details(ui, b), b);
    h.get_by_label("Case fit and walls").click();
    h.run();
    h.get_by_label("Walls and dividers (mm)").click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text("0.8".into()));
    h.key_press(egui::Key::Enter);
    h.run();
    let hf = h.state().hf.unwrap();
    assert_eq!((hf.wall, hf.floor()), (0.8, 1.6));
    h.state().validate().unwrap();
}
