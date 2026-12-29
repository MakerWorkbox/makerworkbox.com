use crate::{
    Desktop, Tab,
    bin::Bin,
    hf::Case,
    layout::{Layout, Region, Section, Tile},
    preview::{Preview, Request},
};
use eframe::egui::{
    self, Align2, Button, Color32, DragValue, FontId, Rect, Sense, Stroke, StrokeKind, Ui, vec2,
};
use workbox_cad_ui::{
    SolidView,
    theme::{accent, primary},
};

mod cabinet;
mod interior;
mod resize;
mod top_view;
mod views;
use views::{Mode, Split};
#[derive(Default)]
pub struct Planner {
    cabinet: cabinet::Panel,
    interior: bool,
    confirm_replace: bool,
    selected: Option<usize>,
    reveal_editor: bool,
    drag: Option<(Section, u8, u8, Option<usize>)>,
    mode: Mode,
    split: Split,
    moving: bool,
    half_snap: bool,
    footprint: Option<u64>,
    resize: Option<resize::Drag>,
    bin_panel: bool,
    placement_error: Option<String>,
    worker: Option<Preview>,
    requested: Option<u64>,
    view: SolidView,
    displayed: Option<u64>,
    failure: Option<String>,
    dimensions: Option<(f64, f64, u8)>,
}
impl Planner {
    pub fn with_split(mut self, split: bool) -> Self {
        if split {
            self.mode = Mode::Split;
        }
        self
    }
    pub fn new(preview: bool) -> Self {
        Self {
            mode: if preview { Mode::Model } else { Mode::Layout },
            ..Default::default()
        }
    }
    pub fn clear_selection(&mut self) {
        self.footprint = None;
        self.cabinet = Default::default();
        self.selected = None;
        self.resize = None;
        self.bin_panel = false;
        self.reveal_editor = false;
        self.drag = None;
        self.moving = false;
        self.placement_error = None;
        self.dimensions = None;
    }
    pub fn pending_size(&self, layout: &Layout) -> bool {
        !self.interior
            && self
                .dimensions
                .is_some_and(|draft| draft != (layout.width, layout.depth, layout.height))
    }
    pub fn ready(&self) -> bool {
        self.mode == Mode::Layout || (self.displayed.is_some() && self.displayed == self.requested)
    }

