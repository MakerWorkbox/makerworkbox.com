use super::*;
use crate::{
    Desktop, Tab,
    preview::{Preview, Request},
    project::{self, Project},
    queue::{Batch, Bed, Job},
};
use eframe::egui::{self, Button, DragValue, Ui};
use std::{collections::BTreeSet, path::Path, sync::Arc};
use workbox_cad_ui::{SolidView, theme::primary};
use workbox_scad_ui::Icon;

#[derive(Default, PartialEq, Clone, Copy)]
enum Scope {
    #[default]
    Current,
    Checked,
    All,
}
struct Spacing {
    gap: f64,
    path: Option<std::path::PathBuf>,
}
impl Default for Spacing {
    fn default() -> Self {
        Self {
            gap: 3.,
            path: None,
        }
    }
}
impl Spacing {
    fn load(path: std::path::PathBuf) -> Self {
        let gap = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| s.trim().parse::<f64>().ok())
            .filter(|g| (0.0..=510.).contains(g))
            .unwrap_or(3.);
        Self {
            gap,
            path: Some(path),
        }
    }
    fn save(&self) -> Result<(), String> {
        if let Some(path) = &self.path {
            std::fs::create_dir_all(path.parent().ok_or("Choose a settings folder.")?)
                .map_err(|e| e.to_string())?;
            project::write(path, self.gap.to_string().as_bytes())?;
        }
        Ok(())
    }
}
#[derive(Default)]
pub struct Workbench {
    accessories: Option<Box<accessory::ui::Accessories>>,
    spacing: Spacing,
    grid: Option<grid::Grid>,
    selected: usize,
    checked: BTreeSet<String>,
    filter: String,
    paste: Option<String>,
    scope: Scope,
    surface: Option<&'static str>,
    page: usize,
    requested_page: usize,
    size: [f64; 3],
    shown: Option<Scope>,
    request: Option<(Vec<Job>, Bed, Scope)>,
    generation: u64,
    worker: Option<Preview>,
    packed: Option<Arc<Batch>>,
    failure: Option<String>,
    view: SolidView,
}
fn options(ui: &mut Ui, key: &str, v: &mut String, items: &[String]) {
    crate::shell::field_response(ui, key, |ui| {
        egui::ComboBox::from_id_salt(key)
            .width(ui.available_width())
            .truncate()
            .selected_text(v.as_str())
            .show_ui(ui, |ui| {
                for s in items {
                    ui.selectable_value(v, s.clone(), s);
                }
            })
            .response
            .on_hover_text(v.as_str())
    });
}

fn choice(ui: &mut Ui, v: &mut String, items: &[(&str, &str)]) {
    ui.columns(items.len(), |cols| {
        for (col, &(key, name)) in cols.iter_mut().zip(items) {
            if col
                .add_sized(
                    [col.available_width(), 28.],
                    Button::selectable(v == key, name),
                )
                .clicked()
            {
                *v = key.to_owned();
            }
        }
    });
}

fn number(ui: &mut Ui, caption: &str, field: DragValue<'_>) {
    ui.spacing_mut().item_spacing.y = 2.;
    let label = ui.small(caption);
    ui.add_sized([ui.available_width(), 28.], field)
        .labelled_by(label.id);
}

fn text_block(ui: &mut Ui, t: &mut TextBlock) {
    ui.add(
        egui::TextEdit::singleline(&mut t.text)
            .hint_text("Label text")
            .desired_width(f32::INFINITY)
            .char_limit(200),
    );
    options(ui, "Font", &mut t.font, &CATALOG.fonts);
    options(ui, "Style", &mut t.style, &CATALOG.font_styles);
    choice(
        ui,
        &mut t.align,
        &[("left", "Left"), ("center", "Center"), ("right", "Right")],
    );
    ui.columns(3, |cols| {
        number(
            &mut cols[0],
            "Size (mm)",
            DragValue::new(&mut t.size).range(1.0..=11.).speed(0.1),
        );
        for (col, (axis, v)) in cols[1..]
            .iter_mut()
            .zip([("X (mm)", &mut t.dx), ("Y (mm)", &mut t.dy)])
        {
            number(col, axis, DragValue::new(v).range(-50.0..=50.).speed(0.1));
        }
    });
}

fn edit(ui: &mut Ui, l: &mut Label) {
    crate::shell::section(ui, "Label");
    ui.add(
        egui::TextEdit::singleline(&mut l.name)
            .hint_text("Label name")
            .desired_width(f32::INFINITY)
            .char_limit(240),
    );
    choice(
        ui,
        &mut l.target,
        &[("gridfinity", "Gridfinity"), ("hf", "HF"), ("case", "Case")],
    );
    let case = l.target == "case";
    ui.columns(if case { 3 } else { 2 }, |cols| {
        number(
            &mut cols[0],
            "Quantity",
            DragValue::new(&mut l.qty).range(1..=50),
        );
        if case {
            let s = l.nameplate.get_or_insert(Size {
                width: 60.,
                height: 12.,
            });
            number(
                &mut cols[1],
                "Width (mm)",
                DragValue::new(&mut s.width).range(5.0..=600.),
            );
            number(
                &mut cols[2],
                "Height (mm)",
                DragValue::new(&mut s.height).range(5.0..=30.),
            );
        } else {
            number(
                &mut cols[1],
                "Width (U)",
                DragValue::new(&mut l.width_u)
                    .range(0.25..=8.)
                    .speed(if l.target == "hf" { 0.1 } else { 1. }),
            );
        }
    });
    if !case && l.width_u == 1. {
        workbox_cad_ui::theme::toggle(ui, "Legacy groove", &mut l.backward_compatible);
    }
    l.marking_controls(ui);
}

