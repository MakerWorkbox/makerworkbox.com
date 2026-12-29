use super::{engine::Plan, *};
use crate::{Desktop, project};
use eframe::egui::{self, Button, Color32, DragValue, Ui};
use std::{io::Read, path::Path, sync::LazyLock};
use workbox_cad_ui::theme::primary;
mod diagram;
mod table;

#[test]
fn stock_material_edit_flows_to_only_the_assigned_parts() {
    use egui_kittest::{Harness, kittest::Queryable};
    let editor = Workbench {
        section: 1,
        ..Default::default()
    };
    let mut job = Job::cabinet();
    job.assign(0, 1);
    let mut h = Harness::new_ui_state(
        |ui, (editor, job): &mut (Workbench, Job)| editor.sidebar(ui, job, None),
        (editor, job),
    );
    h.run();
    h.get_by_label("Material").click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.get_by_label("Material").type_text("Birch");
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    let job = &h.state().1;
    assert_eq!(job.stock[0].material, "Birch");
    assert_eq!(job.parts[1].material, "Birch");
    assert_eq!(job.parts[0].material, job.stock[1].material);
    job.validate().unwrap();
}

static SAMPLE: LazyLock<Design> = LazyLock::new(Design::default);
static FRAME: LazyLock<Design> = LazyLock::new(|| Design {
    job: Job::frame(),
    choice: 0,
});
#[derive(Default)]
pub struct Workbench {
    mode: Option<Mode>,
    cached: Option<Job>,
    plans: Vec<Plan>,
    page: usize,
    step: Option<usize>,
    section: usize,
    selected: usize,
    offcuts: bool,
    chosen: usize,
    sheet_editor: bool,
    reveal: bool,
    selected_id: Option<String>,
    selected_copy: Option<usize>,
    cell_error: Option<String>,
}
impl Workbench {
    pub(crate) fn design<'a>(&self, project: &'a project::Project) -> &'a Design {
        match self.mode {
            None => project.cuts.as_ref().unwrap_or(&SAMPLE),
            Some(mode) => project
                .cuts
                .iter()
                .chain(&project.other_cuts)
                .find(|d| d.job.mode == mode)
                .unwrap_or(if mode == Mode::Linear {
                    &FRAME
                } else {
                    &SAMPLE
                }),
        }
    }

    pub(crate) fn sheet_preview() -> Self {
        Self {
            sheet_editor: true,
            section: 2,
            page: 1,
            ..Default::default()
        }
    }
    pub(crate) fn save_report(&self, p: &project::Project, path: &Path) -> Result<(), String> {
        project::write(path, print::report(self.design(p), p)?.as_bytes())
    }
    pub fn ready(&self) -> bool {
        self.cached.is_some() && !self.plans.is_empty()
    }
    pub fn export(&self, path: &Path) -> Result<(), String> {
        let job = self.cached.as_ref().ok_or("Open a cutting plan first.")?;
        project::write(
            path,
            &serde_json::to_vec_pretty(&job.portable()).map_err(|e| e.to_string())?,
        )
    }
    pub(crate) fn view(&self) -> (usize, Option<usize>, bool) {
        (self.page, self.step, self.offcuts)
    }
    pub(crate) fn select_cut(&mut self, page: usize, step: Option<usize>) -> Result<(), String> {
        let layout = self.plans[self.chosen]
            .layouts
            .get(page)
            .ok_or("Unknown stock page.")?;
        if step.is_some_and(|i| i >= layout.cuts.len()) {
            return Err("Unknown cut step.".into());
        }
        self.page = page;
        self.step = step;
        self.offcuts = false;
        Ok(())
    }
    pub(crate) fn snapshot(&mut self, d: &Design) -> serde_json::Value {
        self.refresh(d);
        let alternatives:Vec<_>=self.plans.iter().map(|p|if let Some(e)=&p.conflict {serde_json::json!({"error":e})}else{serde_json::json!({
            "placed":p.count(),"cuts":p.cuts(),"unplaced":p.unplaced.len(),"utilizationPercent":p.utilization(),"waste":(p.total-p.used).max(0.)
        })}).collect();
        serde_json::json!({"job":d.job,"choice":d.choice,"alternatives":alternatives,"plan":self.plans[d.choice],"page":self.page,"step":self.step,"offcuts":self.offcuts})
    }
    fn follow_part(&mut self) {
        self.selected_copy = None;
        let Some(plan) = self.plans.get(self.chosen) else {
            return;
        };
        let contains =
            |layout: &engine::Layout| layout.placements.iter().any(|p| p.part == self.selected);
        if !plan.layouts.get(self.page).is_some_and(contains)
            && let Some(page) = plan.layouts.iter().position(contains)
        {
            self.page = page;
            self.step = None;
        }
    }
    fn refresh(&mut self, d: &Design) {
        if self.cached.as_ref() != Some(&d.job) {
            let page = if self.sheet_editor { self.page } else { 0 };
            self.cached = Some(d.job.clone());
            self.plans = engine::optimize(&d.job);
            self.step = None;
            self.selected_copy = None;
            self.page = page.min(self.plans[d.choice].layouts.len().saturating_sub(1));
        }
        if self.chosen != d.choice {
            self.page = 0;
            self.step = None;
            self.chosen = d.choice;
        }
    }
}
fn import(path: &Path) -> Result<Job, String> {
    let mut bytes = vec![];
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    file.take(4_194_305)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 4_194_304 {
        return Err("Choose a cut project under 4 MiB.".into());
    }
    Job::parse(&bytes)
}
fn dimension(
    ui: &mut Ui,
    value: &mut f64,
    scale: f64,
    allow_zero: bool,
    width: f32,
) -> egui::Response {
    let mut d = *value / scale;
    let low = if allow_zero { 0. } else { 0.00001 };
    let high = if allow_zero { 1000. } else { 1e6 };
    let response = ui.add_sized(
        [width, 26.],
        DragValue::new(&mut d)
            .update_while_editing(false)
            .speed(0.1 / scale)
            .max_decimals(5)
            .range(low / scale..=high / scale),
    );
    if response.changed() {
        *value = d * scale;
    }
    response
}
fn select<T: Copy + PartialEq>(
    ui: &mut Ui,
    id: &str,
    active: &mut T,
    options: &[(T, &str)],
) -> egui::Response {
    let name = options
        .iter()
        .find(|(v, _)| v == active)
        .map_or("", |(_, s)| *s);
    egui::ComboBox::from_id_salt(id)
        .selected_text(name)
        .width(if id == "grain" {
            ui.available_width()
        } else {
            157.
        })
        .show_ui(ui, |ui| {
            for &(value, title) in options {
                ui.selectable_value(active, value, title);
            }
        })
        .response
}
fn settings(ui: &mut Ui, job: &mut Job, blades: Option<&mut Blades>) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [96., 26.],
            egui::Label::new("Units").halign(egui::Align::Min),
        );
        select(
            ui,
            "units",
            &mut job.units,
            &[(Units::Mm, "Millimeters"), (Units::In, "Inches")],
        );
    });
    if job.units == Units::In {
        ui.horizontal(|ui| {
            let mut fraction = job.inch_format == Some(Inches::Fraction);
            if ui
                .checkbox(&mut fraction, "Fractions")
                .on_hover_text("Non-exact fractions stay decimal to preserve cut positions.")
                .changed()
            {
                job.inch_format = Some(if fraction {
                    Inches::Fraction
                } else {
                    Inches::Decimal
                });
            }
            if fraction {
                let mut den = job.fraction_precision.unwrap_or(16);
                select(
                    ui,
                    "resolution",
                    &mut den,
                    &[
                        (2, "1/2"),
                        (4, "1/4"),
                        (8, "1/8"),
                        (16, "1/16"),
                        (32, "1/32"),
                        (64, "1/64"),
                    ],
                );
                if den != job.fraction_precision.unwrap_or(16) {
                    job.fraction_precision = Some(den);
                }
            }
        });
    }
    let scale = job.scale();
    let linear = job.linear();
    if let Some(b) = blades {
        b.selector(ui, job);
    }
    let s = &mut job.settings;
    egui::Grid::new("allowance")
        .min_col_width(96.)
        .num_columns(2)
        .show(ui, |ui| {
            ui.label("Blade kerf");
            if dimension(ui, &mut s.kerf, scale, true, 157.).changed() {
                s.blade_profile_id = None;
            }
            ui.end_row();
            ui.label("Edge trim");
            dimension(ui, &mut s.trim, scale, true, 157.);
            ui.end_row();
        });
    if !linear {
        sheet_options(ui, s, scale, 50.);
        if !job.sheet_settings.is_empty() {
            ui.horizontal(|ui| {
                ui.small(format!("Sheet overrides ({})", job.sheet_settings.len()));
                if ui.small_button("Reset all sheets").clicked() {
                    job.sheet_settings.clear();
                }
            });
        }
    }
}
fn sheet_options(ui: &mut Ui, s: &mut Settings, scale: f64, default_width: f64) {
    egui::Grid::new("cut-options")
        .min_col_width(96.)
        .num_columns(2)
        .show(ui, |ui| {
            ui.label("Cutting mode");
            select(
                ui,
                "mode",
                &mut s.algorithm,
                &[
                    (Algorithm::Auto, "CNC · automatic"),
                    (Algorithm::Guillotine, "CNC · mixed cuts"),
                    (Algorithm::Strip, "Guillotine · strips"),
                ],
            );
            ui.end_row();
            if s.algorithm == Algorithm::Strip {
                ui.label("First cuts");
                let mut dir = s.strip_direction.unwrap_or(Direction::Horizontal);
                select(
                    ui,
                    "direction",
                    &mut dir,
                    &[
                        (Direction::Mixed, "Compare both"),
                        (Direction::Horizontal, "Horizontal"),
                        (Direction::Vertical, "Vertical"),
                    ],
                );
                if dir != s.strip_direction.unwrap_or(Direction::Horizontal) {
                    s.strip_direction = Some(dir);
                }
                ui.end_row();
            }
            ui.label("Prefer");
            select(
                ui,
                "objective",
                &mut s.objective,
                &[
                    (Objective::Alignment, "Aligned parts"),
                    (Objective::Cuts, "Fewer cuts"),
                    (Objective::Offcut, "Larger offcuts"),
                    (Objective::Material, "Less stock"),
                ],
            );
            ui.end_row();
            ui.label("Offcuts");
            let mut mode = match s.min_usable_offcut_width {
                None => 0,
                Some(0.) => 1,
                _ => 2,
            };
            select(
                ui,
                "offcut",
                &mut mode,
                &[
                    (0, "Automatic from parts"),
                    (1, "All sizes"),
                    (2, "Minimum width"),
                ],
            );
            s.min_usable_offcut_width = match mode {
                0 => None,
                1 => Some(0.),
                _ => Some(
                    s.min_usable_offcut_width
                        .filter(|&v| v > 0.)
                        .unwrap_or(default_width),
                ),
            };
            ui.end_row();
            if let Some(min) = &mut s.min_usable_offcut_width
                && *min > 0.
            {
                ui.label("Min. width");
                dimension(ui, min, scale, false, 157.);
                ui.end_row();
            }
        });
}
fn local_settings(ui: &mut Ui, job: &mut Job, layout: &engine::Layout) {
    let id = &layout.instance;
    let before = job.settings_for(id);
    let mut after = before.clone();
    let width = layout
        .placements
        .iter()
        .map(|p| p.rect.w.min(p.rect.h))
        .fold(f64::INFINITY, f64::min);
    ui.push_id(("sheet-options", id), |ui| {
        sheet_options(ui, &mut after, job.scale(), width)
    });
    if before != after {
        job.sheet_settings
            .entry(id.clone())
            .or_default()
            .update(&before, &after);
    }
    if ui
        .add_enabled(
            job.sheet_settings.contains_key(id),
            Button::new("Reset this sheet"),
        )
        .clicked()
    {
        job.sheet_settings.remove(id);
    }
    ui.small("Changes apply only to the parts assigned to this sheet.");
}
fn row_details(ui: &mut Ui, r: &mut Row, scale: f64, linear: bool) {
    crate::shell::field_response(ui, "Material", |ui| {
        let id = ui.make_persistent_id(("stock-material", &r.id));
        let mut value = ui
            .data_mut(|d| d.remove_temp::<(String, String)>(id))
            .filter(|(old, _)| old == &r.material)
            .map_or_else(|| r.material.clone(), |(_, s)| s);
        let response = ui.add(
            egui::TextEdit::singleline(&mut value)
                .id(id)
                .desired_width(f32::INFINITY)
                .char_limit(200),
        );
        if response.has_focus() {
            ui.data_mut(|d| d.insert_temp(id, (r.material.clone(), value)));
        } else if response.lost_focus()
            && !ui.input(|i| i.key_pressed(egui::Key::Escape))
            && !value.trim().is_empty()
        {
            r.material = value;
        }
        response
    });
    if !linear {
        crate::shell::field_response(ui, "Thickness", |ui| {
            dimension(ui, &mut r.thickness, scale, false, ui.available_width())
        });
        return;
    }
    ui.columns(2, |cols| {
        let id = cols[0].small("Thickness").id;
        let width = cols[0].available_width();
        dimension(&mut cols[0], &mut r.thickness, scale, false, width).labelled_by(id);
        let ui = &mut cols[1];
        let id = ui.small("Width").id;
        dimension(ui, &mut r.width, scale, false, ui.available_width()).labelled_by(id);
    });
}
impl Workbench {
    fn sidebar(&mut self, ui: &mut Ui, job: &mut Job, blades: Option<&mut Blades>) {
        let section = crate::shell::tab_strip(
            ui,
            ui.available_width(),
            &[
                &format!("Parts ({})", job.parts.len()),
                &format!("Stock ({})", job.stock.len()),
                "Setup",
            ],
            self.section,
        );
        let old = self.section;
        let before = self.selected_id.clone();
        self.draw_section(ui, job, blades, old);
        if old == 0 && before.is_some() && before != self.selected_id {
            self.follow_part();
        }
        if old != section {
            self.selected_id = None;
            self.section = section;
            self.cell_error = None;
            self.selected = 0;
            self.sheet_editor = false;
        }
    }
    fn draw_section(
        &mut self,
        ui: &mut Ui,
        job: &mut Job,
        blades: Option<&mut Blades>,
        section: usize,
    ) {
        if section == 2 {
            ui.add(
                egui::TextEdit::singleline(&mut job.name)
                    .desired_width(f32::INFINITY)
                    .char_limit(200)
                    .hint_text("Plan name"),
            );
            let layout = self.plans[self.chosen]
                .layouts
                .get(self.page)
                .filter(|_| !job.linear());
            if let Some(l) = layout {
                let mark = if job.sheet_settings.contains_key(&l.instance) {
                    " •"
                } else {
                    ""
                };
                let sheet = format!("Sheet {}{mark}", self.page + 1);
                self.sheet_editor = crate::shell::tab_strip(
                    ui,
                    ui.available_width(),
                    &["Plan settings", &sheet],
                    usize::from(self.sheet_editor),
                ) == 1;
            } else {
                self.sheet_editor = false;
            }
            if self.sheet_editor
                && let Some(l) = layout
            {
                local_settings(ui, job, l);
                ui.separator();
                ui.strong(format!("Assigned parts ({})", l.placements.len()));
                let mut counts = BTreeMap::new();
                for p in &l.placements {
                    *counts.entry(p.part).or_insert(0) += 1;
                }
                for (i, count) in counts {
                    let r = &job.parts[i];
                    if crate::shell::list_row(
                        ui,
                        false,
                        format!("{count}×  {}", r.label),
                        format!("{} × {}", job.dim(r.length), job.dim(r.width)),
                    )
                    .on_hover_text("Edit this part in project settings. Changes affect all copies.")
                    .clicked()
                    {
                        self.sheet_editor = false;
                        self.section = 0;
                        self.selected = i;
                        self.reveal = true;
                    }
                }
                return;
            }
            settings(ui, job, blades);
            return;
        }
        let stock = section == 1;
        let linear = job.linear();
        let scale = job.scale();
        let rows = if stock { &job.stock } else { &job.parts };
        if !self.reveal
            && let Some(id) = &self.selected_id
            && let Some(i) = rows.iter().position(|r| &r.id == id)
        {
            self.selected = i;
        }
        self.selected = self.selected.min(rows.len() - 1);
        let previous = self.selected;
        let linked = if stock { job.groups() } else { Vec::new() };
        let before = stock.then(|| job.stock.clone());
        self.rows(ui, job, stock);
        if stock {
            ui.push_id((stock, job.stock[previous].id.clone()), |ui| {
                row_details(ui, &mut job.stock[previous], scale, linear)
            });
            for (g, old) in before.unwrap().iter().enumerate() {
                let s = &job.stock[g];
                if s.material != old.material
                    || s.thickness != old.thickness
                    || linear && s.width != old.width
                {
                    for &i in &linked[g] {
                        job.assign(i, g);
                    }
                }
            }
        } else {
            let active = job.group(&job.parts[self.selected]);
            crate::shell::field_response(ui, "Stock", |ui| {
                egui::ComboBox::from_id_salt("stock-link")
                    .width(ui.available_width())
                    .wrap_mode(egui::TextWrapMode::Truncate)
                    .selected_text(
                        active
                            .map(|i| job.stock_name(i))
                            .unwrap_or_else(|| "Choose stock".into()),
                    )
                    .show_ui(ui, |ui| {
                        for i in 0..job.stock.len() {
                            if ui
                                .selectable_label(active == Some(i), job.stock_name(i))
                                .on_hover_text(&job.stock[i].label)
                                .clicked()
                            {
                                job.assign(self.selected, i);
                                self.reveal = true;
                            }
                        }
                    })
                    .response
            });
        }
        let removable = !stock || linked[self.selected].is_empty();
        let rows = if stock {
            &mut job.stock
        } else {
            &mut job.parts
        };
        let n = rows.len();
        ui.horizontal(|ui| {
            let w = (ui.available_width() - ui.spacing().item_spacing.x) / 2.;
            if ui
                .add_sized([w, 28.], Button::new("Duplicate"))
                .on_hover_text(if stock {
                    "Create a separate stock row. Increase Qty to supply more of the same stock."
                } else {
                    "Duplicate this part with the same stock."
                })
                .clicked()
            {
                let mut r = rows[self.selected].clone();
                let prefix = if stock { "Stock" } else { "Part" };
                let mut i = rows.len() + 1;
                while rows.iter().any(|r| r.id == format!("{prefix}-{i}")) {
                    i += 1;
                }
                r.id = format!("{prefix}-{i}");
                r.label = format!("{prefix} {i}");
                r.quantity = 1;
                rows.push(r);
                self.selected = n;
                self.reveal = true;
            }
            if ui
                .add_enabled_ui(n > 1 && removable, |ui| {
                    ui.add_sized([w, 28.], Button::new("Remove"))
                })
                .inner
                .on_disabled_hover_text(if !removable {
                    "Move the linked parts to another stock first."
                } else {
                    "Keep at least one row."
                })
                .clicked()
            {
                let id = rows.remove(self.selected).id;
                if stock {
                    job.sheet_settings
                        .retain(|key, _| key.rsplit_once(':').is_none_or(|(row, _)| row != id));
                }
                self.selected = self.selected.min(n - 2);
            }
        });
        self.selected_id = Some(rows[self.selected].id.clone());
        if stock && rows.len() > n {
            for &i in &linked[previous] {
                job.assign(i, previous);
            }
        }
    }
}
fn saved_plan(project: &project::Project, mode: Mode) -> Option<&Design> {
    project
        .cuts
        .iter()
        .chain(&project.other_cuts)
        .find(|d| d.job.mode == mode)
}
fn confirm_plan(action: &str, d: &Design) -> bool {
    let kind = if d.job.linear() { "linear" } else { "panel" };
    rfd::MessageDialog::new()
        .set_title("Cut optimizer")
        .set_description(format!(
            "{action} the {kind} plan “{}” in this project?",
            d.job.name
        ))
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        == rfd::MessageDialogResult::Yes
}
impl Desktop {
    pub fn cut_ui(&mut self, ui: &mut Ui) {
        let mut sample = None;
        let active = self.cutter.design(self.history.project()).job.mode;
        let mut next_mode = active;
        let mut remove = false;
        crate::shell::tools(ui, self.mark.id(), crate::Tab::Cuts, |ui| {
            next_mode = if crate::shell::tab_strip(
                ui,
                174.,
                &["Linear", "Sheets"],
                usize::from(active == Mode::Sheet),
            ) == 0
            {
                Mode::Linear
            } else {
                Mode::Sheet
            };
            ui.separator();
            if let Some(s) = &self.session {
                s.controls(ui, self.history.revision());
            }
            if let Some(b) = &mut self.blades {
                b.button(ui, &self.cutter.design(self.history.project()).job);
            }
            ui.menu_button("Examples", |ui| {
                if ui.button("Cabinet · sheets").clicked() {
                    sample = Some(Job::cabinet());
                    ui.close();
                }
                if ui.button("Workshop frame · linear").clicked() {
                    sample = Some(Job::frame());
                    ui.close();
                }
            });
            if ui
                .button("Import JSON…")
                .on_hover_text("Open a Cut Optimizer JSON project")
                .clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("Cut Optimizer", &["json"])
                    .pick_file()
            {
                if let Some(s) = &self.session {
                    s.disconnect();
                }
                match import(&path) {
                    Ok(j) => sample = Some(j),
                    Err(e) => self.error = Some(e),
                }
            }
        });
        if let Some(e) = &self.error {
            egui::Panel::top("cut-error").show(ui, |ui| {
                ui.colored_label(ui.visuals().error_fg_color, e);
            });
        }
        if let Some(job) = sample {
            if let Some(previous) = saved_plan(self.history.project(), job.mode)
                && !confirm_plan("Replace", previous)
            {
                return;
            }
            next_mode = job.mode;
            self.error = Design::preferred(job)
                .and_then(|d| self.history.set_cuts(d))
                .err();
            if self.error.is_none() {
                self.cutter = Default::default();
            }
        }
        let mut d = self.cutter.design(self.history.project()).clone();
        let example = saved_plan(self.history.project(), d.job.mode).is_none();
        let mut add = false;
        self.cutter.refresh(&d);
        let mut optimize = false;
        let canvas = crate::shell::sidebar(ui, "cut-inputs", |ui| {
            if example {
                ui.horizontal(|ui| {
                    ui.weak("Example plan");
                    add = ui
                        .button("Add to project")
                        .on_hover_text("Editing this example also adds it to the project.")
                        .clicked();
                });
            }
            ui.push_id(d.job.linear(), |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    self.cutter.sidebar(ui, &mut d.job, self.blades.as_mut());
                    if !example && self.cutter.section == 2 {
                        ui.add_space(12.);
                        remove = ui.button("Remove plan…").clicked();
                    }
                });
            });
        });
        if remove && confirm_plan("Remove", &d) {
            self.history.remove_cuts(d.job.linear());
            self.cutter = Default::default();
            ui.ctx().request_repaint();
            return;
        }
        if let Some(b) = &mut self.blades {
            b.dialog(ui.ctx(), &mut d.job);
        }
        if add || d.job != self.cutter.design(self.history.project()).job {
            let result = if self.cutter.sheet_editor || d.validate().is_ok() {
                Ok(d)
            } else {
                Design::preferred(d.job)
            };
            self.error = result.and_then(|next| self.history.set_cuts(next)).err();
            d = self.cutter.design(self.history.project()).clone();
        }
        if next_mode != d.job.mode {
            if let Some(s) = &self.session {
                s.disconnect();
            }
            self.cutter = Workbench {
                mode: Some(next_mode),
                ..Default::default()
            };
            ui.ctx().request_repaint();
            return;
        }
        self.cutter.refresh(&d);
        let previous = self.cutter.view();
        let panel=canvas.show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {

                let project = self.history.project();
                let both = project.other_cuts.is_some();
                let label = if both { "Print both…" } else if project.cuts.as_ref().is_some_and(|saved|saved.job.mode != d.job.mode) { "Print project…" } else { "Print plan…" };
                if ui.button(label)
                    .on_hover_text("Save printable HTML for all plans in this project. Add examples first to include them. Open in a browser to print or save as PDF.")
                    .clicked() && let Some(path) = rfd::FileDialog::new()
                        .set_file_name("cut-list.html").add_filter("HTML", &["html"]).save_file()
                {
                    self.error = self.cutter.save_report(project,&path).err();
                }
                crate::shell::export_dropdown(ui,true,|ui|{
                if d.job.has_links() && ui.button("Linked plan JSON…").on_hover_text("Keeps stock assignments for Maker Workbox Desktop.").clicked()
                    && let Some(path)=rfd::FileDialog::new().set_file_name("linked-plan.json").add_filter("JSON",&["json"]).save_file(){
                    self.error=serde_json::to_vec_pretty(&d.job).map_err(|e|e.to_string()).and_then(|bytes|project::write(&path,&bytes)).err();
                }
                if ui
                    .button(if d.job.has_links() {"Web JSON without links…"}else{"Active plan JSON…"})
                    .on_hover_text("Portable Cut Optimizer JSON uses dimensions and material to match stock.")
                    .clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .set_file_name("project.cutcraft.json")
                        .add_filter("JSON", &["json"])
                        .save_file()
                {
                    self.error = self.cutter.export(&path).err();
                }
                if ui.button("Cut coordinates…").clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .set_file_name("cut-plan.json")
                        .add_filter("JSON", &["json"])
                        .save_file()
                {
                    self.error = self.cutter.plan_file(&path).err();
                }
                if ui.button("Offcuts…").on_hover_text("Reuse trimmed stock with zero additional edge trim. Keep the original parts list.").clicked() {
                    self.error = self.cutter.plans[d.choice]
                        .offcuts(&d.job)
                        .and_then(|j| {
                            if let Some(path) = rfd::FileDialog::new()
                                .set_file_name("offcuts.cutcraft.json")
                                .add_filter("JSON", &["json"])
                                .save_file()
                            {
                                project::write(
                                    &path,
                                    &serde_json::to_vec_pretty(&j).map_err(|e| e.to_string())?,
                                )?;
                            }
                            Ok(())
                        })
                        .err();
                }
                });
                if self.cutter.plans.len() > 1 {
                    ui.add_enabled_ui(!example,|ui| {ui.horizontal(|ui|{ui.label("Compare");
                    for i in 0..self.cutter.plans.len() {
                        if let Some(e)=&self.cutter.plans[i].conflict{
                            ui.add_enabled(false,Button::new((i+1).to_string())).on_disabled_hover_text(e);
                            continue;
                        }
                        if ui
                            .selectable_value(&mut d.choice, i, (i + 1).to_string())
                            .changed()
                        {
                            self.error = self.history.set_cuts(d.clone()).err();
                        }
                    }
                    });});
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    optimize = ui.add_enabled(!example, primary("Optimize")).on_disabled_hover_text("Add this plan to the project first.").clicked();
                });
            });
            if optimize && let Some(choice)=self.cutter.plans.iter().position(|p|p.conflict.is_none()){
                    d.choice=choice;
                    self.error=self.history.set_cuts(d.clone()).err();
                    self.cutter.cached=None;
            }
            self.cutter.refresh(&d);
            self.cutter.output(ui, &d.job);
        });
        if let Some(session) = &mut self.session {
            let Some(panel) = panel else {
                session.pause_for_dialog(ui.ctx());
                return;
            };
            let ready = previous == self.cutter.view() && !egui::Popup::is_any_open(ui.ctx());
            session.dispatch(
                ui.ctx(),
                &mut self.history,
                ready,
                panel.response.rect,
                Some(&mut self.cutter),
            );
        }
    }
}