    fn setup(&mut self, ui: &mut Ui, p: &mut Layout, current: Bin) -> Result<(), String> {
        if !self.interior {
            let mut system = p.case;
            let id = ui.label("Layout system").id;
            egui::ComboBox::from_id_salt("case-system")
                .width(ui.available_width())
                .selected_text(system.map_or("Gridfinity drawer", Case::name))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut system, None, "Gridfinity drawer");
                    for c in [Case::Medium, Case::Legacy, Case::Large] {
                        ui.selectable_value(&mut system, Some(c), c.name());
                    }
                })
                .response
                .labelled_by(id);
            if system != p.case {
                if !p.tiles.is_empty() {
                    return Err("Clear the layout before changing systems.".into());
                }
                *p = system.map_or_else(Layout::default, Layout::for_case);
                self.clear_selection();
            }
        }
        if !p.tiles.is_empty() && ui.button("Clear layout").clicked() {
            p.tiles.clear();
            if p.legacy_hf() {
                p.width = 10.;
                p.depth = 4.;
            }
            self.clear_selection();
        }
        if p.legacy_hf() {
            ui.label("This older layout extends beyond the 10 × 4 grid. Repack the bins to fit the case.");
            if ui.button("Repack into HF case").clicked() {
                *p = p.fit_hf()?;
                self.clear_selection();
            }
        } else if p.case.is_some() {
            let [w, d] = p.area();
            ui.strong("10 × 4 main grid");
            ui.small(format!("{w:.1} × {d:.1} mm overall"));
            ui.small("The two 2 × 2 front sections rotate bins 90° beside the handle.");
        } else if !self.interior {
            let (w, d, h) = self.dimensions.get_or_insert((p.width, p.depth, p.height));
            crate::shell::section(ui, "Drawer dimensions");
            ui.columns(2, |col| {
                for (ui, (label, v, edges)) in col.iter_mut().zip([
                    ("Width (mm)", &mut *w, [1, 3]),
                    ("Depth (mm)", &mut *d, [0, 2]),
                ]) {
                    let id = ui.label(label).id;
                    ui.add_sized(
                        [ui.available_width(), 30.],
                        DragValue::new(v)
                            .range(
                                42.0..=1049.99
                                    + 21.
                                        * edges.into_iter().filter(|&i| p.half_edges[i]).count()
                                            as f64,
                            )
                            .speed(0.5),
                    )
                    .labelled_by(id);
                }
            });
            ui.horizontal(|ui| {
                let id = ui.label("New bins (U)").id;
                ui.add(DragValue::new(h).range(3..=20)).labelled_by(id);
                if ui.button("Apply size").clicked() {
                    p.width = *w;
                    p.depth = *d;
                    p.height = *h;
                }
            });
            crate::shell::section(ui, "Half cells (21 mm)");
            ui.horizontal_wrapped(|ui| {
                for (on, label) in p
                    .half_edges
                    .iter_mut()
                    .zip(["Back", "Right", "Front", "Left"])
                {
                    ui.checkbox(on, label);
                }
            });
            if p.half_edges.contains(&true) {
                ui.small("Shaded edges are for drawers without a baseplate. GridClick borders are solid.");
            }
            let [cols, rows] = p.grid();
            let [usable_w, usable_d] = p.usable();
            ui.small(format!(
                "42 mm grid  ·  {:.2} × {:.2} mm left over",
                usable_w - f64::from(cols) * 42.,
                usable_d - f64::from(rows) * 42.
            ));
            if !p.tiles.is_empty() {
                let mut picked = None;
                ui.menu_button("Fit grid to bins", |ui| {
                    if (*w, *d, *h) != (p.width, p.depth, p.height) {
                        ui.label("Apply the size changes first.");
                        return;
                    }
                    let options = p.proposals();
                    if options.is_empty() {
                        ui.label("No arrangement fits within 12 × 12 cells.");
                    }
                    for (label, next) in options {
                        let [x, y] = next.grid();
                        if ui
                            .button(format!(
                                "{label}  ·  {x} × {y}  ·  {} × {} mm",
                                next.width, next.depth
                            ))
                            .clicked()
                        {
                            picked = Some(next);
                            ui.close();
                        }
                    }
                });
                if let Some(next) = picked {
                    *p = next;
                    self.dimensions = None;
                }
            }
        }
        ui.separator();
        crate::shell::section(ui, "Place a bin");
        if let Some(case) = p.case
            && !p.legacy_hf()
            && let Some(mask) = crate::sidebar::hf_picker::draw(
                ui,
                case,
                None,
                p.blocked(None),
                &mut self.footprint,
            )
        {
            self.selected = Some(p.add(crate::hf::shape::tile(case, mask))?);
            self.moving = false;
        }
        if self.footprint.is_some() {
            self.moving = false;
            return Ok(());
        }
        if p.case.is_none()
            && let Some(span) = crate::sidebar::grid_half_sizes(ui, None)
        {
            let mut bin = p.new_bin(1, 1);
            bin.set_half_units(span);
            self.selected = Some(p.add(Tile::new(0, 0, bin))?);
            self.half_snap = true;
            self.moving = false;
        }
        ui.horizontal_wrapped(|ui| {
            if p.case.is_some_and(Case::offers_half_depth)
                && ui
                    .button("Add half bin · 1 × 0.5")
                    .on_hover_text("Half the long edge of one HF cell")
                    .clicked()
            {
                let mut b = p.new_bin(1, 1);
                b.half[1] = true;
                self.selected = Some(p.add(Tile::new(0, 0, b))?);
                self.half_snap = true;
                self.moving = false;
            }
            if ui.button("Add 1 × 1").clicked() {
                self.selected = Some(p.add(Tile::new(0, 0, p.new_bin(1, 1)))?);
                self.moving = false;
            }
            if ui
                .add_enabled(
                    current.hf.map(|h| h.case) == p.case,
                    Button::new(if let Some(mask) = current.shape {
                        format!("Add current · {} cells", mask.count_ones())
                    } else {
                        format!(
                            "Add current {} × {}",
                            current.units()[0],
                            current.units()[1]
                        )
                    }),
                )
                .on_disabled_hover_text("Choose the matching system in Bins first.")
                .clicked()
            {
                self.selected = Some(p.add(Tile::new(0, 0, current))?);
                self.moving = false;
            }
            Ok::<(), String>(())
        })
        .inner?;
        Ok(())
    }
    fn edit(&mut self, ui: &mut Ui, p: &mut Layout) -> Result<(), String> {
        let Some(i) = self.selected.filter(|i| *i < p.tiles.len()) else {
            ui.label("Select a bin to change its size or name.");
            return Ok(());
        };

        if let (Some(case), Some(mask)) = (p.case, p.tiles[i].bin.shape) {
            crate::shell::section(ui, &p.tiles[i].bin.size_label());
            ui.text_edit_singleline(&mut p.tiles[i].name);
            if let Some(next) = crate::sidebar::hf_picker::draw(
                ui,
                case,
                Some(mask),
                p.blocked(Some(i)),
                &mut self.footprint,
            ) {
                p.tiles[i].bin.shape = Some(next);
            }
            if ui.button("Remove").clicked() {
                p.tiles.remove(i);
                self.clear_selection();
            }
            return Ok(());
        }
        let t = &mut p.tiles[i];
        crate::shell::section(ui, &format!("Bin {}  ·  {}", i + 1, t.bin.size_label()));
        let mut copy = false;
        let mut remove = false;
        ui.columns(2, |cols| {
            let action = |ui: &mut Ui, title: &str| {
                ui.add_sized([ui.available_width(), 30.], egui::Button::new(title))
                    .clicked()
            };
            if action(
                &mut cols[0],
                if self.moving { "Cancel move" } else { "Move" },
            ) {
                self.moving = !self.moving;
                self.placement_error = None;
            }
            let hf = t.bin.hf.is_some();
            if cols[1]
                .add_enabled_ui(!hf || !t.bin.half[1], |ui| {
                    action(ui, if hf { "Swap cell counts" } else { "Rotate" })
                })
                .inner
            {
                t.bin.rotate();
            }
            copy = action(&mut cols[0], "Duplicate");
            remove = action(&mut cols[1], "Remove");
        });
        let id = ui.label("Name").id;
        ui.add(
            egui::TextEdit::singleline(&mut t.name)
                .char_limit(60)
                .hint_text("Optional")
                .desired_width(f32::INFINITY),
        )
        .labelled_by(id);
        ui.columns(if t.bin.hf.is_some() { 2 } else { 3 }, |cols| {
            if t.bin.hf.is_some() {
                crate::sidebar::hf_size(cols, &mut t.bin);
            } else {
                crate::sidebar::grid_size(cols, &mut t.bin);
                workbox_cad_ui::theme::stepper(&mut cols[2], "Height (U)", &mut t.bin.height, 20);
            }
        });
        if t.bin.hf.is_none() {
            if let Some(span) = crate::sidebar::grid_half_sizes(ui, Some(t.bin.half_units())) {
                t.bin.set_half_units(span);
                self.half_snap = true;
            }
        } else if crate::sidebar::half_bin_preset(ui, &mut t.bin) {
            self.half_snap = true;
        }
        if self.interior && !crate::sidebar::tool_editor(ui, &mut t.bin) {
            ui.columns(2, |cols| {
                workbox_cad_ui::theme::stepper(
                    &mut cols[0],
                    "Columns",
                    &mut t.bin.columns,
                    t.bin.width,
                );
                workbox_cad_ui::theme::stepper(&mut cols[1], "Rows", &mut t.bin.rows, t.bin.depth);
            });
            let mut snap = t.bin.finish.label == crate::bin::Label::Snap;
            if ui.checkbox(&mut snap, "Snap label holder").changed() {
                t.bin.finish.label = if snap {
                    crate::bin::Label::Snap
                } else {
                    crate::bin::Label::None
                };
            }
            if snap {
                crate::sidebar::grid_shelf(ui, &mut t.bin);
            } else if t.bin.finish.label == crate::bin::Label::None {
                if t.bin.finish.side.is_some() {
                    t.bin.finish.set_wall(crate::bin::Wall::Back);
                }
                t.bin.finish.per_slot = false;
                t.bin.finish.units = 1;
            }
        } else if !self.interior {
            if t.bin.hf.is_some() {
                crate::sidebar::hf_details(ui, &mut t.bin);
            } else {
                crate::sidebar::grid_details(ui, &mut t.bin);
                crate::sidebar::base_and_rim(ui, &mut t.bin);
            }
        }
        if remove || copy {
            self.moving = false;
        }
        if remove {
            p.tiles.remove(i);
            self.clear_selection();
        } else if copy {
            self.selected = Some(p.add(p.tiles[i].clone())?);
        }
        Ok(())
    }

    fn board(&mut self, ui: &mut Ui, p: &mut Layout) {
        let regions = p.regions();
        let [width, depth] = p.area();
        let space = ui.available_size();
        let scale = (space.x / width as f32)
            .min(space.y / depth as f32)
            .max(0.001);
        let (area, response) = ui.allocate_exact_size(space, Sense::click_and_drag());
        let board = Rect::from_center_size(area.center(), vec2(width as f32, depth as f32) * scale);
        let point = |x: f64, y: f64| board.min + vec2(x as f32, y as f32) * scale;
        let pick = |pos: egui::Pos2| {
            let v = (pos - board.min) / scale;
            regions.iter().find_map(|r| {
                let [x, y] = r.pick([f64::from(v.x), f64::from(v.y)])?;
                Some((r.section, x, y))
            })
        };
        let tile_at =
            |p: &Layout, section, x, y| p.tiles.iter().position(|t| t.covers(section, x, y));
        if self.footprint.is_none()
            && !self.moving
            && response.drag_started()
            && let Some((section, x, y)) = ui.input(|i| i.pointer.press_origin()).and_then(pick)
            && let Some([sx, sy]) = self.snap(p, section, x, y)
        {
            let hit = tile_at(p, section, x, y);
            if !hit.is_some_and(|i| p.tiles[i].bin.shape.is_some()) {
                self.drag = Some((section, sx, sy, hit));
            }
        }
        let cursor = response.interact_pointer_pos().and_then(pick);
        if response.clicked()
            && let Some((section, x, y)) = cursor
        {
            self.placement_error = self.choose(p, section, x, y).err();
            ui.ctx().request_repaint();
        }
        let mut ghost = None;
        if let Some((start, sx, sy, index)) = self.drag
            && let Some((section, x, y)) = cursor
            && let Some([x, y]) = self.snap(p, section, x, y)
            && (start == section || index.is_some())
        {
            let mut trial = p.clone();
            let i = if let Some(i) = index {
                let Some(t) = trial.tiles.get_mut(i) else {
                    self.drag = None;
                    return;
                };
                if start != section {
                    t.section = section;
                    t.set_start([x, y]);
                } else {
                    let origin = t.start();
                    let moved = [0, 1].map(|axis| {
                        let delta = i16::from([x, y][axis]) - i16::from([sx, sy][axis]);
                        u8::try_from(i16::from(origin[axis]) + delta).unwrap_or(255)
                    });
                    t.set_start(moved);
                }
                i
            } else {
                let [dx, dy] = self.steps(p, section);
                trial.tiles.push(Self::draw_tile(
                    p,
                    section,
                    [x.min(sx), y.min(sy)],
                    [sx.abs_diff(x) + dx, sy.abs_diff(y) + dy],
                ));
                trial.tiles.len() - 1
            };
            let valid = trial.validate();
            if response.drag_stopped() {
                self.placement_error = valid.err();
                if self.placement_error.is_none() {
                    *p = trial;
                    self.selected = Some(i);
                }
            } else {
                ghost = Some((trial.tiles[i].clone(), valid.is_ok()));
            }
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.drag = None;
        }
        let paint = ui.painter_at(board);
        let stroke = ui.visuals().window_stroke;
        if p.case.is_none() {
            paint.rect_stroke(board, 0, stroke, StrokeKind::Inside);
            let [north, east, south, west] = p.half_edges;
            let [cols, rows] = p.grid();
            let spans = |count: u8, low: bool, high: bool| {
                let mut spans = Vec::new();
                if low {
                    spans.push(21.);
                }
                spans.extend(std::iter::repeat_n(42., usize::from(count)));
                if high {
                    spans.push(21.);
                }
                spans
            };
            let xs = spans(cols, west, east);
            let [left, back] = regions[0].origin;
            let mut y = back - if north { 21. } else { 0. };
            for h in spans(rows, north, south) {
                let mut x = left - if west { 21. } else { 0. };
                for &w in &xs {
                    if w == 21. || h == 21. {
                        paint.rect(
                            Rect::from_min_max(point(x, y), point(x + w, y + h)).shrink(1.),
                            3,
                            accent(ui).gamma_multiply(0.18),
                            stroke,
                            StrokeKind::Inside,
                        );
                    }
                    x += w;
                }
                y += h;
            }
        }
        let region_rect = |r: &Region, x: u8, y: u8| {
            Rect::from_min_size(
                point(
                    r.origin[0] + f64::from(x) * r.pitch[0],
                    r.origin[1] + f64::from(y) * r.pitch[1],
                ),
                vec2(r.pitch[0] as f32, r.pitch[1] as f32) * scale,
            )
        };
        for r in &regions {
            for y in 0..r.cells[1] {
                for x in 0..r.cells[0] {
                    let cell = region_rect(r, x, y);
                    let [dx, dy] = self.steps(p, r.section);
                    if dy == 1 {
                        paint.line_segment([cell.left_center(), cell.right_center()], stroke);
                    }
                    if dx == 1 {
                        paint.line_segment([cell.center_top(), cell.center_bottom()], stroke);
                    }
                    paint.rect(
                        cell.shrink(1.),
                        4,
                        ui.visuals().faint_bg_color,
                        stroke,
                        StrokeKind::Inside,
                    );
                }
            }
        }
        if regions.len() == 3 {
            paint.text(
                point(width / 2., depth - regions[1].pitch[1]),
                Align2::CENTER_CENTER,
                "Handle",
                FontId::proportional(14.),
                ui.visuals().weak_text_color(),
            );
        }
        let bounds = |t: &Tile| {
            let Some(r) = regions.iter().find(|r| r.section == t.section) else {
                return Rect::NOTHING;
            };
            let [x, y, w, d] = r.rect(t);
            Rect::from_min_max(point(x, y), point(x + w, y + d)).shrink(2.)
        };
        let hovered =
            if self.footprint.is_none() && self.drag.is_none() && ui.rect_contains_pointer(board) {
                ui.input(|i| i.pointer.hover_pos())
                    .and_then(pick)
                    .and_then(|(section, x, y)| tile_at(p, section, x, y))
            } else {
                None
            };
        let mut remove = None;
        for (i, t) in p.tiles.iter().enumerate() {
            if !regions.iter().any(|r| r.section == t.section) {
                continue;
            }
            let r = bounds(t);
            let selected = self.selected == Some(i);
            let color = if selected {
                accent(ui)
            } else {
                let [r, g, b] = crate::layout::tile_color(i);
                Color32::from_rgb(r, g, b)
            };
            if let (Some(mask), Some(h)) = (t.bin.shape, t.bin.hf) {
                for c in crate::hf::shape::cells(h.case, mask) {
                    let [x, y, w, d] = c.rect;
                    paint.rect(
                        Rect::from_min_max(point(x, y), point(x + w, y + d)).shrink(1.),
                        3,
                        color.gamma_multiply(0.6),
                        egui::Stroke::new(1., color),
                        egui::StrokeKind::Inside,
                    );
                }
                continue;
            }
            top_view::draw(ui, &paint, t, r, color, selected);
            if !self.moving && hovered == Some(i) {
                match top_view::actions(ui, r, i) {
                    Some(top_view::Action::Customize) => {
                        self.selected = Some(i);
                        self.reveal_editor = true;
                        ui.ctx().request_repaint();
                    }
                    Some(top_view::Action::Delete) => remove = Some(i),
                    None => {}
                }
            }
        }
        if let (Some(mask), Some(case)) = (self.footprint, p.case) {
            for c in crate::hf::shape::cells(case, mask) {
                let [x, y, w, d] = c.rect;
                paint.rect_filled(
                    Rect::from_min_max(point(x, y), point(x + w, y + d)).shrink(1.),
                    3,
                    accent(ui).gamma_multiply(0.65),
                );
            }
        }
        if let Some(i) = remove {
            p.tiles.remove(i);
            self.selected = self.selected.and_then(|s| {
                if s == i {
                    None
                } else {
                    Some(s - usize::from(s > i))
                }
            });
        }
        if let Some((t, valid)) = ghost {
            let color = if valid {
                accent(ui)
            } else {
                ui.visuals().error_fg_color
            };
            paint.rect(
                bounds(&t),
                6,
                color.gamma_multiply(0.4),
                Stroke::new(2., color),
                StrokeKind::Inside,
            );
        }
    }
}

