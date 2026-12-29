use super::{LIMIT, Pocket, Shape, Tools, svg};
use crate::{project, shell};
use eframe::egui::{self, Ui};
use serde::{Deserialize, Serialize};
use std::{fs::File, io::Read, path::Path};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    version: u8,
    tools: Tools,
}

fn read(path: &Path) -> Result<String, String> {
    const MAX: u64 = 1024 * 1024;
    let mut text = String::new();
    File::open(path)
        .and_then(|f| f.take(MAX + 1).read_to_string(&mut text))
        .map_err(|e| e.to_string())?;
    if text.len() as u64 > MAX {
        return Err("Choose a file up to 1 MB.".into());
    }
    Ok(text)
}

fn load(text: &str) -> Result<Tools, String> {
    let file: Profile = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if file.version != 1 || file.tools.pockets.is_empty() {
        return Err("Choose a version 1 tool profile with at least one pocket.".into());
    }
    file.tools.validate([2000., 2000., 1000.])?;
    Ok(file.tools)
}

fn save(tools: Tools) -> Result<(), String> {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("Tool profile", &["json"])
        .set_file_name("tools.json")
        .save_file()
    else {
        return Ok(());
    };
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
    {
        return Err("Save the tool profile as a .json file.".into());
    }
    let bytes = serde_json::to_vec(&Profile { version: 1, tools }).map_err(|e| e.to_string())?;
    project::write(&path, &bytes)
}

impl Pocket {
    pub(super) fn new(size: [f64; 3], shape: Shape) -> Self {
        let side = 12f64.min(size[0] - 1.).min(size[1] - 1.).max(0.1);
        Self {
            name: String::new(),
            shape,
            width: side,
            length: (size[1] - 1.).clamp(side, 24.),
            x: 0.,
            y: 0.,
            angle: 0.,
            depth: size[2].min(8.),
            clearance: 0.2,
        }
    }

    fn title(&self, i: usize) -> String {
        let label = if self.name.trim().is_empty() {
            match self.shape {
                Shape::Rectangle => "Rectangle",
                Shape::Capsule => "Capsule",
                Shape::Ellipse => "Ellipse",
                Shape::Outline(_) => "Imported outline",
            }
        } else {
            self.name.trim()
        };
        format!("{} · {label}", i + 1)
    }

    fn edit(&mut self, ui: &mut Ui, size: [f64; 3]) {
        shell::field_response(ui, "Name", |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.name)
                    .char_limit(64)
                    .hint_text("Tool name"),
            )
        });
        if matches!(self.shape, Shape::Outline(_)) {
            ui.weak("Imported outline · dimensions in mm");
        } else {
            shell::field_response(ui, "Shape", |ui| {
                let options = [
                    (Shape::Rectangle, "Rectangle"),
                    (Shape::Ellipse, "Ellipse"),
                    (Shape::Capsule, "Capsule"),
                ];
                egui::ComboBox::from_id_salt("shape")
                    .selected_text(
                        options
                            .iter()
                            .find(|(s, _)| s == &self.shape)
                            .map_or("", |v| v.1),
                    )
                    .width(ui.available_width())
                    .show_ui(ui, |ui| {
                        for (shape, title) in options {
                            ui.selectable_value(&mut self.shape, shape, title);
                        }
                    })
                    .response
            });
        }
        shell::dimension(ui, "Width", &mut self.width, 0.1, 1000.);
        shell::dimension(ui, "Length", &mut self.length, 0.1, 1000.);
        shell::dimension(ui, "Cut depth", &mut self.depth, 0.1, 1000.);
        shell::dimension(ui, "Clearance", &mut self.clearance, 0., 10.);
        ui.weak(format!(
            "Up to {:.2} mm deep. Clearance applies to each side.",
            size[2]
        ));
        shell::dimension(ui, "X · right", &mut self.x, -1000., 1000.);
        shell::dimension(ui, "Y · back", &mut self.y, -1000., 1000.);
        shell::field_response(ui, "Rotation", |ui| {
            ui.add_sized(
                [ui.available_width(), 28.],
                egui::DragValue::new(&mut self.angle)
                    .range(-360.0..=360.)
                    .suffix("°"),
            )
        });
    }
}

