use super::*;
use crate::project::Project;
use eframe::egui::{self, DragValue, Ui};
use workbox_cad_ui::theme::primary;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Defaults {
    target: String,
    font: String,
    surface: String,
    text_color: String,
    backward_compatible: bool,
}
impl Default for Defaults {
    fn default() -> Self {
        Self::from(&Label::default())
    }
}
impl From<&Label> for Defaults {
    fn from(l: &Label) -> Self {
        Self {
            target: l.target.clone(),
            font: l.text1.font.clone(),
            surface: l.surface.clone(),
            text_color: l.text_color.clone(),
            backward_compatible: l.backward_compatible,
        }
    }
}
const KEYS: [(&str, &str); 5] = [
    ("target", "Bin system"),
    ("font", "Font"),
    ("surface", "Surface"),
    ("text_color", "Text color"),
    ("backward_compatible", "Grooves"),
];
impl Defaults {
    pub fn standard(&self) -> bool {
        self == &Self::default()
    }
    pub fn validate(&self) -> Result<(), String> {
        self.blank().validate()
    }
    pub(super) fn blank(&self) -> Label {
        let mut l = Label::default();
        for (key, _) in KEYS {
            self.apply(&mut l, key);
        }
        l
    }
    fn apply(&self, l: &mut Label, k: &str) {
        l.overrides.retain(|s| s != k);
        match k {
            "target" => l.target.clone_from(&self.target),
            "font" => {
                l.text1.font.clone_from(&self.font);
                l.text2.font.clone_from(&self.font);
            }
            "surface" => l.surface.clone_from(&self.surface),
            "text_color" => l.text_color.clone_from(&self.text_color),
            _ => l.backward_compatible = self.backward_compatible,
        }
    }
    fn custom(&self, l: &Label, k: &str) -> bool {
        l.overrides.iter().any(|s| s == k)
            || match k {
                "target" => l.target != self.target,
                "font" => l.text1.font != self.font || l.text2.font != self.font,
                "surface" => l.surface != self.surface,
                "text_color" => l.text_color != self.text_color,
                _ => l.backward_compatible != self.backward_compatible,
            }
    }
    fn update(&self, before: &Self, rows: &mut [Label], key: &str) {
        for row in rows {
            if !editable(row, key) {
                continue;
            }
            if before.custom(row, key) {
                if !row.overrides.iter().any(|s| s == key) {
                    row.overrides.push(key.into());
                }
            } else {
                self.apply(row, key);
            }
        }
    }
    fn control(&mut self, ui: &mut Ui, key: &str, mixed: bool, label: String) -> bool {
        let mut changed = false;
        match key {
            "text_color" => return color(ui, &mut self.text_color, label),
            "backward_compatible" => {
                return named(ui.checkbox(&mut self.backward_compatible, ""), label).changed();
            }
            _ => {
                let (value, width, choices) = match key {
                    "target" => (
                        &mut self.target,
                        84.,
                        vec![("gridfinity", "Gridfinity"), ("hf", "HF")],
                    ),
                    "surface" => (
                        &mut self.surface,
                        148.,
                        vec![
                            ("flush", "Multicolor (flush)"),
                            ("emboss", "Raised"),
                            ("deboss", "Recessed"),
                        ],
                    ),
                    _ => (
                        &mut self.font,
                        149.,
                        CATALOG
                            .fonts
                            .iter()
                            .map(|s| (s.as_str(), s.as_str()))
                            .collect(),
                    ),
                };
                let name = if mixed {
                    "Mixed fonts"
                } else {
                    choices
                        .iter()
                        .find(|(k, _)| *k == value.as_str())
                        .map_or("", |(_, s)| *s)
                };
                named(
                    egui::ComboBox::from_id_salt(key)
                        .width(width)
                        .selected_text(name)
                        .show_ui(ui, |ui| {
                            for (id, title) in choices {
                                if ui.selectable_label(!mixed && value == id, title).clicked()
                                    && (mixed || value != id)
                                {
                                    *value = id.into();
                                    changed = true;
                                }
                            }
                        })
                        .response,
                    label,
                );
            }
        }
        changed
    }
}
fn editable(l: &Label, key: &str) -> bool {
    match key {
        "target" => l.target != "case",
        "backward_compatible" => l.target != "case" && l.width_u == 1.,
        _ => true,
    }
}
fn named(r: egui::Response, label: String) -> egui::Response {
    r.ctx
        .accesskit_node_builder(r.id, |node| node.set_label(label));
    r
}
pub(super) fn color(ui: &mut Ui, v: &mut String, label: String) -> bool {
    let Ok(n) = u32::from_str_radix(v.trim_start_matches('#'), 16) else {
        return false;
    };
    let mut rgb = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
    if named(ui.color_edit_button_srgb(&mut rgb), label).changed() {
        *v = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
        true
    } else {
        false
    }
}
pub(super) struct Grid {
    pub rows: Vec<Label>,
    pub defaults: Defaults,
    pub start: usize,
    focus: Option<(usize, usize)>,
    pub error: Option<String>,
}
impl Label {
    pub(crate) fn for_bin(p: &Project) -> Result<(Self, u16), String> {
        let b = p.bin.validate()?;
        if b.finish.label != crate::bin::Label::Snap {
            return Err("Select snap labels first.".into());
        }
        let mut base = p
            .bin_label
            .clone()
            .or_else(|| p.slot_labels.as_ref()?.paused.clone())
            .unwrap_or_else(|| p.label_defaults.blank());
        if base.id.is_empty() {
            base.id = "bin-label".into();
        }
        if !base.overrides.iter().any(|k| k == "target") {
            base.overrides.push("target".into());
        }
        let count = if let Some(h) = b.hf {
            base.target = "hf".into();
            base.width_u = f64::from(h.snap_tenths) / 10.;
            let params = h.parameters(b)?;
            (params["labelCols"].as_u64().unwrap() * params["labelRows"].as_u64().unwrap()) as u16
        } else {
            base.target = "gridfinity".into();
            base.width_u = f64::from(b.finish.units);
            u16::from(b.finish.slots(b.columns, b.rows))
        };
        if p.bin_label.is_none() && base.flush() && p.printer.as_ref().is_some_and(|p| !p.ams) {
            base.surface = "emboss".into();
            base.overrides.push("surface".into());
        }
        base.validate()?;
        Ok((base, count))
    }