impl Desktop {
    pub fn layout_ui(&mut self, ui: &mut Ui, frame: &eframe::Frame) {
        if self.history.project().interior.is_none() && self.planner.interior {
            self.planner = Planner::default();
        }
        crate::shell::tools(ui, self.mark.id(), crate::Tab::Layout, |ui| {
            if self.history.project().interior.is_some() {
                let interior = crate::shell::tab_strip(
                    ui,
                    224.,
                    &["Drawer / HF", "Case interior"],
                    usize::from(self.planner.interior),
                ) == 1;
                if interior != self.planner.interior {
                    self.planner = if interior {
                        Planner::interior()
                    } else {
                        Planner::default()
                    };
                }
                if self.planner.interior && ui.button("Return to case").clicked() {
                    self.case.reset();
                    self.tab = Tab::Cases;
                    ui.ctx().request_repaint();
                }
            } else {
                ui.strong(
                    self.history
                        .project()
                        .layout
                        .case
                        .map_or("Gridfinity drawer", Case::name),
                );
            }
            let drawer = &self.history.project().layout;
            if !self.planner.interior
                && drawer.case.is_none()
                && ui
                    .add_enabled(
                        !self.planner.pending_size(drawer),
                        Button::new("Use baseplate"),
                    )
                    .on_hover_text(
                        "Copy the baseplate size, grid alignment, and borders. Keep all bins.",
                    )
                    .on_disabled_hover_text("Apply your drawer dimensions first.")
                    .clicked()
            {
                self.error = self.history.layout_from_baseplate().err();
                if self.error.is_none() {
                    self.planner.clear_selection();
                }
            }
            crate::shell::output_tools(ui, |ui| {
                let p = self.history.project();
                if ui
                    .add_enabled(
                        !self.planner.plan(p).tiles.is_empty(),
                        primary("Add to queue"),
                    )
                    .on_hover_text("Add all bins in this layout to the print queue")
                    .clicked()
                {
                    self.error = self
                        .planner
                        .jobs(p)
                        .and_then(|jobs| self.history.set_jobs(jobs))
                        .err();
                    if self.error.is_none() {
                        self.tab = Tab::Queue;
                        ui.ctx().request_repaint();
                    }
                }
                self.printer_button(ui);
            });
        });
        if self.planner.interior && self.history.project().interior.is_none() {
            self.planner = Planner::default();
        }
        let mut build = false;
        let mut plan = self.planner.plan(self.history.project()).clone();
        let current = self.history.bin();
        let planner = &mut self.planner;
        let canvas = crate::shell::sidebar(ui, "drawer-settings", |ui| {
            let pending = planner.pending_size(&plan);
            let switched = ui
                .add_enabled_ui(!pending, |ui| {
                    planner
                        .cabinet
                        .show(ui, &mut self.history, &mut plan, planner.interior)
                })
                .inner;
            if !switched && plan != *planner.plan(self.history.project()) {
                planner.clear_selection();
            }
            if switched {
                planner.clear_selection();
                planner.interior = false;
                planner.confirm_replace = false;
                plan = self.history.project().layout.clone();
                self.plates = Default::default();
                self.case.reset();
                self.error = None;
                ui.ctx().request_repaint();
            }
            if std::mem::take(&mut planner.reveal_editor) {
                planner.bin_panel = true;
            }

            let label = if planner.interior {
                "Interior"
            } else {
                "Layout"
            };
            let previous_panel = planner.bin_panel;
            planner.bin_panel = crate::shell::tab_strip(
                ui,
                ui.available_width(),
                &[label, "Selected bin"],
                usize::from(planner.bin_panel),
            ) == 1;
            if previous_panel != planner.bin_panel {
                planner.footprint = None;
            }
            egui::ScrollArea::vertical()
                .id_salt(planner.bin_panel)
                .show(ui, |ui| {
                    if !planner.bin_panel {
                        match planner.case_actions(ui, self.history.project(), &mut plan) {
                            Ok(clicked) => build = clicked,
                            Err(e) => self.error = Some(e),
                        }
                        let selected = planner.selected;
                        if let Err(e) = planner.setup(ui, &mut plan, current.clone()) {
                            self.error = Some(e);
                        }
                        if selected != planner.selected {
                            planner.reveal_editor = true;
                            ui.ctx().request_repaint();
                        }
                        return;
                    }
                    let key = (
                        "planner-bin",
                        planner.interior,
                        planner.selected,
                        planner
                            .selected
                            .and_then(|i| plan.tiles.get(i))
                            .map(|t| t.start()),
                    );
                    if let Err(e) = ui.push_id(key, |ui| planner.edit(ui, &mut plan)).inner {
                        self.error = Some(e);
                    }
                    if let Some(i) = planner.selected.filter(|i| *i < plan.tiles.len()) {
                        if ui
                            .add_sized(
                                [ui.available_width(), 30.],
                                egui::Button::new("Copy to bin designer"),
                            )
                            .clicked()
                        {
                            self.error = self
                                .history
                                .edit(self.history.revision(), plan.tiles[i].placed_bin())
                                .err();
                            if self.error.is_none() {
                                self.tab = Tab::Bins;
                                ui.ctx().request_repaint();
                            }
                        }
                        if ui
                            .add_enabled(
                                current.hf.map(|h| h.case) == plan.case,
                                Button::new("Replace with current bin")
                                    .min_size(egui::vec2(ui.available_width(), 30.)),
                            )
                            .on_disabled_hover_text("Choose the matching system in Bins first.")
                            .clicked()
                        {
                            if current.shape.is_some() {
                                plan.tiles[i].section = Section::Main;
                                plan.tiles[i].set_start([1, 1]);
                            }
                            planner.footprint = None;
                            plan.tiles[i].bin = current;
                        }
                    }
                });
        });
        if planner.moving && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            planner.moving = false;
            planner.placement_error = None;
        }
        canvas.show(ui, |ui| {
            let [cols, rows] = plan.grid();
            let used = plan.used_cells();
            ui.horizontal_wrapped(|ui| {
                let modes = [Mode::Model, Mode::Split, Mode::Layout];
                planner.mode = modes[crate::shell::tab_strip(
                    ui,
                    204.,
                    &["3D", "Split", "Layout"],
                    modes.iter().position(|&m| m == planner.mode).unwrap(),
                )];
                if plan.case.is_none() {
                    ui.checkbox(&mut planner.half_snap, "Snap to half cells")
                        .on_hover_text("Draw, move and resize in 21 mm steps.");
                } else if plan.case.is_some_and(Case::offers_half_depth) {
                    ui.checkbox(&mut planner.half_snap,"Snap to half depth").on_hover_text("Draw, move and resize in half-depth steps, including the rotated front corners.");
                }
                if ui.available_width() >= 310. {
                    if plan.legacy_hf() {
                        ui.strong(format!("Legacy grid · {cols} × {rows}"));
                    } else if plan.case.is_some() {
                        ui.strong("10 × 4 + two 2 × 2 sections");
                    } else {
                        ui.strong(format!("{cols} × {rows} whole cells"));
                    }
                }
                ui.label(format!(
                    "{} {}  ·  {used} of {} cells",
                    plan.tiles.len(),
                    if plan.tiles.len() == 1 { "bin" } else { "bins" },
                    plan.capacity()
                ));
            });
            if let Some(e) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            if let Some(e) = &planner.placement_error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            ui.small(if planner.moving {
                "Click the new back-left cell of the bin. Press Esc to cancel."
            } else if planner.resize.is_some() {
                "Release to resize. Press Esc to cancel."
            } else if planner.mode == Mode::Layout {
                "Drag across empty cells to draw a bin. Drag a bin to move it."
            } else if planner.selected.is_some() {
                "Drag a round handle to resize. Drag the background to orbit."
            } else {
                "Click a bin to edit or an empty cell to add. Drag to orbit."
            });
            let (board, model) = planner.split.panes(ui, planner.mode);
            if let Some(rect) = board {
                let mut pane = views::pane(ui, "layout", rect);
                planner.board(&mut pane, &mut plan);
            }
            if model.is_none() {
                planner.resize = None;
            }
            if let Some(rect) = model {
                let mut ui = views::pane(ui, "model", rect);
                let project = self.history.project();
                let rev = self.history.revision();
                planner.refresh(&ui, frame, project, rev);
                if let Some(e) = &planner.failure {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                } else if planner.displayed.is_some() {
                    let current_geometry =
                        planner.displayed == Some(rev) && planner.plan(project) == &plan;
                    let pocket = planner.selected.filter(|&i| {
                        current_geometry
                            && !planner.moving
                            && planner.resize.is_none()
                            && plan.tiles.get(i).is_some_and(|t| t.bin.tools.is_some())
                    });
                    let hit = if let Some(i) = pocket {
                        let tile = &plan.tiles[i];
                        let region = plan
                            .regions()
                            .into_iter()
                            .find(|r| r.section == tile.section)
                            .expect("validated region");
                        let [x, y, w, h] = region.rect(tile);
                        let [width, depth] = plan.area();
                        let base = if planner.interior {
                            project.rugged.as_ref().map_or(0., |c| c.bin_origin_z())
                        } else {
                            0.
                        };
                        let place = crate::tools::gizmo::Placement {
                            center: [x + w / 2. - width / 2., depth / 2. - y - h / 2., base],
                            turned: tile.section != crate::layout::Section::Main,
                        };
                        crate::tools::gizmo::show(
                            &mut ui,
                            &mut planner.view,
                            &mut plan.tiles[i].bin,
                            place,
                            rev,
                            |u, v| self.editor.pick_model_view(u, v),
                        )
                        .0
                    } else {
                        self.editor.pick_model_view(&mut ui, &mut planner.view)
                    };
                    if !current_geometry {
                        ui.painter().text(
                            ui.max_rect().left_top(),
                            Align2::LEFT_TOP,
                            "Updating 3D preview…",
                            FontId::proportional(12.),
                            ui.visuals().text_color(),
                        );
                    }
                    if current_geometry {
                        planner.highlight(&ui, project);
                        if planner.footprint.is_none(){planner.handles(&ui, project, &mut plan, rev);}
                    }
                    if let Some(hit) = hit
                        && current_geometry
                    {
                        planner.resize = None;
                        planner.placement_error = planner.pick_cell(&mut plan, hit.point).err();
                        ui.ctx().request_repaint();
                    }
                } else {
                    ui.spinner();
                    ui.label("Building layout…");
                }
            }
        });
        if build {
            self.error = self.history.build_case().err();
            if self.error.is_none() {
                self.case.reset();
                self.tab = Tab::Cases;
                ui.ctx().request_repaint();
            }
        } else if plan != *planner.plan(self.history.project()) {
            self.error = if planner.interior {
                self.history.set_interior(plan)
            } else {
                self.history.set_layout(plan)
            }
            .err();
            if self.error.is_some() {
                planner.dimensions = None;
            }
            ui.ctx().request_repaint();
        }
    }
}