#[derive(Default, Clone)]
struct Editor {
    selected: usize,
    error: Option<String>,
    pending: Option<(Tools, [f64; 3], Tools)>,
    worker: Option<Worker>,
    revision: u64,
    last_frame: u64,
}

type Worker = std::sync::Arc<std::sync::Mutex<std::sync::mpsc::Receiver<Result<Pocket, String>>>>;

type Outline = (Vec<super::Point>, f64, f64);
fn outline(size: [f64; 3], name: &str, (points, width, length): Outline) -> Pocket {
    Pocket {
        name: name.chars().filter(|c| !c.is_control()).take(64).collect(),
        width,
        length,
        ..Pocket::new(size, Shape::Outline(points))
    }
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

impl Editor {
    fn start_scad(&mut self, size: [f64; 3]) -> Result<(), String> {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("OpenSCAD model", &["scad"])
            .pick_file()
        else {
            return Ok(());
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = std::sync::Arc::new(std::sync::Mutex::new(rx));
        let token = std::sync::Arc::downgrade(&worker);
        std::thread::Builder::new()
            .name("pocket-scad".into())
            .stack_size(16 * 1024 * 1024)
            .spawn(move || {
                let result = super::scad::import(&path, &|| token.strong_count() == 0)
                    .map(|data| outline(size, &stem(&path), data));
                let _ = tx.send(result);
            })
            .map_err(|e| e.to_string())?;
        self.worker = Some(worker);
        Ok(())
    }
    fn append(&mut self, draft: &mut Tools, pocket: Pocket) {
        if draft.pockets.len() >= LIMIT {
            self.error = Some("Remove a pocket before importing another.".into());
            return;
        }
        self.selected = draft.pockets.len();
        draft.pockets.push(pocket);
        self.error = None;
    }
}

impl Tools {
    fn import(&mut self, size: [f64; 3], svg_file: bool) -> Result<Option<usize>, String> {
        let dialog = rfd::FileDialog::new();
        let Some(path) = (if svg_file {
            dialog.add_filter("SVG outline", &["svg"])
        } else {
            dialog.add_filter("Tool profile", &["json"])
        })
        .pick_file() else {
            return Ok(None);
        };
        let text = read(&path)?;
        let new = if svg_file {
            vec![outline(size, &stem(&path), svg::parse(&text)?)]
        } else {
            load(&text)?.pockets
        };
        let index = self.pockets.len();
        if index + new.len() > LIMIT {
            return Err(format!("Use up to {LIMIT} pockets per bin."));
        }
        self.pockets.extend(new);
        Ok(Some(index))
    }

    pub fn ui(&mut self, ui: &mut Ui, size: [f64; 3]) {
        shell::section(ui, "Tool pockets");
        let key = ui.scope_id().with("tool-editor");
        let mut editor = ui.data(|d| d.get_temp::<Editor>(key)).unwrap_or_default();
        let revision = ui
            .data(|d| d.get_temp::<u64>(egui::Id::unique("tools-revision")))
            .unwrap_or_default();
        let now = ui.ctx().cumulative_frame_nr();
        if editor.revision != revision || now > editor.last_frame + 1 {
            editor.worker = None;
        }
        editor.revision = revision;
        editor.last_frame = now;
        // Keep an oversized import editable without recording it in project history.
        let mut draft = editor
            .pending
            .take()
            .filter(|(base, previous, _)| base == self && *previous == size)
            .map_or_else(|| self.clone(), |(_, _, draft)| draft);
        ui.weak(format!(
            "{:.1} × {:.1} mm usable · Origin at center",
            size[0], size[1]
        ));
        let mut open_photo = false;
        ui.add_enabled_ui(
            draft.pockets.len() < LIMIT && editor.worker.is_none(),
            |ui| {
                ui.columns(2, |cols| {
                    if cols[0]
                        .add_sized(
                            [cols[0].available_width(), 28.],
                            egui::Button::new("+ Add pocket"),
                        )
                        .clicked()
                    {
                        editor.append(&mut draft, Pocket::new(size, Shape::Rectangle));
                    }
                    if cols[1]
                        .add_sized(
                            [cols[1].available_width(), 28.],
                            egui::Button::new("Load tools…"),
                        )
                        .on_hover_text("Append pockets from a saved profile")
                        .clicked()
                    {
                        match draft.import(size, false) {
                            Ok(Some(i)) => {
                                editor.selected = i;
                                editor.error = None
                            }
                            Err(e) => editor.error = Some(e),
                            _ => {}
                        }
                    }
                });
                ui.columns(3, |cols| {
                    let button = |u: &mut Ui, label: &str, hint: &str| {
                        u.add_sized([u.available_width(), 28.], egui::Button::new(label))
                            .on_hover_text(hint)
                            .clicked()
                    };
                    if button(&mut cols[0], "SVG…", "Import one closed SVG outline") {
                        match draft.import(size, true) {
                            Ok(Some(i)) => {
                                editor.selected = i;
                                editor.error = None
                            }
                            Err(e) => editor.error = Some(e),
                            _ => {}
                        }
                    }
                    if button(
                        &mut cols[1],
                        "SCAD…",
                        "Use the top outline of a local SCAD model at its default settings",
                    ) {
                        editor.error = editor.start_scad(size).err();
                    }
                    open_photo =
                        button(&mut cols[2], "Photo…", "Calibrate a photo and trace a tool");
                });
            },
        );
        match super::photo::show(ui, key.with(revision), open_photo) {
            Ok(Some(shape)) => editor.append(&mut draft, outline(size, "Traced tool", shape)),
            Err(e) => editor.error = Some(e),
            _ => {}
        }
        if let Some(rx) = editor.worker.take() {
            let result = rx.lock().unwrap().try_recv();
            match result {
                Ok(Ok(p)) => editor.append(&mut draft, p),
                Ok(Err(e)) => editor.error = Some(e),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    editor.error = Some("SCAD import stopped.".into())
                }
                Err(_) => {
                    let modal = egui::Modal::new(key.with("scad-loading")).show(ui.ctx(), |ui| {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Rendering SCAD…");
                            ui.button("Cancel").clicked()
                        })
                        .inner
                    });
                    if !modal.should_close() && !modal.inner {
                        editor.worker = Some(rx);
                    }
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(80));
                }
            }
        }
        if !draft.pockets.is_empty() {
            editor.selected = editor.selected.min(draft.pockets.len() - 1);
            egui::ComboBox::from_id_salt("active-pocket")
                .width(ui.available_width())
                .selected_text(draft.pockets[editor.selected].title(editor.selected))
                .show_ui(ui, |ui| {
                    for (i, p) in draft.pockets.iter().enumerate() {
                        ui.selectable_value(&mut editor.selected, i, p.title(i));
                    }
                });
            let i = editor.selected;
            ui.push_id(i, |ui| draft.pockets[i].edit(ui, size));
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(draft.pockets.len() < LIMIT, egui::Button::new("Duplicate"))
                    .clicked()
                {
                    let copy = draft.pockets[i].clone();
                    editor.selected = draft.pockets.len();
                    draft.pockets.push(copy);
                }
                if ui.button("Remove").clicked() {
                    draft.pockets.remove(i);
                }
            });
        }
        match draft.validate(size) {
            Ok(()) => {
                *self = draft;
                if !self.pockets.is_empty() {
                    editor.selected = editor.selected.min(self.pockets.len() - 1);
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .button("Save tool…")
                            .on_hover_text("Save this pocket as a reusable JSON profile.")
                            .clicked()
                        {
                            editor.error = save(Tools {
                                pockets: vec![self.pockets[editor.selected].clone()],
                            })
                            .err();
                        }
                        if self.pockets.len() > 1 && ui.button("Save all…").clicked() {
                            editor.error = save(self.clone()).err();
                        }
                    });
                }
            }
            Err(msg) => {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    format!(
                        "Changes pending. {msg} Preview and export use the last valid pockets."
                    ),
                );
                if !ui.button("Discard pending changes").clicked() {
                    editor.pending = Some((self.clone(), size, draft));
                }
            }
        }
        if let Some(msg) = &editor.error {
            ui.colored_label(ui.visuals().error_fg_color, msg);
            if ui.button("Dismiss").clicked() {
                editor.error = None;
            }
        }
        let frame = ui.ctx().cumulative_frame_nr();
        ui.data_mut(|d| {
            d.insert_temp(egui::Id::unique("pocket-controls"), (frame, key));
            d.insert_temp(key, editor);
        });
    }
}