    pub(crate) fn bin_designs(p: &Project) -> Result<Vec<Self>, String> {
        let (base, count) = Self::for_bin(p)?;
        let slots = p.slot_labels.as_ref().filter(|slots| slots.individual);
        (0..usize::from(count))
            .map(|i| {
                let mut label = slots
                    .and_then(|s| s.designs.get(i))
                    .unwrap_or(&base)
                    .clone();
                label.target.clone_from(&base.target);
                label.width_u = base.width_u;
                label.validate()?;
                Ok(label)
            })
            .collect()
    }
}

impl Grid {
    pub fn new(p: &Project) -> Self {
        Self {
            rows: p.labels.clone(),
            defaults: p.label_defaults.clone(),
            start: p.labels.len(),
            focus: None,
            error: None,
        }
    }
    pub fn matching(p: &Project) -> Result<Self, String> {
        let designs = Label::bin_designs(p)?;
        let mut grid = Self::new(p);
        grid.rows.extend(designs.into_iter().map(|label| Label {
            id: uuid::Uuid::new_v4().to_string(),
            ..label
        }));
        grid.focus = Some((grid.start, 1));
        Ok(grid)
    }
    fn table(&mut self, ui: &mut Ui) {
        for (title, width) in [
            ("Name", 160.),
            ("Text 1", 118.),
            ("Text 2", 118.),
            ("Qty", 42.),
            ("Width (U)", 64.),
        ] {
            ui.allocate_ui(egui::vec2(width, 20.), |ui| {
                ui.set_min_width(width);
                ui.strong(title);
            });
        }
        for (_, title) in KEYS {
            ui.strong(title);
        }
        ui.end_row();
        let count = self.rows.len();
        for (i, l) in self.rows.iter_mut().enumerate() {
            for (j, v) in [&mut l.name, &mut l.text1.text, &mut l.text2.text]
                .into_iter()
                .enumerate()
            {
                let mut out = egui::TextEdit::singleline(v)
                    .id_salt((i, j))
                    .char_limit(200)
                    .desired_width(if j == 0 { 160. } else { 118. })
                    .show(ui);
                let r = named(
                    out.response.response,
                    format!("Row {} {}", i + 1, ["name", "text1", "text2"][j]),
                );
                if self.focus == Some((i, j)) {
                    r.request_focus();
                    r.scroll_to_me(None);
                    out.state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::select_all(&out.galley)));
                    out.state.store(ui.ctx(), r.id);
                    self.focus = None;
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    let next = if ui.input(|i| i.modifiers.shift) {
                        i.saturating_sub(1)
                    } else {
                        (i + 1).min(count - 1)
                    };
                    self.focus = Some((next, j));
                    ui.ctx().request_repaint();
                }
            }
            named(
                ui.add(DragValue::new(&mut l.qty).range(1..=50)),
                format!("Row {} quantity", i + 1),
            );
            if let Some(s) = l.nameplate.filter(|_| l.target == "case") {
                ui.label(format!("{} mm", s.width));
            } else {
                let hf = l.target == "hf";
                let min = if hf { 0.5 } else { 1.0 };
                named(
                    ui.add(
                        DragValue::new(&mut l.width_u)
                            .speed(if hf { 0.1 } else { 1. })
                            .range(min..=8.)
                            .clamp_existing_to_range(false),
                    ),
                    format!("Row {} width", i + 1),
                );
            }
            for (key, title) in KEYS {
                if !editable(l, key) {
                    ui.label(if key == "target" { "Case" } else { "—" });
                    continue;
                }
                let custom = self.defaults.custom(l, key);
                ui.horizontal(|ui| {
                    ui.push_id((i, key), |ui| {
                        let mut d = Defaults::from(&*l);
                        if d.control(
                            ui,
                            key,
                            key == "font" && l.text1.font != l.text2.font,
                            format!("Row {} {title}", i + 1),
                        ) {
                            d.apply(l, key);
                        }
                    });
                    let reset = egui::Button::new("Reset").fill(ui.visuals().selection.bg_fill);
                    if custom && ui.add(reset).on_hover_text("Use library default").clicked() {
                        self.defaults.apply(l, key);
                    }
                });
            }
            ui.end_row();
        }
    }
    fn content(&mut self, ui: &mut Ui) -> bool {
        let size = ui.ctx().content_rect().size();
        ui.set_width((size.x - 62.).clamp(320., 1190.));
        ui.heading("Quick edit & defaults");
        ui.label("Defaults apply to new labels and matching cells. Reset an override to use the current default.");
        if self.rows.len() == self.start + 1 {
            ui.strong("Enter text for the new label in the last row.");
        } else if self.rows.len() > self.start {
            ui.strong(format!(
                "{} new labels for your bin. Enter their text below.",
                self.rows.len() - self.start
            ));
        }
        ui.horizontal_wrapped(|ui| {
            for (key, title) in KEYS {
                ui.vertical(|ui| {
                    ui.strong(title);
                    let before = self.defaults.clone();
                    if self
                        .defaults
                        .control(ui, key, false, format!("Default {title}"))
                    {
                        self.defaults.update(&before, &mut self.rows, key);
                    }
                });
            }
        });
        ui.separator();
        egui::ScrollArea::both()
            .auto_shrink([false, true])
            .max_height((size.y - 280.).max(100.))
            .show(ui, |ui| {
                egui::Grid::new("labels-table")
                    .max_col_width(225.)
                    .striped(true)
                    .spacing([8., 6.])
                    .show(ui, |ui| self.table(ui));
            });
        if let Some(msg) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, msg);
        }
        ui.horizontal(|ui| {
            if ui.button("Cancel").clicked() {
                ui.close();
            }
            ui.add(primary("Save changes")).clicked()
        })
        .inner
    }
    pub fn show(&mut self, ctx: &egui::Context) -> Option<bool> {
        let modal =
            egui::Modal::new(egui::Id::unique("label-grid")).show(ctx, |ui| self.content(ui));
        if modal.inner {
            Some(true)
        } else if modal.should_close() {
            Some(false)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        bin::Bin,
        hf::{Case, Distribution},
        project::{self, History},
    };
    #[test]
    fn keyboard_entry_and_save() {
        use egui_kittest::{Harness, kittest::Queryable};
        let p = Project {
            bin: Bin::web_preset(),
            ..Default::default()
        };
        let mut grid = Grid::matching(&p).unwrap();
        grid.rows.push(Label::sample());
        let mut h = Harness::builder()
            .with_size(egui::vec2(1280., 800.))
            .build_ui_state(
                |ui, (grid, decision): &mut (Grid, Option<bool>)| {
                    if decision.is_none() {
                        *decision = grid.show(ui.ctx());
                    }
                },
                (grid, None),
            );
        h.run();
        h.event(egui::Event::Text("M4".into()));
        h.run();
        assert_eq!(h.state().0.rows[0].text1.text, "M4");
        h.key_press(egui::Key::Enter);
        h.run();
        h.event(egui::Event::Text("M5".into()));
        h.run();
        assert_eq!(h.state().0.rows[1].text1.text, "M5");
        h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::Enter);
        h.run();
        h.event(egui::Event::Text("M6".into()));
        h.run();
        assert_eq!(h.state().0.rows[0].text1.text, "M6");
        h.get_by_label("Reset").click();
        h.run();
        assert!(h.state().0.rows[0].overrides.is_empty());
        h.get_by_label("Save changes").click();
        h.run();
        assert_eq!(h.state().1, Some(true));
    }
    #[test]
    fn changes_preserve_mixed_fonts_and_explicit_overrides() {
        let old = Defaults::default();
        let new = Defaults {
            font: CATALOG
                .fonts
                .iter()
                .find(|v| **v != old.font)
                .unwrap()
                .clone(),
            ..old.clone()
        };
        let mut rows = vec![old.blank(); 3];
        rows[1].text2.font = new.font.clone();
        rows[2].overrides.push("font".into());
        new.update(&old, &mut rows, "font");
        assert_eq!(rows[0].text1.font, new.font);
        assert_eq!(rows[0].text2.font, new.font);
        assert_eq!(rows[1].text1.font, old.font);
        assert_eq!(rows[2].text1.font, old.font);
        assert!(new.custom(&rows[1], "font"));
        new.apply(&mut rows[1], "font");
        assert!(!new.custom(&rows[1], "font"));
        let mut wide = old.blank();
        wide.width_u = 2.;
        let groove = Defaults {
            backward_compatible: false,
            ..old.clone()
        };
        groove.update(&old, std::slice::from_mut(&mut wide), "backward_compatible");
        assert!(wide.backward_compatible);
    }
    #[test]
    fn matching_bin_is_staged_and_undoable() {
        let mut p = Project {
            bin: Bin::web_preset(),
            labels: vec![Label::sample()],
            ..Default::default()
        };
        let single = Grid::matching(&p).unwrap();
        assert_eq!(single.rows.len(), 2);
        assert_eq!(single.rows[1].width_u, f64::from(p.bin.finish.units));
        p.bin = Case::Medium.bin();
        p.bin.width = 3;
        p.bin.depth = 3;
        p.bin.columns = 2;
        p.bin.rows = 2;
        p.bin.finish.label = crate::bin::Label::Snap;
        let h = p.bin.hf.as_mut().unwrap();
        h.snap_tenths = 8;
        h.distribution = Distribution::Each;
        let mut printer = crate::printer::MODELS[0].clone();
        printer.ams = false;
        p.printer = Some(printer);
        let mut grid = Grid::matching(&p).unwrap();
        assert_eq!(grid.start, 1);
        assert_eq!(grid.rows.len(), 5);
        assert_eq!(p.labels.len(), 1);
        for l in &grid.rows[1..] {
            assert_eq!(l.width_u, 0.8);
            assert_eq!(l.surface, "emboss");
            assert_eq!(l.target, "hf");
        }
        grid.defaults.text_color = "#ABCDEF".into();
        grid.defaults
            .update(&p.label_defaults, &mut grid.rows, "text_color");
        let mut hist = History::default();
        hist.load(p.clone());
        hist.set_labels(grid.rows, grid.defaults).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.mwb");
        project::save(&path, hist.project()).unwrap();
        assert_eq!(&project::open(&path).unwrap(), hist.project());
        hist.undo();
        assert_eq!(hist.project(), &p);
    }
    #[test]
    fn bin_artwork_round_trips_and_queues_snapshots_with_the_bin() {
        let mut hist = History::default();
        let mut bin = Bin::web_preset();
        bin.finish.units = 2;
        hist.edit(hist.revision(), bin.clone()).unwrap();
        let (mut label, count) = Label::for_bin(hist.project()).unwrap();
        assert_eq!((label.width_u, count), (2., 1));
        label.text1.text = "M4".into();
        label.fastener.show = true;
        hist.set_bin_label(Some(label)).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bin.mwb");
        project::save(&path, hist.project()).unwrap();
        let saved = project::open(&path).unwrap();
        assert_eq!(&saved, hist.project());
        hist.load(saved);
        hist.queue_bin().unwrap();
        assert_eq!(hist.project().jobs.len(), 2);
        hist.undo();
        assert!(hist.project().jobs.is_empty());
        hist.redo();
        bin.finish.units = 1;
        hist.edit(hist.revision(), bin.clone()).unwrap();
        hist.queue_bin().unwrap();
        let labels: Vec<_> = hist
            .project()
            .jobs
            .iter()
            .filter_map(|job| {
                if let crate::queue::Job::Label { label, copies } = job {
                    assert_eq!(label.text1.text, "M4");
                    assert!(label.fastener.show);
                    Some((label.width_u, *copies))
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(labels, [(2., 1), (1., 1)]);
        bin.finish.label = crate::bin::Label::None;
        hist.edit(hist.revision(), bin.clone()).unwrap();
        hist.queue_bin().unwrap();
        assert_eq!(hist.project().jobs.len(), 5);
    }

    #[test]
    fn individual_bin_labels_round_trip_and_queue_atomically() {
        let mut h = History::default();
        let mut b = Bin::web_preset();
        b.columns = 2;
        b.finish.per_slot = true;
        h.edit(h.revision(), b.clone()).unwrap();
        let mut base = Label::for_bin(h.project()).unwrap().0;
        base.text1.text = "Shared".into();
        h.set_bin_label(Some(base.clone())).unwrap();
        let mut slots = project::SlotLabels {
            individual: true,
            paused: None,
            designs: vec![base; 2],
        };
        slots.designs[0].text1.text = "M3".into();
        slots.designs[1].text1.text.clear();
        h.set_slots(slots.clone()).unwrap();
        assert!(h.queue_bin().is_err());
        assert!(h.project().jobs.is_empty());
        slots.designs[1].text1.text = "M4".into();
        h.set_slots(slots).unwrap();
        h.set_bin_label(None).unwrap();
        assert!(h.project().bin_label.is_none());
        h.set_bin_label(Some(Label::for_bin(h.project()).unwrap().0))
            .unwrap();
        assert_eq!(Label::bin_designs(h.project()).unwrap()[1].text1.text, "M4");
        b.columns = 1;
        h.edit(h.revision(), b.clone()).unwrap();
        assert_eq!(Label::bin_designs(h.project()).unwrap().len(), 1);
        h.edit(h.revision(), Case::Medium.bin()).unwrap();
        assert!(h.project().slot_labels.is_none());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("labels.mwb");
        project::save(&path, h.project()).unwrap();
        h.load(project::open(&path).unwrap());
        b.columns = 2;
        h.edit(h.revision(), b).unwrap();
        let grid = Grid::matching(h.project()).unwrap();
        assert_eq!(grid.rows[1].text1.text, "M4");
        h.queue_bin().unwrap();
        let names = h
            .project()
            .jobs
            .iter()
            .filter_map(|job| match job {
                crate::queue::Job::Label { label, .. } => Some(label.text1.text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(names, ["M3", "M4"]);
        project::save(&path, h.project()).unwrap();
        assert_eq!(project::open(&path).unwrap(), *h.project());
    }
    #[test]
    fn side_slots_follow_dividers_and_queue_matching_labels() {
        let mut h = History::default();
        let mut b = Bin::web_preset();
        b.depth = 3;
        b.rows = 3;
        b.finish.set_wall(crate::bin::Wall::Right);
        b.finish.per_slot = true;
        b.rotate();
        assert_eq!(b.finish.wall(), crate::bin::Wall::Front);
        h.edit(h.revision(), b).unwrap();
        let (mut label, n) = Label::for_bin(h.project()).unwrap();
        assert_eq!(n, 3);
        label.text1.text = "M4".into();
        h.set_bin_label(Some(label)).unwrap();
        h.queue_bin().unwrap();
        assert!(matches!(
            h.project().jobs[1],
            crate::queue::Job::Label { copies: 3, .. }
        ));
        h.edit(h.revision(), Bin::default()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("slots.mwb");
        project::save(&path, h.project()).unwrap();
        assert_eq!(project::open(&path).unwrap(), *h.project());
    }

    #[test]
    fn hf_queue_uses_each_pocket_and_rejects_blank_markings_atomically() {
        let mut bin = Case::Medium.bin();
        bin.width = 3;
        bin.depth = 3;
        bin.columns = 2;
        bin.rows = 2;
        bin.finish.label = crate::bin::Label::Snap;
        let hf = bin.hf.as_mut().unwrap();
        hf.snap_tenths = 8;
        hf.distribution = Distribution::Each;
        let mut hist = History::default();
        hist.edit(hist.revision(), bin.clone()).unwrap();
        let (label, _) = Label::for_bin(hist.project()).unwrap();
        hist.set_bin_label(Some(label.clone())).unwrap();
        assert!(hist.queue_bin().is_err());
        assert!(hist.project().jobs.is_empty());
        hist.set_bin_label(Some(label.with_symbol())).unwrap();
        hist.queue_bin().unwrap();
        assert!(
            matches!(&hist.project().jobs[1], crate::queue::Job::Label { label, copies: 4 } if label.width_u == 0.8 && label.target == "hf")
        );
    }

    #[test]
    fn empty_library_preserves_defaults() {
        let mut h = History::default();
        h.set_labels(
            vec![],
            Defaults {
                target: "hf".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("empty.mwb");
        project::save(&path, h.project()).unwrap();
        let p = project::open(&path).unwrap();
        assert_eq!(p.label_defaults.blank().target, "hf");
        assert!(
            Defaults {
                target: "case".into(),
                ..Default::default()
            }
            .validate()
            .is_err()
        );
    }
}