#[test]
fn click_across_rotated_sections() {
    let mut p = Layout::for_case(Case::Large);
    let mut planner = Planner {
        footprint: Some(0),
        ..Default::default()
    };
    for (section, x, y) in [
        (Section::Left, 1, 1),
        (Section::Left, 3, 1),
        (Section::Left, 1, 3),
        (Section::Left, 3, 3),
        (Section::Main, 1, 7),
        (Section::Main, 3, 7),
        (Section::Main, 5, 7),
    ] {
        planner.choose(&mut p, section, x, y).unwrap();
    }
    let mask = planner.footprint.unwrap();
    assert_eq!(mask, (15u64 << 40) | (7 << 30));
    p.add(crate::hf::shape::tile(Case::Large, mask)).unwrap();
    assert!(planner.choose(&mut p, Section::Left, 2, 2).is_err());
    planner.footprint = None;
    planner.choose(&mut p, Section::Left, 2, 2).unwrap();
    assert_eq!(planner.selected, Some(0));
}

#[test]
fn draw_seven_cells_in_planner() {
    use egui_kittest::{Harness, kittest::Queryable};
    let mut h = Harness::builder()
        .with_context_setup(crate::shell::fonts)
        .with_size(vec2(360., 1200.))
        .build_ui_state(
            |ui, (planner, p)| planner.setup(ui, p, Bin::default()).unwrap(),
            (Planner::default(), Layout::for_case(Case::Medium)),
        );
    h.run();
    h.get_by_label("Draw custom bin").click();
    h.run();
    for name in [
        "Front left · 1 × 1",
        "Front left · 2 × 1",
        "Front left · 1 × 2",
        "Front left · 2 × 2",
        "Main · 1 × 4",
        "Main · 2 × 4",
        "Main · 3 × 4",
        "Main · 4 × 4",
        "Main · 4 × 4",
    ] {
        h.get_by_label(name).click();
        h.run();
    }
    h.get_by_label("Create bin").click();
    h.run();
    assert_eq!(h.state().1.blocked(None), (15u64 << 40) | (7 << 30));
}