impl Label {
    fn surface_options(&mut self, ui: &mut Ui) {
        let l = self;
        if !crate::shell::group(
            ui,
            "Surface",
            match l.surface.as_str() {
                "flush" => "Multicolor",
                "emboss" => "Raised",
                _ => "Recessed",
            },
            false,
        ) {
            return;
        }
        choice(
            ui,
            &mut l.surface,
            &[
                ("flush", "Multicolor"),
                ("emboss", "Raised"),
                ("deboss", "Recessed"),
            ],
        );
        if l.flush() {
            ui.horizontal(|ui| {
                grid::color(ui, &mut l.text_color, "Marking color".into());
                ui.label(format!("Flush inlay  ·  {}  ·  3MF", l.text_color));
            });
        }
    }
    pub(crate) fn marking_controls(&mut self, ui: &mut Ui) {
        let l = self;
        l.surface_options(ui);
        ui.separator();
        egui::CollapsingHeader::new("Text 1")
            .default_open(true)
            .show(ui, |ui| text_block(ui, &mut l.text1));
        ui.collapsing("Text 2", |ui| text_block(ui, &mut l.text2));
        if !crate::shell::group(
            ui,
            "Symbols",
            if l.fastener.show {
                "Fastener"
            } else {
                &l.hardware
            },
            false,
        ) {
            return;
        }
        symbols(ui, l);
    }

    pub(crate) fn case_markings(&mut self, ui: &mut Ui) {
        self.surface_options(ui);
        ui.collapsing("Lettering", |ui| {
            let mut block = self.text1.clone();
            text_block(ui, &mut block);
            if !block.text.chars().any(char::is_control) && block.text.encode_utf16().count() <= 200
            {
                if self.name == self.text1.text {
                    self.name.clone_from(&block.text);
                }
                self.text1 = block;
            }
        });
        symbols(ui, self);
    }

    // Measuring the case holder runs SCAD. Defer it until the first selection.
    pub(crate) fn choose_symbols(
        ui: &mut Ui,
        draft: impl FnOnce() -> Result<Self, String>,
    ) -> Result<Option<Self>, String> {
        let mut selection = Self::default();
        symbols(ui, &mut selection);
        if !selection.marked() {
            return Ok(None);
        }
        let mut label = draft()?;
        label.hardware = selection.hardware;
        label.fastener = selection.fastener;
        Ok(Some(label))
    }
}