// The sidebar and its 3D view may be mutually exclusive in compact windows.
pub(super) fn controls(ui: &Ui) -> Option<(egui::Id, usize, bool)> {
    let frame = ui.ctx().cumulative_frame_nr();
    ui.data(|d| {
        let (last, key) = d.get_temp::<(u64, egui::Id)>(egui::Id::unique("pocket-controls"))?;
        if last != frame {
            return None;
        }
        let editor = d.get_temp::<Editor>(key)?;
        Some((key, editor.selected, editor.pending.is_some()))
    })
}

pub(super) fn select(ui: &Ui, key: egui::Id, index: usize) {
    ui.data_mut(|d| {
        if let Some(mut editor) = d.get_temp::<Editor>(key) {
            editor.selected = index;
            d.insert_temp(key, editor);
        }
    });
    ui.ctx().request_repaint();
}

#[cfg(test)]
mod tests {
    use super::*;
    const SIZE: [f64; 3] = [60., 80., 15.];

    #[test]
    fn reusable_profile_keeps_independent_overlapping_cuts() {
        let mut first = Pocket::new(SIZE, Shape::Rectangle);
        first.angle = 90.;
        first.x = 2.;
        first.y = 3.;
        let mut second = Pocket::new(SIZE, Shape::Capsule);
        second.depth = 3.;
        second.clearance = 0.5;
        let tools = Tools {
            pockets: vec![first, second],
        };
        let text = serde_json::to_string(&Profile {
            version: 1,
            tools: tools.clone(),
        })
        .unwrap();
        let loaded = load(&text).unwrap();
        assert_eq!(loaded, tools);
        loaded.validate(SIZE).unwrap();
        loaded.validate([80., 60., 12.]).unwrap();
        let cuts = loaded.cuts();
        assert_eq!(cuts.len(), 2);
        assert!((cuts[0].points[0][0] - 14.).abs() < 1e-8);
        assert!((cuts[0].points[0][1] + 3.).abs() < 1e-8);
        assert_eq!(
            (cuts[0].depth, cuts[1].depth, cuts[1].clearance),
            (8., 3., 0.5)
        );
        assert!(load(&text.replace("\"version\":1", "\"version\":2")).is_err());
    }