#[test]
fn gridfinity_half_sizes_pack_one_cell() {
    use egui_kittest::{Harness, kittest::Queryable};
    for (label, span, count) in [
        ("0.5 × 1", [1, 2], 2),
        ("1 × 0.5", [2, 1], 2),
        ("0.5 × 0.5", [1, 1], 4),
    ] {
        let plan = Layout {
            width: 42.,
            depth: 42.,
            ..Default::default()
        };
        let mut h = Harness::builder()
            .with_context_setup(crate::shell::fonts)
            .with_size(vec2(320., 1300.))
            .build_ui_state(
                |ui, (planner, p)| {
                    if planner.selected.is_some() {
                        planner.edit(ui, p).unwrap();
                    } else {
                        planner.setup(ui, p, Bin::default()).unwrap();
                    }
                },
                (Planner::default(), plan),
            );
        h.run();
        for i in 0..count {
            h.get_by_label(label).click();
            h.run();
            assert!(h.state().0.half_snap);
            assert_eq!(h.state().1.tiles[i].bin.half_units(), span);
            h.state_mut().0.clear_selection();
            h.run();
        }
        let p = &h.state().1;
        p.validate().unwrap();
        assert_eq!(p.used_cells(), 1.);
        assert_eq!(p.jobs(&[]).unwrap()[0].bin().unwrap().half_units(), span);
    }
}

