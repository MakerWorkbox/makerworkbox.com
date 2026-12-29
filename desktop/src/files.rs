//! Project commands run after the workspace has committed its focused editor.
mod recovery;
use crate::{
    Desktop, Tab,
    project::{self, Project, Stamp},
};
use eframe::egui::{self, Context, Key, Modifiers, Ui};
use std::{
    fs,
    path::{Path, PathBuf},
};
use workbox_scad_ui::Icon;

pub enum Action {
    Open,
    Import(String, Box<Project>),
    Recover(PathBuf),
    Path(PathBuf),
    Save(bool),
    Undo,
    Redo,
    Close,
    New,
}
#[derive(Default)]
pub struct Files {
    pub pending: Option<Action>,
    confirm: Option<Action>,
    transfer: Option<crate::web_import::dialog::Dialog>,
    closing: bool,
    error: Option<String>,
    root: Option<PathBuf>,
    recent: Vec<PathBuf>,
    recovery: recovery::Recovery,
    current: Option<(PathBuf, Stamp)>,
}
impl Files {
    pub(crate) fn start_transfer(&mut self) {
        self.transfer = Some(Default::default());
    }
    pub fn new(persist: bool) -> Self {
        let root = dirs::data_local_dir()
            .filter(|_| persist)
            .map(|d| d.join("MakerWorkbox/Desktop"));
        let recent = root
            .as_ref()
            .and_then(|p| fs::read(p.join("recent.json")).ok())
            .and_then(|b| serde_json::from_slice::<Vec<PathBuf>>(&b).ok())
            .unwrap_or_default();
        Self {
            recovery: root
                .as_deref()
                .map(recovery::Recovery::scan)
                .unwrap_or_default(),
            root,
            recent,
            ..Default::default()
        }
    }
    fn remember(&mut self, path: PathBuf, stamp: Stamp) {
        self.current = Some((path.clone(), stamp));
        self.recent.retain(|p| p != &path);
        self.recent.insert(0, path);
        self.recent.truncate(10);
        if let Some(root) = &self.root
            && let Ok(data) = serde_json::to_vec(&self.recent)
        {
            let _ = fs::create_dir_all(root);
            if let Err(e) = project::write(&root.join("recent.json"), &data) {
                self.error = Some(format!("Couldn’t update recent projects. {e}"));
            }
        }
    }
    fn write(&mut self, path: PathBuf, p: &Project, as_copy: bool) -> Result<(), String> {
        let _guard = if let Some(root) = &self.root {
            fs::create_dir_all(root).map_err(|e| e.to_string())?;
            if let Some(parent) = path.parent()
                && let Ok(folder) = root.join("recovery").canonicalize()
                && parent.canonicalize().is_ok_and(|p| p == folder)
            {
                return Err("Save outside the recovery folder.".into());
            }
            let lock = fs::File::options()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(root.join("save.lock"))
                .map_err(|e| e.to_string())?;
            lock.try_lock()
                .map_err(|_| "Another window is saving. Try again in a moment.")?;
            Some(lock)
        } else {
            None
        };
        let stamp = project::stamp(&path)?;
        if !as_copy
            && let Some((previous, expected)) = &self.current
            && (previous != &path || *expected != stamp || stamp.is_none())
        {
            return Err("The project changed or moved on disk. Use Save as to keep your changes in a new file.".into());
        }
        let after = project::save_checked(&path, p, stamp)?;
        self.remember(path, after);
        Ok(())
    }
}
fn shortcut(ctx: &Context) -> Option<Action> {
    if ctx.memory(|m| m.top_modal_layer().is_some()) {
        return None;
    }
    let focused = ctx
        .memory(|m| m.focused())
        .and_then(|id| egui::TextEdit::load_state(ctx, id));
    ctx.input_mut(|input| {
        if input.modifiers.alt {
            return None;
        }
        let shift = Modifiers::COMMAND | Modifiers::SHIFT;
        if input.consume_key(shift, Key::S) {
            Some(Action::Save(true))
        } else if !input.modifiers.shift && input.consume_key(Modifiers::COMMAND, Key::S) {
            Some(Action::Save(false))
        } else if !input.modifiers.shift && input.consume_key(Modifiers::COMMAND, Key::O) {
            Some(Action::Open)
        } else if focused.is_some() {
            None
        } else if input.consume_key(shift, Key::Z)
            || (!input.modifiers.shift && input.consume_key(Modifiers::COMMAND, Key::Y))
        {
            Some(Action::Redo)
        } else if input.consume_key(Modifiers::COMMAND, Key::Z) {
            Some(Action::Undo)
        } else {
            None
        }
    })
}
fn title(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
impl Desktop {
    pub fn recent_menu(&mut self, ui: &mut Ui) {
        if let Some(action) = self.files.recovery.menu(ui) {
            self.files.pending = Some(action);
        }
        ui.add_enabled_ui(!self.files.recent.is_empty(), |ui| {
            ui.menu_button("Recent", |ui| {
                for p in &self.files.recent {
                    if ui
                        .button(p.file_name().unwrap_or_default().to_string_lossy())
                        .on_hover_text(p.display().to_string())
                        .clicked()
                    {
                        self.files.pending = Some(Action::Path(p.clone()));
                        ui.close();
                    }
                }
            });
        });
    }
    pub fn project_commands(&mut self, ui: &mut Ui) {
        ui.menu_button(("File", Icon::ChevronDown.image(ui)), |ui| {
            for (name, key, a) in [
                ("New project", "", Action::New),
                ("Open project…", "Ctrl+O", Action::Open),
                ("Save", "Ctrl+S", Action::Save(false)),
                ("Save as…", "Ctrl+Shift+S", Action::Save(true)),
            ] {
                if ui.add(egui::Button::new(name).shortcut_text(key)).clicked() {
                    self.files.pending = Some(a);
                    ui.close();
                }
            }
            if ui.button("Import from web…").clicked() {
                self.files.transfer = Some(Default::default());
                ui.close();
            }
            self.recent_menu(ui);
        });
        if ui
            .add_enabled_ui(self.history.can_undo(), |ui| {
                Icon::Undo2.tool(ui, "Undo (Ctrl+Z)")
            })
            .inner
            .clicked()
        {
            self.files.pending = Some(Action::Undo);
        }
        if ui
            .add_enabled(
                self.history.can_redo(),
                egui::Button::image(Icon::Undo2.image(ui).uv(egui::Rect {
                    min: egui::pos2(1., 0.),
                    max: egui::pos2(0., 1.),
                }))
                .frame_when_inactive(false),
            )
            .on_hover_text("Redo (Ctrl+Y)")
            .clicked()
        {
            self.files.pending = Some(Action::Redo);
        }
        if ui
            .button("Find")
            .on_hover_text("Find tools and settings (Ctrl+K)")
            .clicked()
        {
            self.find.open();
        }
        let state = if self.history.dirty() {
            "Unsaved changes"
        } else if self.files.current.is_some() {
            "Saved"
        } else {
            "New"
        };
        let width = (ui.available_width() - 330.).clamp(38., 310.);
        ui.add_sized(
            [width, 24.],
            egui::Label::new(format!("{}  ·  {state}", self.title)).truncate(),
        )
        .on_hover_text(self.files.current.as_ref().map_or_else(
            || self.title.clone(),
            |(path, _)| path.display().to_string(),
        ));
    }
    pub fn file_shortcuts(&mut self, ctx: &Context) {
        if self.batch.saving.is_some()
            || self.files.pending.is_some()
            || self.files.confirm.is_some()
            || matches!(self.tab, Tab::Scad | Tab::Document)
        {
            return;
        }
        if let Some(a) = shortcut(ctx) {
            blur(ctx);
            self.files.pending = Some(a);
        }
    }
    pub fn file_logic(&mut self, ctx: &Context) {
        if !self.files.closing
            && let Some(root) = &self.files.root
            && let Err(e) = self
                .files
                .recovery
                .tick(ctx, root, &self.title, &self.history)
        {
            self.files.recovery.retry(ctx);
            self.files.error = Some(format!(
                "Couldn’t write a recovery copy. Save your project now. {e}"
            ));
        }

        if workbox_scad_ui::shell::close_request(ctx, || {
            if self.files.closing {
                return true;
            }
            if self.batch.saving.is_some() || self.files.confirm.is_some() {
                return false;
            }
            if !self.editor.can_close()
                || !self
                    .custom
                    .as_ref()
                    .is_none_or(crate::customizer::Design::can_close)
            {
                return false;
            }
            if self.history.dirty() || ctx.memory(|m| m.focused().is_some()) {
                blur(ctx);
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                self.files.pending = Some(Action::Close);
                ctx.request_repaint();
                return false;
            }
            true
        }) {
            self.files.recovery.clear();
            if let Some(session) = &self.session {
                session.disconnect();
            }
        }
    }
    fn save_project(&mut self, as_copy: bool) -> Result<bool, String> {
        let existing = self
            .files
            .current
            .as_ref()
            .filter(|_| !as_copy)
            .map(|(p, _)| p.clone());
        let path = match existing {
            Some(path) => path,
            None => {
                let mut dialog = rfd::FileDialog::new()
                    .add_filter("Maker Workbox project", &["mwb"])
                    .set_file_name(format!(
                        "{}.mwb",
                        self.title
                            .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_")
                    ));
                if let Some(parent) = self.files.current.as_ref().and_then(|(p, _)| p.parent()) {
                    dialog = dialog.set_directory(parent);
                }
                let Some(mut path) = dialog.save_file() else {
                    return Ok(false);
                };
                if path.extension().is_none() {
                    path.set_extension("mwb");
                    if path.exists() {
                        return Err(
                            "A project already uses that name. Select it explicitly to replace it."
                                .into(),
                        );
                    }
                }
                if !path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("mwb"))
                {
                    return Err("Choose a file with the .mwb extension.".into());
                }
                path
            }
        };
        self.files
            .write(path.clone(), self.history.project(), as_copy)?;
        if let Some(session) = &self.session {
            session.disconnect();
        }
        self.title = title(&path);
        self.history.mark_saved();
        self.files.recovery.clear();
        Ok(true)
    }
    fn load_project(&mut self, ctx: &Context, p: Project, name: String) {
        if let Some(session) = &self.session {
            session.disconnect();
        }
        self.files.recovery.clear();
        self.files.current = None;
        self.history.load(p);
        self.title = name;
        self.planner = Default::default();
        self.cutter = Default::default();
        self.case.reset();
        self.labels.reset_project(self.history.project());
        self.plates = Default::default();
        self.sbc = Default::default();
        self.batch = crate::queue_ui::QueueView::new(ctx.clone());
        if self.tab == Tab::Queue {
            self.batch.scad_version = Some(self.editor.print_version());
        }
        self.printer_draft = None;
        self.view = Default::default();
        self.error = None;
        if matches!(self.tab, Tab::Document | Tab::Gallery) {
            self.source.cancel();
            self.tab = Tab::Bins;
        }
    }
    fn execute(&mut self, ctx: &Context, action: Action) -> Result<(), String> {
        match action {
            Action::Open => {
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter("Maker Workbox project", &["mwb"])
                    .pick_file()
                {
                    self.execute(ctx, Action::Path(p))?;
                }
            }
            Action::Import(name, p) => {
                self.load_project(ctx, *p, name);
                self.history.require_save();
                self.tab = Tab::Layout;
            }
            Action::Path(path) => {
                let path = std::path::absolute(path).map_err(|e| e.to_string())?;
                let stamp = project::stamp(&path).ok().flatten();
                let p = project::open(&path)?;
                self.load_project(ctx, p, title(&path));
                self.files.remember(path, stamp);
            }
            Action::Recover(path) => {
                let mut recovery = std::mem::take(&mut self.files.recovery);
                let loaded = recovery.restore(path);
                if let Ok(p) = loaded {
                    self.load_project(ctx, p, "Recovered project".into());
                    self.history.require_save();
                } else {
                    self.files.recovery = recovery;
                    return loaded.map(|_| ());
                }
                self.files.recovery = recovery;
            }
            Action::New => self.load_project(ctx, Project::default(), "Untitled".into()),
            Action::Close => {
                self.files.recovery.clear();
                self.files.closing = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Action::Save(copy) => {
                self.save_project(copy)?;
            }
            Action::Undo | Action::Redo => {
                if matches!(action, Action::Undo) {
                    self.history.undo();
                } else {
                    self.history.redo();
                }
                self.planner.clear_selection();
                self.error = None;
            }
        }
        Ok(())
    }
    pub fn file_actions(&mut self, ctx: &Context) {
        if let Some(d) = &mut self.files.transfer {
            let (close, result) = d.show(ctx);
            if close {
                self.files.transfer = None;
            }
            if let Some((name, p)) = result {
                self.files.pending = Some(Action::Import(name, Box::new(p)));
            }
        }
        if let Some(action) = self.files.pending.take() {
            if matches!(
                action,
                Action::Open
                    | Action::Import(..)
                    | Action::Path(_)
                    | Action::Recover(_)
                    | Action::New
                    | Action::Close
            ) && self.history.dirty()
            {
                self.files.confirm = Some(action);
            } else if let Err(e) = self.execute(ctx, action) {
                self.files.error = Some(e);
            }
            ctx.request_repaint();
        }
        if let Some(e) = self.files.error.clone() {
            let response =
                egui::Modal::new(egui::Id::unique("project-file-error")).show(ctx, |ui| {
                    ui.set_max_width(390.);
                    ui.label(e);
                    ui.button("OK").clicked()
                });
            if response.inner || response.should_close() {
                self.files.error = None;
            }
            return;
        }
        if self.files.confirm.is_some() {
            let response = egui::Modal::new(egui::Id::unique("project-save")).show(ctx, |ui| {
                ui.heading("Save changes?");
                ui.label(format!("Save changes to {} before continuing?", self.title));
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() {
                        1
                    } else if ui.button("Discard").clicked() {
                        2
                    } else if ui.button("Cancel").clicked() {
                        3
                    } else {
                        0
                    }
                })
                .inner
            });
            let choice = if response.should_close() {
                3
            } else {
                response.inner
            };
            if choice == 0 {
                return;
            }
            if choice == 1 {
                match self.save_project(false) {
                    Ok(true) => {}
                    Ok(false) => return,
                    Err(e) => {
                        self.files.error = Some(e);
                        self.files.confirm = None;
                        return;
                    }
                }
            }
            let action = self.files.confirm.take().unwrap();
            if choice != 3
                && let Err(e) = self.execute(ctx, action)
            {
                self.files.error = Some(e);
            }
            ctx.request_repaint();
        }
    }
}
fn blur(ctx: &Context) {
    ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id)
        }
    });
}
#[test]
fn direct_save_conflict_and_copy() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("first.mwb");
    let mut files = Files::new(false);
    let mut h = project::History::default();
    h.require_save();
    assert!(h.dirty());
    files.write(path.clone(), h.project(), false).unwrap();
    h.mark_saved();
    let mut b = h.bin();
    b.width = 4;
    h.edit(h.revision(), b).unwrap();
    files.write(path.clone(), h.project(), false).unwrap();
    assert_eq!(&project::open(&path).unwrap(), h.project());
    fs::write(&path, "external change").unwrap();
    assert!(files.write(path.clone(), h.project(), false).is_err());
    let copy = dir.path().join("copy.mwb");
    files.write(copy.clone(), h.project(), true).unwrap();
    assert_eq!(files.recent, [copy, path.clone()]);
    assert_eq!(fs::read_to_string(path).unwrap(), "external change");
}

#[test]
fn shortcuts_preserve_text_undo_and_distinguish_save_as() {
    use egui_kittest::{Harness, kittest::Queryable};
    let mut h = Harness::new_ui_state(
        |ui, state: &mut (String, Vec<Action>)| {
            if let Some(action) = shortcut(ui.ctx()) {
                state.1.push(action);
            }
            let label = ui.label("Project");
            ui.text_edit_singleline(&mut state.0).labelled_by(label.id);
        },
        ("Drawer".to_owned(), Vec::new()),
    );
    h.run();
    for (mods, key) in [
        (Modifiers::COMMAND, Key::Z),
        (Modifiers::COMMAND, Key::Y),
        (Modifiers::COMMAND, Key::O),
        (Modifiers::COMMAND, Key::S),
        (Modifiers::COMMAND | Modifiers::SHIFT, Key::S),
    ] {
        h.key_press_modifiers(mods, key);
        h.run();
    }
    assert!(matches!(
        h.state().1.as_slice(),
        [
            Action::Undo,
            Action::Redo,
            Action::Open,
            Action::Save(false),
            Action::Save(true)
        ]
    ));
    h.get_by_label("Project").click();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert_eq!(h.state().1.len(), 5);
}