fn symbols(ui: &mut Ui, l: &mut Label) {
    icons::options(ui, "Hardware", &mut l.hardware);
    let f = &mut l.fastener;
    workbox_cad_ui::theme::toggle(ui, "Fastener symbol", &mut f.show);
    if f.show {
        icons::options(ui, "Head", &mut f.head);
        icons::options(ui, "Shaft", &mut f.shaft);
        icons::options(ui, "Threads", &mut f.threads);
        icons::options(ui, "Driver", &mut f.driver);
        ui.horizontal(|ui| {
            ui.checkbox(&mut f.flange, "Flange");
            ui.checkbox(&mut f.security, "Security");
        });
    }
}
fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}
fn lines(template: &Label, text: &str) -> Vec<Label> {
    text.lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
        .filter_map(|s| {
            let (a, b) = s.split_once(['|', '\t']).unwrap_or((s, ""));
            let mut l = template.clone();
            l.id = new_id();
            l.name.clear();
            l.text1.text = a.trim().into();
            l.text2.text = b.trim().into();
            (!l.text1.text.is_empty() || !l.text2.text.is_empty()).then_some(l)
        })
        .collect()
}
fn import(path: &Path, list: &mut Vec<Label>, defaults: &mut Defaults) -> Result<(), String> {
    use std::io::Read;
    let mut bytes = vec![];
    std::fs::File::open(path)
        .and_then(|file| file.take(8 * 1024 * 1024 + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() > 8 * 1024 * 1024 {
        return Err("Choose a label backup smaller than 8 MB.".into());
    }
    let data: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if data["version"] != 2
        || !data["labels"].as_array().is_some_and(|rows| {
            !rows.is_empty()
                && rows
                    .iter()
                    .all(|l| l["text1"].is_object() && l["text2"].is_object())
        })
    {
        return Err("Choose a version 2 label backup containing labels.".into());
    }
    let mut rows: Vec<Label> =
        serde_json::from_value(data["labels"].clone()).map_err(|e| e.to_string())?;
    validate(&rows)?;
    if list.is_empty()
        && let Some(value) = data.get("defaults")
    {
        let incoming: Defaults =
            serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
        incoming.validate()?;
        *defaults = incoming;
    }
    for row in &mut rows {
        if list.iter().any(|l| l.id == row.id) {
            row.id = new_id();
        }
    }
    list.extend(rows);
    Ok(())
}
fn backup(path: &Path, list: &[Label], defaults: &Defaults) -> Result<(), String> {
    let data = serde_json::json!({"version":2,"defaults":defaults,"labels":list});
    project::write(
        path,
        &serde_json::to_vec_pretty(&data).map_err(|e| e.to_string())?,
    )
}
impl Workbench {
    pub fn accessory_preview() -> Self {
        Self {
            accessories: Some(Default::default()),
            ..Self::default()
        }
    }
    pub fn capture(&self, p: &Project, folder: &Path) -> Result<(), String> {
        if let Some(a) = &self.accessories {
            return a.capture(folder);
        }
        self.export(p, &folder.join("labels.3mf"))?;
        if self.single_material(p) {
            self.export_stl(p, &folder.join("label.stl"))?;
        }
        Ok(())
    }
    pub(crate) fn select_insert(&mut self, index: usize) {
        *self = Self {
            selected: index,
            spacing: std::mem::take(&mut self.spacing),
            ..Default::default()
        };
    }
    pub fn reset_project(&mut self, project: &Project) {
        *self = Self {
            accessories: project.accessory.map(|_| Default::default()),
            spacing: std::mem::take(&mut self.spacing),
            ..Default::default()
        };
    }
    pub fn local() -> Self {
        let spacing = dirs::config_dir()
            .map(|dir| Spacing::load(dir.join("MakerWorkbox/Desktop/labels/gap-mm.txt")))
            .unwrap_or_default();
        Self {
            spacing,
            ..Default::default()
        }
    }
    fn bed(&self, p: &Project) -> Bed {
        let mut bed = Bed::new(p.printer.as_ref());
        bed.gap = self.spacing.gap;
        bed
    }
    pub fn raised_preview() -> Self {
        Self {
            surface: Some("emboss"),
            ..Default::default()
        }
    }
    pub fn plate_preview() -> Self {
        Self {
            scope: Scope::All,
            page: 1,
            spacing: Spacing {
                gap: 6.5,
                path: None,
            },
            ..Default::default()
        }
    }
    pub fn single_material(&self, p: &Project) -> bool {
        self.scope == Scope::Current
            && p.labels
                .get(self.selected)
                .is_some_and(|l| self.surface.unwrap_or(&l.surface) != "flush")
    }
    fn surface_control(&mut self, ui: &mut Ui) {
        let caption = ui.label("Print surface");
        let options = [
            (None, "Saved surfaces"),
            (Some("flush"), "Multicolor (flush)"),
            (Some("emboss"), "Raised"),
            (Some("deboss"), "Recessed"),
        ];
        let selected = options
            .iter()
            .find(|(key, _)| *key == self.surface)
            .unwrap()
            .1;
        egui::ComboBox::from_id_salt("print-surface")
            .width(151.)
            .selected_text(selected)
            .show_ui(ui, |ui| {
                for (key, name) in options {
                    ui.selectable_value(&mut self.surface, key, name);
                }
            })
            .response
            .labelled_by(caption.id)
            .on_hover_text(
                "Apply to preview, exports and queued copies. Saved labels keep their surfaces.",
            );
    }
    pub fn export_stl(&self, p: &Project, path: &Path) -> Result<(), String> {
        let jobs = self.jobs(&p.labels);
        let [Job::Label { label, .. }] = jobs.as_slice() else {
            return Err("Select a single label.".into());
        };
        if self.scope != Scope::Current || label.flush() {
            return Err("Choose an embossed or recessed label for STL.".into());
        }
        let batch = self
            .packed
            .as_ref()
            .filter(|b| b.matches(&jobs, self.bed(p)))
            .ok_or("Wait for the current label preview.")?;
        let before = project::stamp(path)?;
        let geometry = batch.label_face()?;
        let scad_engine::Geometry::Solid(mesh) = geometry.as_ref() else {
            return Err("Expected a solid label.".into());
        };
        let bytes = scad_engine::write_mesh(mesh, scad_engine::Format::StlBinary)
            .ok_or("Could not encode the label.")?;
        project::write_with(path, before, |file| {
            use std::io::Write;
            file.write_all(&bytes).map_err(|e| e.to_string())
        })
    }
    pub fn matching(&mut self, p: &Project) -> Result<(), String> {
        self.grid = Some(grid::Grid::matching(p)?);
        Ok(())
    }
    pub fn grid_preview(p: &Project) -> Self {
        Self {
            grid: Some(grid::Grid::matching(p).unwrap()),
            ..Default::default()
        }
    }
    pub fn ready(&self) -> bool {
        if let Some(a) = &self.accessories {
            return a.ready();
        }
        self.packed.is_some() && self.page == self.requested_page
    }
    pub fn export(&self, p: &Project, path: &Path) -> Result<(), String> {
        let jobs = self.jobs(&p.labels);
        self.packed
            .as_ref()
            .ok_or("Wait for the preview.")?
            .export_spaced(
                &Project {
                    jobs,
                    printer: p.printer.clone(),
                    ..Default::default()
                },
                path,
                project::stamp(path)?,
                self.spacing.gap,
            )
    }
    fn jobs(&self, list: &[Label]) -> Vec<Job> {
        list.iter()
            .enumerate()
            .filter(|(i, l)| match self.scope {
                Scope::Current => *i == self.selected,
                Scope::Checked => self.checked.contains(&l.id),
                Scope::All => true,
            })
            .map(|(_, l)| {
                let mut label = l.clone();
                if let Some(surface) = self.surface {
                    label.surface = surface.to_owned();
                }
                label.qty = 1;
                Job::Label {
                    label: Box::new(label),
                    copies: l.qty,
                }
            })
            .collect()
    }
    fn add_lines(&mut self, list: &mut Vec<Label>, defaults: &Defaults) -> Result<(), String> {
        let new = lines(
            &list
                .get(self.selected)
                .cloned()
                .unwrap_or_else(|| defaults.blank()),
            self.paste.as_deref().unwrap_or_default(),
        );
        if new.is_empty() {
            return Err("Enter at least one line.".into());
        }
        validate(&new)?;
        self.selected = list.len();
        list.extend(new);
        self.scope = Scope::Current;
        self.paste = None;
        Ok(())
    }
    fn library(
        &mut self,
        ui: &mut Ui,
        list: &mut Vec<Label>,
        defaults: &mut Defaults,
        error: &mut Option<String>,
    ) {
        ui.horizontal_wrapped(|ui| {
            ui.menu_button(
                (
                    format!("Library ({})", list.len()),
                    Icon::ChevronDown.image(ui),
                ),
                |ui| {
                    if let Some(result) = sheets::menu(
                        ui,
                        "labels",
                        |path| sheets::labels(path, defaults),
                        |path| sheets::save_labels(path, list),
                    ) {
                        match result {
                            Ok(Some(new)) => {
                                self.selected = list.len();
                                self.scope = Scope::Current;
                                self.filter.clear();
                                list.extend(new);
                                *error = None;
                            }
                            Ok(None) => *error = None,
                            Err(e) => *error = Some(e),
                        }
                    }
                    if ui
                        .button("Import JSON…")
                        .on_hover_text("Append labels. An empty library also imports defaults.")
                        .clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter("Label backup", &["json"])
                            .pick_file()
                    {
                        ui.close();
                        let start = list.len();
                        *error = import(&path, list, defaults).err();
                        if error.is_none() {
                            self.selected = start;
                            self.scope = Scope::Current;
                            self.filter.clear();
                        }
                    }
                    if ui
                        .add_enabled(!list.is_empty(), Button::new("Save JSON…"))
                        .clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .set_file_name("labels.json")
                            .add_filter("Label backup", &["json"])
                            .save_file()
                    {
                        ui.close();
                        *error = backup(&path, list, defaults).err();
                    }
                },
            );
            if ui.button("+ New").clicked() {
                list.push(Label {
                    id: new_id(),
                    ..defaults.blank()
                });
                self.selected = list.len() - 1;
                self.scope = Scope::Current;
            }
            if list.is_empty() && ui.button("Add example").clicked() {
                list.push(Label::sample());
                self.scope = Scope::Current;
            }
            if ui.button("Paste list…").clicked() {
                self.paste = Some(String::new());
            }
        });
        if let Some(text) = self.paste.as_mut() {
            ui.label("Enter one label per line. Use | or Tab to separate the two text fields.");
            ui.add(
                egui::TextEdit::multiline(text)
                    .desired_width(f32::INFINITY)
                    .desired_rows(4),
            );
            if ui.button("Add using current style").clicked() {
                *error = self.add_lines(list, defaults).err();
            } else if ui.button("Cancel").clicked() {
                self.paste = None;
            }
        }
        if list.is_empty() {
            return;
        }
        ui.add(
            egui::TextEdit::singleline(&mut self.filter)
                .hint_text("Search labels and tags")
                .desired_width(f32::INFINITY),
        );
        let q = self.filter.to_lowercase();
        egui::ScrollArea::vertical()
            .id_salt("library")
            .max_height(138.)
            .show(ui, |ui| {
                for (i, l) in list.iter().enumerate() {
                    if !format!(
                        "{} {} {} {}",
                        l.name,
                        l.text1.text,
                        l.text2.text,
                        l.tags.join(" ")
                    )
                    .to_lowercase()
                    .contains(&q)
                    {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        let mut checked = self.checked.contains(&l.id);
                        if ui.checkbox(&mut checked, "").changed() {
                            if checked {
                                self.checked.insert(l.id.clone());
                            } else {
                                self.checked.remove(&l.id);
                            }
                        }
                        if ui
                            .add_sized(
                                [ui.available_width(), 30.],
                                Button::selectable(i == self.selected, l.title())
                                    .right_text(format!("×{}", l.qty))
                                    .truncate(),
                            )
                            .on_hover_text(l.title())
                            .clicked()
                        {
                            self.selected = i;
                            self.scope = Scope::Current;
                        }
                    });
                }
            });
        ui.separator();
        ui.horizontal(|ui| {
            let w = (ui.available_width() - ui.spacing().item_spacing.x) / 2.;
            if ui.add_sized([w, 28.], Button::new("Duplicate")).clicked() {
                let mut l = list[self.selected].clone();
                l.id = new_id();
                l.name = format!("{} copy", l.title());
                self.selected = list.len();
                list.push(l);
                self.scope = Scope::Current;
            }
            if ui.add_sized([w, 28.], Button::new("Delete")).clicked() {
                list.remove(self.selected);
                self.selected = self.selected.min(list.len().saturating_sub(1));
            }
        });
        if let Some(l) = list.get_mut(self.selected) {
            ui.push_id(l.id.clone(), |ui| edit(ui, l));
        }
    }
    fn print_settings(&mut self, ui: &mut Ui, p: &Project, error: &mut Option<String>) {
        ui.horizontal_wrapped(|ui| {
            self.surface_control(ui);
            ui.separator();
            let label = ui.label("Gap");
            let field = DragValue::new(&mut self.spacing.gap)
                .range(0.0..=510.)
                .speed(0.5)
                .suffix(" mm");
            let gap = ui.add(field).labelled_by(label.id).on_hover_text(
                "Spacing between labels on exported plates. The print queue packs jobs separately.",
            );
            let edited = gap.changed() && !gap.dragged() && !gap.has_focus();
            if (gap.drag_stopped() || gap.lost_focus() || edited)
                && let Err(e) = self.spacing.save()
            {
                *error = Some(e);
            }
            let b = self.bed(p);
            ui.weak(format!("{:.0} × {:.0} mm bed", b.width, b.depth));
        });
    }
    fn print_actions(&self, ui: &mut Ui, count: usize) -> usize {
        let mut page = self.page;
        ui.horizontal_wrapped(|ui| {
            if self.scope == Scope::Current {
                let [w, h, z] = self.size;
                ui.strong(format!("{w:.1} × {h:.1} × {z:.1} mm"));
            } else {
                if ui.add_enabled(page > 0, Button::new("Previous")).clicked() {
                    page -= 1;
                }
                ui.strong(format!("Plate {} of {count}", self.page + 1));
                if ui
                    .add_enabled(page + 1 < count, Button::new("Next"))
                    .clicked()
                {
                    page += 1;
                }
            }
        });
        page
    }
    fn output(&self, ui: &mut Ui, p: &Project, error: &mut Option<String>) -> bool {
        let current = self.packed.as_ref().filter(|_| {
            self.request.as_ref().is_some_and(|(jobs, bed, scope)| {
                *scope == self.scope && *bed == self.bed(p) && *jobs == self.jobs(&p.labels)
            })
        });
        let count = current.map_or(0, |b| b.count());
        let queue = ui.add_enabled(count > 0, primary("Add to queue")).clicked();
        crate::shell::export_dropdown(
            ui,
            count > 0 || (current.is_some() && self.single_material(p)),
            |ui| {
                if ui
                    .add_enabled(
                        (1..=36).contains(&count),
                        Button::new(if count > 1 {
                            "3MF · All plates…"
                        } else {
                            "3MF…"
                        }),
                    )
                    .on_disabled_hover_text("Check printer fit and the 36-plate limit.")
                    .on_hover_text("Export every plate in this selection")
                    .clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("3MF", &["3mf"])
                        .set_file_name("labels.3mf")
                        .save_file()
                {
                    ui.close();
                    *error = self.export(p, &path).err();
                }
                if self.scope == Scope::Current
                    && ui
                        .add_enabled(self.single_material(p), Button::new("STL…"))
                        .on_disabled_hover_text("Flush markings require 3MF.")
                        .on_hover_text("Save one label, independent of the quantity.")
                        .clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("STL", &["stl"])
                        .set_file_name("label.stl")
                        .save_file()
                {
                    ui.close();
                    *error = self.export_stl(p, &path).err();
                }
            },
        );
        queue
    }
    fn preview(&mut self, ui: &Ui, frame: &eframe::Frame, p: &Project) {
        let jobs = self.jobs(&p.labels);
        let bed = self.bed(p);
        let key = (jobs, bed, self.scope);
        let changed = self.request.as_ref() != Some(&key);
        if changed && self.request.is_some() {
            self.page = 0;
        }
        if changed || self.requested_page != self.page {
            self.requested_page = self.page;
            self.generation += 1;
            self.packed = None;
            let w = self
                .worker
                .get_or_insert_with(|| Preview::new(ui.ctx().clone()));
            w.cancel(self.generation);
            let flush = key
                .0
                .iter()
                .filter(|j| matches!(j,Job::Label{label,..} if label.flush()))
                .count();
            self.failure = if key.0.is_empty() {
                Some("Add or select a label to preview it.".into())
            } else if flush > 0 && flush < key.0.len() {
                Some(
                    "Print flush labels separately or choose one print surface for this plate."
                        .into(),
                )
            } else {
                w.start(
                    self.generation,
                    if self.scope == Scope::Current {
                        Request::Label(key.0.clone(), bed)
                    } else {
                        Request::Plate(key.0.clone(), bed, self.page)
                    },
                )
                .err()
            };
            self.request = Some(key);
        }
        if let Some((result, batch)) = self.worker.as_ref().and_then(|w| w.poll(self.generation)) {
            self.failure = result
                .and_then(|mesh| {
                    let batch = batch.ok_or("Missing print plate.")?;
                    let scad_engine::Geometry::Solid(m) = mesh.as_ref() else {
                        return Err("Expected a solid label.".into());
                    };
                    let bounds = m.bounds().ok_or("Empty label geometry.")?;
                    let size = bounds.size();
                    let fitted = self.scope == Scope::Current
                        && p.labels.get(self.selected).is_some_and(Label::is_case);
                    let fit = self.shown != Some(self.scope)
                        || self.scope != Scope::Current
                        || size[..2]
                            .iter()
                            .zip(self.size)
                            .any(|(a, b)| (a - b).abs() > 0.01);
                    self.view
                        .replace(frame.wgpu_render_state().ok_or("GPU unavailable.")?, mesh)?;
                    if fit {
                        if fitted {
                            frame_plate(&mut self.view, bounds);
                        } else {
                            self.view.fit();
                        }
                    }
                    self.shown = Some(self.scope);
                    self.size = size;
                    self.packed = Some(batch);
                    Ok(())
                })
                .err();
        }
    }
}
impl Desktop {
    pub fn label_ui(&mut self, ui: &mut Ui, frame: &eframe::Frame) {
        let mut queue = false;
        crate::shell::tools(ui, self.mark.id(), crate::Tab::Labels, |ui| {
            let (width, tabs) = if ui.available_width() < 700. {
                (166., ["Labels", "Sockets"])
            } else {
                (286., ["Cullenect labels", "Sockets & test fits"])
            };
            let current = usize::from(self.labels.accessories.is_some());
            if crate::shell::tab_strip(ui, width, &tabs, current) == 0 {
                self.labels.accessories = None;
            } else {
                self.labels.accessories.get_or_insert_with(Default::default);
            }
            if self.labels.accessories.is_none()
                && ui
                    .button(if ui.available_width() < 550. {
                        "Defaults…"
                    } else {
                        "Quick edit & defaults…"
                    })
                    .clicked()
            {
                self.labels.grid = Some(grid::Grid::new(self.history.project()));
            }
            crate::shell::output_tools(ui, |ui| {
                let p = self.history.project();
                if let Some(a) = &mut self.labels.accessories {
                    a.output(ui, p.printer.as_ref());
                } else {
                    queue = self.labels.output(ui, p, &mut self.error);
                }
                self.printer_button(ui);
            });
        });
        let state = &mut self.labels;
        if let Some(a) = &mut state.accessories {
            a.sync(
                &mut self.history,
                ui,
                frame,
                &mut self.error,
                &mut self.editor,
            );
            if self.capture.is_some() && a.failure.is_some() {
                self.error = a.failure.clone();
            }
            return;
        }
        let mut list = self.history.project().labels.clone();
        let mut defaults = self.history.project().label_defaults.clone();
        state.selected = state.selected.min(list.len().saturating_sub(1));
        let canvas = crate::shell::sidebar(ui, "label-editor", |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                state.library(ui, &mut list, &mut defaults, &mut self.error)
            });
        });
        if list != self.history.project().labels {
            self.error = self.history.set_labels(list, defaults).err();
            state.selected = state
                .selected
                .min(self.history.project().labels.len().saturating_sub(1));
        }
        canvas.show(ui, |ui| {
            if let Some(message) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, message);
            }
            ui.horizontal_wrapped(|ui| {
                let scopes = [Scope::Current, Scope::Checked, Scope::All];
                let index = crate::shell::tab_strip(
                    ui,
                    ui.available_width().min(324.),
                    &["Current label", "Checked", "All labels"],
                    scopes.iter().position(|s| *s == state.scope).unwrap(),
                );
                state.scope = scopes[index];
                let p = self.history.project();
                if state.request.as_ref().is_some_and(|(jobs, bed, scope)| {
                    *scope == state.scope && *bed == state.bed(p) && *jobs == state.jobs(&p.labels)
                }) && state
                    .packed
                    .as_ref()
                    .is_some_and(|b| (1..=36).contains(&b.count()))
                    && let Some(result) =
                        crate::slicer::menu(ui, p.printer.as_ref(), "labels", |path| {
                            state.export(p, path)
                        })
                {
                    self.error = result.err();
                }
            });
            let p = self.history.project();
            state.print_settings(ui, p, &mut self.error);
            state.preview(ui, frame, p);
            if let Some(msg) = &state.failure {
                ui.label(msg);
                if state.page > 0 && ui.button("Previous plate").clicked() {
                    state.page -= 1;
                    ui.ctx().request_repaint();
                }
                if self.capture.is_some() {
                    self.error = Some(msg.clone());
                }
                return;
            }
            let Some(batch) = state.packed.as_ref() else {
                ui.spinner();
                return;
            };
            let count = batch.count();
            if let Some(reason) = &batch.placement_error {
                ui.colored_label(ui.visuals().warn_fg_color, reason);
            }
            if state.scope == Scope::Current
                && let Some(label) = p.labels.get(state.selected).filter(|l| l.is_case())
            {
                let mut apply = false;
                ui.horizontal_wrapped(|ui| {
                    ui.strong("Slide-in nameplate");
                    apply = ui
                        .add_enabled(count > 0 && p.rugged.is_some(), primary("Apply to case"))
                        .on_disabled_hover_text(
                            "Open a fitting case and select a printer that fits this nameplate.",
                        )
                        .clicked();
                });
                if apply {
                    let mut fitted = label.clone();
                    if let Some(surface) = state.surface {
                        fitted.surface = surface.to_owned();
                    }
                    self.error = self.history.apply_nameplate(fitted).err();
                    if self.error.is_none() {
                        self.case.applied();
                        self.tab = Tab::Cases;
                    }
                    ui.ctx().request_repaint();
                    return;
                }
            }
            let page = state.print_actions(ui, count);
            state.page = page;
            if state.page != state.requested_page {
                ui.ctx().request_repaint();
                return;
            }
            let multicolor = state.request.as_ref().is_some_and(|(jobs, _, _)| {
                jobs.iter()
                    .any(|j| matches!(j,Job::Label{label,..} if label.flush() && label.marked()))
            });
            if multicolor {
                if p.printer.as_ref().is_some_and(|printer| !printer.ams) {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        "No AMS. Choose Raised or Recessed to print with one material.",
                    );
                } else {
                    ui.weak("Flush labels print face down. Check the prime tower in your slicer.");
                }
            }
            if queue {
                let mut jobs = p.jobs.clone();
                for j in state.jobs(&p.labels) {
                    Job::add(&mut jobs, j);
                }
                self.error = self.history.set_jobs(jobs).err();
                if self.error.is_none() {
                    self.tab = Tab::Queue;
                }
            }
            self.editor.show_model_view(ui, &mut state.view);
        });
        if let Some(grid) = &mut state.grid
            && let Some(save) = grid.show(ui.ctx())
        {
            if save {
                if let Err(e) = self
                    .history
                    .set_labels(grid.rows.clone(), grid.defaults.clone())
                {
                    grid.error = Some(e);
                    return;
                }
                if grid.rows.len() > grid.start {
                    state.selected = grid.start;
                    state.filter.clear();
                    state.scope = Scope::Current;
                    state
                        .checked
                        .extend(grid.rows[grid.start..].iter().map(|l| l.id.clone()));
                }
                self.error = None;
            }
            state.grid = None;
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    #[test]
    fn navigate_plates_and_change_print_surface_without_editing_the_library() {
        use egui_kittest::{Harness, kittest::Queryable};
        let p = Project {
            labels: vec![Label::sample()],
            ..Default::default()
        };
        let mut h = Harness::new_ui_state(
            |ui, state: &mut Workbench| {
                state.surface_control(ui);
                let page = state.print_actions(ui, 2);
                state.page = page;
            },
            Workbench::plate_preview(),
        );
        h.run();
        for (button, page) in [("Next", 1), ("Previous", 0), ("Previous", 0), ("Next", 1)] {
            h.get_by_label(button).click();
            h.run();
            assert_eq!(h.state().page, page);
        }
        h.get_by_value("Saved surfaces").click();
        h.run();
        h.get_by_label("Recessed").click();
        h.run();
        assert_eq!(h.state().surface, Some("deboss"));
        assert!(p.labels[0].flush());
    }
    #[test]
    fn override_exports_one_solid_and_preserves_the_saved_label() {
        let mut p = Project {
            labels: vec![Label::sample()],
            ..Default::default()
        };
        p.labels[0].qty = 3;
        let mut state = Workbench::raised_preview();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("one.stl");
        let mut engine = scad_engine::Engine::default();
        for (style, height) in [("emboss", 1.4), ("deboss", 1.2)] {
            state.surface = Some(style);
            let jobs = state.jobs(&p.labels);
            assert!(matches!(&jobs[0],Job::Label{label,copies:3} if label.surface==style));
            state.packed = Some(Arc::new(
                Batch::build(&mut engine, jobs, state.bed(&p), &|| false).unwrap(),
            ));
            state.export_stl(&p, &path).unwrap();
            let bytes = std::fs::read(&path).unwrap();
            let n = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
            assert_eq!(bytes.len(), 84 + n * 50);
            let mut low = [f32::INFINITY; 3];
            let mut high = [f32::NEG_INFINITY; 3];
            for tri in bytes[84..].as_chunks::<50>().0 {
                for v in tri[12..48].as_chunks::<12>().0 {
                    for (i, c) in v.as_chunks::<4>().0.iter().enumerate() {
                        let x = f32::from_le_bytes(*c);
                        assert!(x.is_finite());
                        low[i] = low[i].min(x);
                        high[i] = high[i].max(x);
                    }
                }
            }
            for (i, size) in [36., 11., height].into_iter().enumerate() {
                assert!((high[i] - low[i] - size).abs() < 0.002);
            }
            assert!(low[2].abs() < 0.001);
            p.labels[0].text1.text = "M4".into();
            assert!(state.export_stl(&p, &path).is_err());
            assert_eq!(bytes, std::fs::read(&path).unwrap());
            p.labels[0].text1.text = "M3".into();
        }
        state.scope = Scope::All;
        assert!(state.export_stl(&p, &path).is_err());
        state.scope = Scope::Current;
        state.surface = None;
        assert!(p.labels[0].flush());
        assert!(!state.single_material(&p));
        assert!(state.export_stl(&p, &path).is_err());
    }
    #[test]
    fn oversized_label_keeps_stl_available_but_rejects_plate_export() {
        let mut p = Project {
            labels: vec![Label::sample()],
            ..Default::default()
        };
        p.labels[0].width_u = 8.;
        p.labels[0].qty = 50;
        let mut state = Workbench::raised_preview();
        let mut engine = scad_engine::Engine::default();
        let bed = state.bed(&p);
        let jobs = state.jobs(&p.labels);
        assert!(Batch::build(&mut engine, jobs.clone(), bed, &|| false).is_err());
        let batch = Batch::preview(&mut engine, jobs, bed, &|| false).unwrap();
        assert_eq!(batch.count(), 0);
        assert!(batch.placement_error.is_some());
        state.packed = Some(Arc::new(batch));
        let dir = tempfile::tempdir().unwrap();
        state.export_stl(&p, &dir.path().join("long.stl")).unwrap();
        assert!(state.export(&p, &dir.path().join("long.3mf")).is_err());
        assert!(!dir.path().join("long.3mf").exists());
    }
    #[test]
    fn spacing_survives_open_and_matches_the_exported_plates() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("labels/gap.txt");
        let mut state = Workbench {
            spacing: Spacing::load(path.clone()),
            ..Default::default()
        };
        state.spacing.gap = 6.5;
        state.spacing.save().unwrap();
        state.reset_project(&Project::default());
        assert_eq!(state.spacing.gap, 6.5);
        assert_eq!(Spacing::load(path.clone()).gap, 6.5);
        std::fs::write(&path, "NaN").unwrap();
        assert_eq!(Spacing::load(path).gap, 3.);
        let mut printer = crate::baseplate::default_printer();
        printer.width = 90.;
        printer.depth = 90.;
        printer.preset.clear();
        let mut p = Project {
            printer: Some(printer),
            labels: vec![Label::sample()],
            ..Default::default()
        };
        p.labels[0].qty = 3;
        state.scope = Scope::All;
        let batch = Batch::build(
            &mut scad_engine::Engine::default(),
            state.jobs(&p.labels),
            state.bed(&p),
            &|| false,
        )
        .unwrap();
        assert_eq!(batch.count(), 2);
        for (page, width) in [(0, 78.5), (1, 36.)] {
            let geo = batch.plate(page).unwrap();
            let scad_engine::Geometry::Solid(m) = geo.as_ref() else {
                panic!()
            };
            assert!((m.bounds().unwrap().size()[0] - width).abs() < 0.001);
        }
        state.packed = Some(Arc::new(batch));
        let file = dir.path().join("spaced.3mf");
        state.export(&p, &file).unwrap();
        let mut z = zip::ZipArchive::new(std::fs::File::open(&file).unwrap()).unwrap();
        let mut xml = String::new();
        z.by_name("3D/3dmodel.model")
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        assert_eq!(xml.matches("<item ").count(), 3);
        assert!(xml.contains("47.5"));
        state.spacing.gap = 0.;
        assert!(state.export(&p, &file).is_err());
    }
    #[test]
    fn print_library() {
        let mut labels = lines(&Label::sample(), "M3\n# ignore\nM4|A\nM5\tB\nM6");
        assert_eq!(labels.len(), 4);
        assert_eq!(labels[2].text2.text, "B");
        for (i, l) in labels.iter_mut().enumerate() {
            l.text_color = format!("#12345{i}");
            l.width_u = 2.;
        }
        labels[0].qty = 2;
        let mut state = Workbench {
            scope: Scope::All,
            ..Default::default()
        };
        assert!(crate::queue::validate(&state.jobs(&labels)).is_err());
        state.scope = Scope::Checked;
        for l in &labels[..2] {
            state.checked.insert(l.id.clone());
        }
        let jobs = state.jobs(&labels);
        assert_eq!(jobs[0].copies(), 2);
        let mut h = project::History::default();
        h.set_labels(labels.clone(), Defaults::default()).unwrap();
        h.set_jobs(jobs.clone()).unwrap();
        h.undo();
        assert!(h.project().jobs.is_empty());
        h.redo();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("labels.mwb");
        let json = dir.path().join("labels.json");
        backup(&json, &labels, &Defaults::default()).unwrap();
        let mut imported = vec![];
        import(&json, &mut imported, &mut Defaults::default()).unwrap();
        assert_eq!(imported, labels);
        import(&json, &mut imported, &mut Defaults::default()).unwrap();
        validate(&imported).unwrap();
        project::save(&path, h.project()).unwrap();
        assert_eq!(&project::open(&path).unwrap(), h.project());
        let batch = Batch::build(
            &mut scad_engine::Engine::default(),
            jobs,
            Bed::new(None),
            &|| false,
        )
        .unwrap();
        let file = dir.path().join("labels.3mf");
        batch.export(h.project(), &file, None).unwrap();
        let mut z = zip::ZipArchive::new(std::fs::File::open(file).unwrap()).unwrap();
        let mut read = |entry: &str| {
            let mut s = String::new();
            z.by_name(entry).unwrap().read_to_string(&mut s).unwrap();
            s
        };
        let config = read("Metadata/model_settings.config");
        assert_eq!(config.matches("Flush text and icons").count(), 2);
        assert!(config.contains(r#"key="extruder" value="3""#));
        assert_eq!(read("3D/3dmodel.model").matches("<item ").count(), 3);
        let settings: serde_json::Value =
            serde_json::from_str(&read("Metadata/project_settings.config")).unwrap();
        assert_eq!(
            settings["filament_colour"],
            serde_json::json!(["#FFFFFF", "#123450", "#123451"])
        );
    }
    #[test]
    fn invalid_paste_retains_text() {
        let mut w = Workbench {
            paste: Some("a".repeat(201)),
            ..Default::default()
        };
        let mut list = vec![];
        assert!(w.add_lines(&mut list, &Defaults::default()).is_err());
        assert_eq!(w.paste.unwrap().len(), 201);
        assert!(list.is_empty());
    }
}