#[test]
fn switching_cut_tabs_is_read_only() {
    let mut history = project::History::default();
    let mut bench = Workbench::default();
    let mut panel = Design::default();
    panel.job.name = "Panel custom".into();
    history.set_cuts(panel.clone()).unwrap();
    let revision = history.revision();
    bench.mode = Some(Mode::Linear);
    assert!(bench.design(history.project()).job.linear());
    assert_eq!(history.revision(), revision);
    let mut linear = bench.design(history.project()).clone();
    linear.job.name = "Linear custom".into();
    history.set_cuts(linear.clone()).unwrap();
    let revision = history.revision();
    bench.mode = Some(Mode::Sheet);
    assert_eq!(bench.design(history.project()), &panel);
    bench.mode = Some(Mode::Linear);
    assert_eq!(bench.design(history.project()), &linear);
    assert_eq!(history.revision(), revision);
    history.remove_cuts(true);
    assert_eq!(history.project().cuts.as_ref(), Some(&panel));
    assert!(history.project().other_cuts.is_none());
    history.undo();
    assert_eq!(bench.design(history.project()), &linear);
}

#[test]
fn row_and_stock_switches_commit_the_edited_length() {
    use egui_kittest::{Harness, kittest::Queryable};
    for target in ["2", "Stock (2)"] {
        let mut h = Harness::new_ui_state(
            |ui, (editor, job): &mut (Workbench, Job)| editor.sidebar(ui, job, None),
            (Workbench::default(), Job::cabinet()),
        );
        h.set_size(egui::vec2(510., 1000.));
        h.run();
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
        h.get_by_label(target).click();
        h.run();
        assert_eq!(h.state().1.parts[0].length, 321., "switching to {target}");
    }
}

#[test]
fn undo_then_remove_follows_the_part_id() {
    use egui_kittest::{Harness, kittest::Queryable};
    let mut history = project::History::default();
    let original = Design::default();
    let target = original.job.parts[10].id.clone();
    history.set_cuts(original.clone()).unwrap();
    let mut h = Harness::new_ui_state(
        |ui, (editor, history): &mut (Workbench, project::History)| {
            let mut design = editor.design(history.project()).clone();
            editor.sidebar(ui, &mut design.job, None);
            if design.job != editor.design(history.project()).job {
                history
                    .set_cuts(Design::preferred(design.job).unwrap())
                    .unwrap();
            }
        },
        (Workbench::default(), history),
    );
    h.set_size(egui::vec2(510., 1000.));
    h.run();
    for label in ["2", "Remove", "10"] {
        h.get_by_label(label).click();
        h.run();
    }
    assert_eq!(h.state().0.selected_id.as_ref(), Some(&target));
    h.state_mut().1.undo();
    h.run();
    h.get_by_label("Remove").click();
    h.run();
    let (editor, history) = h.state();
    let mut expected = original.job.parts;
    expected.retain(|part| part.id != target);
    assert_eq!(editor.design(history.project()).job.parts, expected);
}