#[test]
fn hf_planner_size_actions() {
    use egui_kittest::{Harness, kittest::Queryable};
    for case in [Case::Medium, Case::Legacy, Case::Large] {
        let mut h = Harness::builder()
            .with_context_setup(crate::shell::fonts)
            .with_size(vec2(360., 1200.))
            .build_ui_state(
                |ui, (planner, p)| {
                    if planner.selected.is_some() {
                        planner.edit(ui, p).unwrap();
                    } else {
                        planner.setup(ui, p, Bin::default()).unwrap();
                    }
                },
                (Planner::default(), Layout::for_case(case)),
            );
        h.run();
        let add = "Add half bin · 1 × 0.5";
        let resize = "Half bin · 1 × 0.5";
        assert_eq!(h.query_by_label(add).is_some(), case != Case::Large);
        h.get_by_label("Add 1 × 1").click();
        h.run();
        if case == Case::Large {
            assert!(h.query_by_label(resize).is_none());
            assert_eq!(h.state().1.tiles[0].bin.units(), [1., 1.]);
            continue;
        }
        h.get_by_label(resize).click();
        h.run();
        assert_eq!(h.state().1.tiles[0].bin.units(), [1., 0.5]);
        h.state_mut().0.clear_selection();
        h.run();
        h.get_by_label(add).click();
        h.run();
        let p = &h.state().1;
        assert_eq!(p.tiles[1].start(), [1, 2]);
        assert_eq!(p.used_cells(), 1.);
        p.validate().unwrap();
    }
}