    #[test]
    fn checks_fit_after_rotation_clearance_and_depth() {
        let mut p = Pocket::new(SIZE, Shape::Ellipse);
        p.x = 23.8;
        p.validate(SIZE).unwrap();
        p.angle = 90.;
        assert!(p.validate(SIZE).is_err());
        p.angle = 0.;
        p.clearance = 0.21;
        assert!(p.validate(SIZE).is_err());
        p.x = 0.;
        p.depth = 15.1;
        assert!(p.validate(SIZE).is_err());
        p.depth = 4.;
        p.y = f64::NAN;
        assert!(p.validate(SIZE).is_err());
    }

    #[test]
    fn checks_profile_shapes_and_count_at_load() {
        let bad = Pocket::new(SIZE, Shape::Outline(vec![[0., 0.], [0.5, 0.5], [0.5, 0.]]));
        let mut tools = Tools { pockets: vec![bad] };
        tools.validate(SIZE).unwrap();
        tools.pockets[0].shape = Shape::Outline(vec![[0., 0.], [0.5, 0.5], [0.25, 0.25]]);
        let data = serde_json::to_string(&Profile { version: 1, tools }).unwrap();
        assert!(load(&data).is_err());
        assert!(
            Tools {
                pockets: vec![Pocket::new(SIZE, Shape::Capsule); LIMIT + 1]
            }
            .validate(SIZE)
            .is_err()
        );
    }
}