#[test]
fn hf_long_edge_pairs() {
    use crate::project::{Project, open, save};
    let mut engine = scad_engine::Engine::default();
    for case in [Case::Medium, Case::Legacy, Case::Large] {
        let mut p = Layout::for_case(case);
        let mut b = case.bin();
        b.half[1] = true;
        let model = b.render(&mut engine, &|| false).unwrap();
        let scad_engine::Geometry::Solid(m) = model.as_ref() else {
            panic!()
        };
        let size = m.bounds().unwrap().size();
        let h = case.preset();
        assert!((size[0] + h.gap - h.pitch_x).abs() < 0.01);
        assert!((2. * (size[1] + h.gap_y) - h.pitch_y).abs() < 0.01);
        for _ in 0..2 {
            p.add(Tile::new(0, 0, b.clone())).unwrap();
        }
        assert_eq!(p.tiles[0].start(), [1, 1]);
        assert_eq!(p.tiles[1].start(), [1, 2]);
        assert_eq!(p.used_cells(), 1.);
        let mut planner = Planner {
            half_snap: true,
            ..Default::default()
        };
        for section in [Section::Left, Section::Right] {
            if case == Case::Large {
                planner.choose(&mut p, section, 1, 1).unwrap();
                assert_eq!(p.tiles.last().unwrap().span(), [2, 2]);
                continue;
            }
            for x in 1..=2 {
                planner.choose(&mut p, section, x, 1).unwrap();
            }
            assert_eq!(p.tiles.last().unwrap().span(), [1, 2]);
        }
        p.validate().unwrap();
        assert_eq!(p.used_cells(), 3.);
        assert!(!p.tiles[1].placed_bin().half_pitch);
        let jobs = p.jobs(&[]).unwrap();
        let project = Project {
            layout: p,
            jobs,
            ..Default::default()
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("hf.mwb");
        save(&path, &project).unwrap();
        assert_eq!(open(&path).unwrap(), project);
        b.half = [true, false];
        assert!(b.validate().is_err());
    }
}

#[test]
fn draw_move_and_reject_overlap() {
    use egui_kittest::Harness;
    let mut h = Harness::builder()
        .with_size(vec2(516., 366.))
        .build_ui_state(
            |ui, (planner, p)| planner.board(ui, p),
            (Planner::default(), Layout::default()),
        );
    let mut drag = |a, b| {
        h.hover_at(a);
        h.run();
        h.drag_at(a);
        h.run();
        h.hover_at(b);
        h.run();
        h.drop_at(b);
        h.run();
        h.state().1.clone()
    };
    let pt = |x: f32, y: f32| egui::pos2(33. + 50. * x, 33. + 50. * y);
    let p = drag(pt(0., 0.), pt(1., 2.));
    assert_eq!(p.tiles, vec![Tile::new(0, 0, Bin::default())]);
    let moved = drag(pt(1., 1.), pt(4., 3.));
    assert_eq!(moved.tiles, vec![Tile::new(3, 2, Bin::default())]);
    assert_eq!(drag(pt(2., 2.), pt(4., 4.)), moved);
}

#[test]
fn draw_and_move_half_bins_in_both_directions() {
    use egui_kittest::Harness;
    let mut h = Harness::builder()
        .with_size(vec2(516., 366.))
        .build_ui_state(
            |ui, (planner, p)| planner.board(ui, p),
            (
                Planner {
                    half_snap: true,
                    ..Default::default()
                },
                Layout::default(),
            ),
        );
    let mut drag = |a, b| {
        h.hover_at(a);
        h.run();
        h.drag_at(a);
        h.run();
        h.hover_at(b);
        h.run();
        h.drop_at(b);
        h.run();
        h.state().1.clone()
    };
    let pt = |x: f32, y: f32| egui::pos2(20. + 25. * x, 20. + 25. * y);
    let p = drag(pt(0., 0.), pt(2., 1.));
    assert_eq!(p.tiles[0].bin.units(), [1.5, 1.]);
    let p = drag(pt(1., 1.), pt(2., 2.));
    assert_eq!(p.regions()[0].rect(&p.tiles[0]), [21., 21., 63., 42.]);
    drag(pt(0., 0.), pt(0., 2.));
    let p = drag(pt(1., 0.), pt(3., 0.));
    assert_eq!(p.tiles.len(), 3);
    assert_eq!(p.tiles[1].bin.units(), [0.5, 1.5]);
    assert_eq!(p.tiles[2].bin.units(), [1.5, 0.5]);
    p.validate().unwrap();
}

#[test]
fn draw_and_move_between_handle_sections() {
    use egui_kittest::Harness;
    let mut h = Harness::builder()
        .with_size(vec2(422., 320.))
        .build_ui_state(
            |ui, (planner, p)| planner.board(ui, p),
            (Planner::default(), Layout::for_case(Case::Medium)),
        );
    let mut drag = |a, b| {
        h.hover_at(a);
        h.run();
        h.drag_at(a);
        h.run();
        h.hover_at(b);
        h.run();
        h.drop_at(b);
        h.run();
        h.state().1.clone()
    };
    let left = egui::pos2(36., 250.);
    let drawn = drag(left, egui::pos2(36., 290.));
    let t = &drawn.tiles[0];
    assert_eq!((t.section, t.bin.width, t.bin.depth), (Section::Left, 2, 1));
    assert_eq!(drag(left, egui::pos2(200., 250.)), drawn);
    let moved = drag(left, egui::pos2(335., 250.));
    assert_eq!(moved.tiles[0].section, Section::Right);
    moved.validate().unwrap();
}

#[test]
fn hover_actions_customize_and_delete_only_the_target_bin() {
    use egui_kittest::{Harness, kittest::Queryable};
    let mut p = Layout::default();
    p.tiles.push(Tile::new(0, 0, Bin::default()));
    let mut second = Bin::web_preset();
    second.columns = 2;
    p.tiles.push(Tile::new(2, 0, second));
    let mut h = Harness::builder()
        .with_size(vec2(516., 366.))
        .build_ui_state(
            |ui, (planner, plan)| planner.board(ui, plan),
            (Planner::default(), p),
        );
    h.hover_at(egui::pos2(150., 33.));
    h.run();
    h.get_by_label("Customize").click();
    h.run();
    assert_eq!(h.state().0.selected, Some(1));
    assert!(h.state().0.reveal_editor);
    h.hover_at(egui::pos2(150., 33.));
    h.run();
    h.get_by_label("Delete").click();
    h.run();
    assert_eq!(h.state().0.selected, None);
    assert_eq!(h.state().1.tiles, [Tile::new(0, 0, Bin::default())]);
}

#[test]
fn selected_bin_uses_the_designer_controls() {
    use egui_kittest::{Harness, kittest::Queryable};
    let mut p = Layout::default();
    p.tiles.push(Tile::new(0, 0, Bin::default()));
    let mut h = Harness::builder()
        .with_context_setup(crate::shell::fonts)
        .with_size(vec2(320., 1200.))
        .build_ui_state(
            |ui, (planner, plan)| planner.edit(ui, plan).unwrap(),
            (
                Planner {
                    selected: Some(0),
                    ..Default::default()
                },
                p,
            ),
        );
    h.run();
    h.get_by_label("Finger scoop").click();
    h.run();
    assert!(h.state().1.tiles[0].bin.scoop);
    h.state().1.validate().unwrap();
}
