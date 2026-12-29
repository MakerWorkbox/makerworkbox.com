//! Development pilot. Local designs have their own save and close lifecycle.
mod github;
mod library;
const LIMIT: u64 = 4 * 1024 * 1024;
#[derive(Default)]
pub struct Source {
    models: bool,
    compact_preview: Option<bool>,
    library: library::Browser,
    pub open_project: bool,
    url: String,
    download: Option<github::Download>,
}
impl Source {
    pub(crate) fn show_controls(&mut self) {
        self.models = false;
        self.compact_preview = Some(false);
    }
    pub(crate) fn for_capture(show_import: bool) -> Self {
        let mut source = Self::default();
        source.library.github = show_import;
        source
    }
    pub fn cancel(&mut self) {
        self.models = false;
        self.compact_preview = None;
        self.library = Default::default();
        self.download = None;
    }
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct FileData {
    github: Option<String>,
    design: serde_json::Value,
}
impl FileData {
    fn matching_link(&self) -> Option<&str> {
        let url = self.github.as_deref()?;
        let (_, path) = github::parts(url).ok()?;
        (path == self.design.get("entry")?.as_str()?).then_some(url)
    }
}
fn check_size(data: &str) -> Result<(), String> {
    if data.len() as u64 > LIMIT {
        return Err("Design exceeds 4 MiB.".into());
    }
    Ok(())
}
use crate::{
    Desktop, Tab,
    preview::{Preview, Request},
    project, shell,
};
use customizer_runtime::{Document, Overrides};
use eframe::egui::{self, Button, Ui};
use scad_engine::{Format, Geometry};
use std::{
    io::Read,
    sync::Arc,
    time::{Duration, Instant},
};
use workbox_cad_ui::SolidView;
use workbox_scad_ui::{Icon, shell as chrome};

enum EditorSource {
    Untitled,
    Project(std::path::PathBuf),
}

pub struct Design {
    sample: bool,
    in_library: bool,
    editor_source: Option<EditorSource>,
    doc: Arc<Document>,
    github: Option<String>,
    displayed: bool,
    saved: Overrides,
    values: Overrides,
    worker: Preview,
    pending_art: Option<std::sync::mpsc::Receiver<egui::ColorImage>>,
    art: Option<egui::TextureHandle>,
    revision: u64,
    due: Option<Instant>,
    running: bool,
    final_render: bool,
    result: Option<Arc<Geometry>>,
    view: SolidView,
    error: Option<String>,
    file_error: Option<String>,
}

impl Design {
    fn new(ctx: &egui::Context, doc: Document, values: Overrides) -> Self {
        Self {
            sample: false,
            in_library: false,
            editor_source: None,
            doc: Arc::new(doc),
            github: None,
            displayed: false,
            saved: values.clone(),
            values,
            worker: Preview::new(ctx.clone()),
            pending_art: None,
            art: None,
            revision: 1,
            due: Some(Instant::now()),
            running: false,
            final_render: false,
            result: None,
            view: SolidView::default(),
            error: None,
            file_error: None,
        }
    }
    fn from_editor(
        ctx: &egui::Context,
        model: workbox_scad_ui::EditorModel<'_>,
    ) -> Result<Self, String> {
        let (doc, source) = if let Some(root) = model.root {
            (
                Document::open_with_buffers(root, &model.entry, model.buffers)?,
                EditorSource::Project(root.to_path_buf()),
            )
        } else {
            let files = model
                .buffers
                .into_iter()
                .map(|(k, bytes)| (k, bytes.to_vec()))
                .collect();
            (
                Document::from_files(&model.entry, files)?,
                EditorSource::Untitled,
            )
        };
        doc.validate(model.values)?;
        let mut design = Self::new(ctx, doc, model.values.clone());
        design.editor_source = Some(source);
        Ok(design)
    }

    pub(crate) fn sample_document() -> Result<Document, String> {
        let entry = "Bracket.scad";
        let code = r#"/* [Dimensions] */
width = 52; // [24:2:96]
depth = 32; // [16:2:60]
height = 26; // [12:2:48]
/* [Mounting] */
bore = 5; // [3,4,5,6]
pair = true;
module bracket() {
    difference() {
        union() {
            cube([width,depth,4]);
            cube([width,4,height]);
        }
        for(x=pair ? [8,width-8] : [width/2]) {
            translate([x,depth*0.6,-1]) cylinder(h=6,d=bore,$fn=48);
            translate([x,5,height*0.6]) rotate([90,0,0]) cylinder(h=6,d=bore,$fn=48);
        }
    }
}
bracket();"#;
        Document::from_files(entry, [(entry.into(), code.as_bytes().to_vec())].into())
    }
    pub fn sample(ctx: &egui::Context) -> Result<Self, String> {
        let doc = Self::sample_document()?;
        let mut sample = Self::new(ctx, doc, Overrides::new());
        sample.sample = true;
        Ok(sample)
    }
    pub(crate) fn check_projection(&mut self, before: &mut Vec<egui::Pos2>) -> bool {
        if !self.displayed {
            return false;
        }
        let points = [[0., 0., 0.], [30., 0., 0.], [0., 20., 0.], [0., 0., 18.]]
            .map(|p| self.view.project_point(p).expect("sample point visible"));
        if before.is_empty() {
            before.extend(points);
            self.values
                .insert("width".into(), customizer_runtime::Literal::Number(64.));
            self.schedule(false);
            return false;
        }
        for (a, b) in before.iter().zip(points) {
            assert!(a.distance(b) < 0.05, "Camera moved {a:?} -> {b:?}");
        }
        if !self.ready() {
            return false;
        }
        // The scripted bracket is disposable. Leave interactive close checks intact.
        self.saved.clone_from(&self.values);
        true
    }
    pub fn ready(&self) -> bool {
        self.result.is_some()
    }
    pub fn can_close(&self) -> bool {
        self.saved == self.values
            || rfd::MessageDialog::new()
                .set_title("Unsaved design")
                .set_description(format!("Discard changes to {}?", self.doc.entry()))
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                == rfd::MessageDialogResult::Yes
    }
    fn invalidate(&mut self) {
        self.revision += 1;
        self.worker.cancel(self.revision);
        self.running = false;
        self.result = None;
        self.due = None;
        self.error = None;
        self.final_render = false;
    }
    fn schedule(&mut self, final_render: bool) {
        self.invalidate();
        self.final_render = final_render;
        self.due = Some(
            Instant::now()
                + if final_render {
                    Duration::ZERO
                } else {
                    Duration::from_millis(180)
                },
        );
    }
    fn update(&mut self, ui: &Ui, frame: &eframe::Frame) {
        if let Some(due) = self.due {
            if let Some(wait) = due.checked_duration_since(Instant::now()) {
                ui.ctx().request_repaint_after(wait);
                return;
            }
            self.due = None;
            let (send, receive) = std::sync::mpsc::channel();
            self.pending_art = Some(receive);
            self.error = self
                .worker
                .start(
                    self.revision,
                    Request::Custom(
                        self.doc.clone(),
                        self.values.clone(),
                        !self.final_render,
                        send,
                    ),
                )
                .err();
            self.running = self.error.is_none();
        }
        if self.running
            && let Some((mesh, _)) = self.worker.poll(self.revision)
        {
            self.running = false;
            self.error = mesh
                .and_then(|g| {
                    self.view.set_fixed_frame(true);
                    self.view
                        .replace_model(frame.wgpu_render_state().expect("wgpu"), g.clone())?;
                    self.art = self
                        .pending_art
                        .take()
                        .and_then(|rx| rx.try_recv().ok())
                        .map(|image| {
                            ui.ctx().load_texture(
                                "customizer-thumbnail",
                                image,
                                egui::TextureOptions::LINEAR,
                            )
                        });
                    ui.ctx().request_repaint();
                    self.displayed = true;
                    self.result = Some(g);
                    Ok(())
                })
                .err();
        }
    }
    fn design_json(&self) -> Result<String, String> {
        let json = self.doc.save(&self.values)?;
        match &self.editor_source {
            Some(EditorSource::Untitled) => {
                return Err(
                    "Save the SCAD file in the editor and select it again before saving a design."
                        .into(),
                );
            }
            Some(EditorSource::Project(root)) => {
                Document::reopen(root, &json).map_err(|e| {
                    format!("Save the matching SCAD sources in the editor before saving this design. {e}")
                })?;
            }
            None => {}
        }
        Ok(json)
    }

    fn save(&mut self) -> Result<(), String> {
        let design = serde_json::from_str(&self.design_json()?).map_err(|e| e.to_string())?;
        let data = serde_json::to_string_pretty(&FileData {
            github: self.github.clone(),
            design,
        })
        .map_err(|e| e.to_string())?;
        check_size(&data)?;
        if save_file("design.mwdesign", "mwdesign", data.as_bytes())? {
            self.saved = self.values.clone();
        }
        Ok(())
    }
    fn export(
        &self,
        format: Format,
        printer: Option<&crate::printer::Printer>,
    ) -> Result<(), String> {
        let Some(g) = self.result.as_deref().filter(|_| self.final_render) else {
            return Err("Render the current design first.".into());
        };
        let (ext, bytes) = match g {
            Geometry::Solid(m) => (
                if matches!(format, Format::StlBinary) {
                    "stl"
                } else {
                    "3mf"
                },
                Some(crate::queue::export::encode_mesh(m, format, printer)?),
            ),
            Geometry::Flat(s) => ("svg", scad_engine::write_shape(s, Format::Svg)),
        };
        save_file(
            &format!("model.{ext}"),
            ext,
            &bytes.ok_or("Export failed.")?,
        )?;
        Ok(())
    }
    fn model_detail(&self) -> String {
        let source = if self.sample {
            "Sample"
        } else if self.in_library {
            "My models"
        } else if self.github.is_some() {
            "GitHub"
        } else if self.editor_source.is_some() {
            "Editor copy"
        } else {
            "Local file"
        };
        let dirty = if self.saved != self.values {
            " · Modified"
        } else {
            ""
        };
        let count = self.doc.parameters().len();
        let unit = if count == 1 {
            "parameter"
        } else {
            "parameters"
        };
        format!("{source} · {count} {unit}{dirty}")
    }

    fn fields(&mut self, ui: &mut Ui) {
        ui.add(egui::Label::new(egui::RichText::new(self.doc.entry()).strong()).truncate())
            .on_hover_text(self.doc.entry());
        ui.horizontal_wrapped(|ui| {
            ui.weak(self.model_detail());
            if ui
                .add_enabled(!self.values.is_empty(), Button::new("Reset all"))
                .clicked()
            {
                self.values.clear();
                self.schedule(false);
            }
        });
        ui.separator();
        if self.sample {
            ui.weak("Dimensions and bore diameter in mm");
        }
        if self.doc.parameters().is_empty() {
            ui.label("This file has no editable parameters.");
        }
        if workbox_scad_ui::parameter_list(ui, self.doc.parameters(), &mut self.values) {
            self.schedule(false);
        }
    }
}

pub(crate) fn save_file(name: &str, ext: &str, bytes: &[u8]) -> Result<bool, String> {
    let Some(path) = rfd::FileDialog::new()
        .add_filter(ext, &[ext])
        .set_file_name(name)
        .save_file()
    else {
        return Ok(false);
    };
    if !path
        .extension()
        .is_some_and(|v| v.eq_ignore_ascii_case(ext))
    {
        return Err(format!("Choose a file ending in .{ext}."));
    }
    project::write(&path, bytes)?;
    Ok(true)
}

impl Desktop {
    fn accept_design(
        &mut self,
        ctx: &egui::Context,
        (doc, values): github::Opened,
        url: Option<String>,
    ) {
        let mut d = Design::new(ctx, doc, values);
        d.github = url;
        self.install_design(ctx, d);
    }

    fn install_design(&mut self, ctx: &egui::Context, d: Design) {
        if self.custom.as_ref().is_none_or(Design::can_close) {
            self.source.cancel();
            self.custom = Some(d);
            self.tab = Tab::Document;
            self.error = None;
            ctx.request_repaint();
        }
    }
    fn choose(&mut self, ctx: &egui::Context, reopen: bool) -> Result<(), String> {
        if reopen {
            let Some(path) = rfd::FileDialog::new()
                .add_filter("Design", &["mwdesign"])
                .pick_file()
            else {
                return Ok(());
            };
            let mut data = String::new();
            std::fs::File::open(path)
                .and_then(|f| f.take(LIMIT + 1).read_to_string(&mut data))
                .map_err(|e| e.to_string())?;
            check_size(&data)?;
            let file: FileData =
                serde_json::from_str(&data).map_err(|e| format!("Invalid design. {e}"))?;
            let json = file.design.to_string();
            if let Some(url) = file.matching_link() {
                let choice=rfd::MessageDialog::new().set_title("Reconnect design").set_description(
                format!("Download this revision and its dependencies from GitHub? Choose No to use a local folder.\n\n{url}"))
                .set_buttons(rfd::MessageButtons::YesNoCancel).show();
                match choice {
                    rfd::MessageDialogResult::Yes => {
                        self.source.download =
                            Some(github::Download::start(ctx, url.to_owned(), Some(json))?);
                        return Ok(());
                    }
                    rfd::MessageDialogResult::No => {}
                    _ => return Ok(()),
                }
            }
            let Some(root) = rfd::FileDialog::new()
                .set_title("Reconnect the original SCAD folder")
                .pick_folder()
            else {
                return Ok(());
            };
            // A local folder proves file contents, not the remote origin.
            self.accept_design(ctx, Document::reopen(&root, &json)?, None);
            return Ok(());
        }
        let Some(path) = rfd::FileDialog::new()
            .add_filter("OpenSCAD", &["scad"])
            .pick_file()
        else {
            return Ok(());
        };
        self.open_scad_file(ctx, &path)
    }
    fn open_scad_file(
        &mut self,
        ctx: &egui::Context,
        path: &std::path::Path,
    ) -> Result<(), String> {
        let root = path.parent().ok_or("Select a local file.")?;
        let doc = Document::open(
            root,
            path.file_name()
                .and_then(|n| n.to_str())
                .ok_or("Invalid file name.")?,
        )?;
        let mut design = Design::new(ctx, doc, Overrides::new());
        design.in_library = library::models_dir().is_ok_and(|dir| root == dir);
        self.install_design(ctx, design);
        Ok(())
    }
    pub(crate) fn download_progress(&mut self, ctx: &egui::Context) {
        if self.source.download.is_some() {
            egui::Modal::new(egui::Id::unique("model-download"))
                .show(ctx, |ui| self.poll_download(ui));
        }
    }
    fn poll_download(&mut self, ui: &mut Ui) {
        use std::sync::mpsc::TryRecvError;
        if let Some(task) = &self.source.download {
            let url = task.url.clone();
            let result = task.result.try_recv();
            match result {
                Ok(Ok(opened)) => self.accept_design(ui.ctx(), opened, Some(url)),
                Ok(Err(e)) => self.error = Some(e),
                Err(TryRecvError::Disconnected) => self.error = Some("Download stopped.".into()),
                Err(TryRecvError::Empty) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Downloading pinned files…");
                        if ui.button("Cancel").clicked() {
                            self.source.download = None;
                        }
                    });
                    return;
                }
            }
            self.source.download = None;
            ui.ctx().request_repaint();
        }
    }
    pub(crate) fn model_panel(
        &mut self,
        ui: &mut Ui,
        id: &'static str,
        controls: impl FnOnce(&mut Desktop, &mut Ui),
    ) -> shell::Canvas {
        use workbox_cad_ui::theme;
        if !cfg!(feature = "customizer") {
            return shell::sidebar(ui, id, |ui| controls(self, ui));
        }
        let local = matches!(self.tab, Tab::Gallery | Tab::Document);
        let model = if local {
            self.tab == Tab::Gallery
        } else {
            self.source.models
        };
        let current = usize::from(!model);
        let narrow = ui.available_width() < theme::SINGLE_PANE_WIDTH;
        let mut next = current;
        let page = if self.source.compact_preview.unwrap_or(!local && !model) {
            2
        } else {
            current
        };
        let show = |ui: &mut Ui| {
            if !narrow {
                next = theme::tab_strip(ui, ui.available_width(), &["Model", "Controls"], current);
                ui.add_space(5.);
            }
            if model {
                self.model_library(ui, local);
            } else {
                controls(self, ui);
            }
        };
        let canvas = if narrow {
            let target =
                theme::pane_tabs(ui, "customizer-tabs", &["Model", "Controls", "View"], page);
            if page != 2 {
                egui::CentralPanel::default()
                    .frame(theme::panel_frame(ui))
                    .show(ui, |ui| {
                        theme::properties(ui);
                        let key = egui::Id::unique("compact-workspace").with(id);
                        ui.scope_builder(egui::UiBuilder::new().scope_id(key.with("editor")), show);
                    });
            }
            if page != target {
                self.source.compact_preview = Some(target == 2);
                next = target;
                ui.ctx().request_repaint();
            }
            shell::Canvas(page == 2)
        } else {
            let canvas = shell::sidebar(ui, id, show);
            self.source.compact_preview = ui.ctx().egui_wants_keyboard_input().then_some(false);
            canvas
        };
        if current != next && next != 2 {
            self.source.models = next == 0;
            if next == 0 {
                self.source.library.scanned = false;
            }
            if local {
                self.tab = if next == 0 {
                    Tab::Gallery
                } else {
                    Tab::Document
                };
            }
            ui.ctx().request_repaint();
        }
        canvas
    }
    pub fn customizer_ui(&mut self, ui: &mut Ui, frame: &eframe::Frame) {
        if self.custom.is_none() {
            match Design::sample(ui.ctx()) {
                Ok(d) => self.custom = Some(d),
                Err(e) => {
                    self.error = Some(e);
                    self.tab = Tab::Home;
                    ui.ctx().request_repaint();
                    return;
                }
            }
        }
        let d = self.custom.as_mut().unwrap();
        let mark = self.mark.id();
        let name = d.doc.entry().to_owned();
        let mut save = false;
        let mut export = None;
        let mut queue = false;
        let settings = chrome::title(
            ui,
            &shell::host(mark),
            shell::SCAD_MODELS,
            &name,
            d.saved != d.values,
            |ui| {
                ui.menu_button(("File", Icon::ChevronDown.image(ui)), |ui| {
                    if ui
                        .button("Open project…")
                        .on_hover_text("Open a Maker Workbox project (.mwb)")
                        .clicked()
                    {
                        self.source.open_project = true;
                        ui.close();
                    }
                    if ui.button("Save design as…").clicked() {
                        save = true;
                        ui.close();
                    }
                    if let Some(url) = &d.github
                        && ui.button("Copy source link").on_hover_text(url).clicked()
                    {
                        ui.ctx().copy_text(url.clone());
                        ui.close();
                    }
                });
            },
        );
        if settings {
            self.editor.show_settings();
        }
        self.editor.settings_dialog(ui.ctx());
        shell::tools(ui, mark, self.tab, |ui| {
            let d = self.custom.as_mut().unwrap();
            if ui
                .selectable_label(d.ready() && !d.final_render, "Preview")
                .clicked()
            {
                d.schedule(false);
            }
            if ui
                .selectable_label(d.ready() && d.final_render, "Render")
                .clicked()
            {
                d.schedule(true);
            }

            if d.running || d.due.is_some() {
                ui.separator();
                ui.spinner();
                if ui.button("Cancel").clicked() {
                    d.invalidate();
                }
            }
            shell::output_tools(ui, |ui| {
                let d = self.custom.as_ref().unwrap();
                if matches!(d.result.as_deref(), Some(Geometry::Flat(_))) {
                    if ui
                        .add_enabled(d.final_render, Button::new("Export SVG…"))
                        .clicked()
                    {
                        export = Some(Format::Svg);
                    }
                } else {
                    let ready = d.ready() && d.final_render;
                    queue = ui
                        .add_enabled(ready, workbox_cad_ui::theme::primary("Add to queue"))
                        .on_disabled_hover_text("Render the current model first.")
                        .clicked();
                    export = shell::export_menu(ui, ready).map(|(_, f)| f);
                }
                self.printer_button(ui);
            });
        });
        let d = self.custom.as_mut().unwrap();
        if save {
            d.file_error = d.save().err();
        }
        if let Some(format) = export {
            d.file_error = d
                .export(format, self.history.project().printer.as_ref())
                .err();
        }
        if queue && let Some(g) = &d.result {
            let part = workbox_scad_ui::PrintPart {
                name: d.doc.entry().into(),
                source: 0,
                version: d.revision,
                geometry: g.clone(),
            };
            d.file_error = crate::queue::Snapshot::new(part)
                .and_then(|scad| {
                    let mut jobs = self.history.project().jobs.clone();
                    crate::queue::Job::add(&mut jobs, crate::queue::Job::Scad { scad, copies: 1 });
                    self.history.set_jobs(jobs)
                })
                .err();
            if d.file_error.is_none() {
                shell::navigate(ui.ctx(), Tab::Queue);
            }
        }
        self.printer_dialog(ui.ctx());
        let canvas = self.model_panel(ui, "local-parameters", |app, ui| {
            egui::ScrollArea::vertical().show(ui, |ui| app.custom.as_mut().unwrap().fields(ui));
        });
        let d = self.custom.as_mut().unwrap();
        d.update(ui, frame);
        canvas.show(ui, |ui| {
            if self.tab == Tab::Document
                && let Some(e) = &self.error
            {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            for e in d.file_error.iter().chain(d.error.iter()) {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            if d.displayed {
                let current = d.ready() || d.error.is_some();
                shell::model_preview(ui, &mut self.editor, &mut d.view, current);
            } else {
                ui.centered_and_justified(|ui| {
                    ui.label(if d.running || d.due.is_some() {
                        "Updating preview…"
                    } else {
                        "Select Preview or Render to update the model."
                    })
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editor_snapshot_saves_only_when_the_source_and_dependencies_match() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join("parts")).unwrap();
        let entry = "parts/main.scad";
        #[cfg(windows)]
        let text = b"height=7; include <../Dims.scad>\ncube([width,depth,height]);";
        #[cfg(not(windows))]
        let text = b"height=7; include <../dims.scad>\ncube([width,depth,height]);";
        std::fs::write(root.join(entry), text).unwrap();
        std::fs::write(root.join("dims.scad"), "width=1;").unwrap();
        std::fs::write(root.join("depth.scad"), "depth=3;").unwrap();
        let dims = b"include <depth.scad>\nwidth=5;";
        let values = Overrides::from([("height".into(), customizer_runtime::Literal::Number(8.))]);
        let model = workbox_scad_ui::EditorModel {
            root: Some(root),
            entry: entry.into(),
            buffers: [
                (entry.into(), text.as_slice()),
                ("dims.scad".into(), dims.as_slice()),
                ("unused.scad".into(), b"broken".as_slice()),
            ]
            .into(),
            values: &values,
        };
        let d = Design::from_editor(&egui::Context::default(), model).unwrap();
        assert_eq!(d.doc.lock().files.len(), 3);
        assert!(d.design_json().is_err());
        std::fs::write(root.join("dims.scad"), dims).unwrap();
        let (_, restored) = Document::reopen(root, &d.design_json().unwrap()).unwrap();
        assert_eq!(restored, values);
        std::fs::write(root.join(entry), "cube(1);").unwrap();
        assert!(d.design_json().is_err());
    }

    #[test]
    fn untitled_editor_snapshot_can_preview_but_cannot_save_a_design() {
        let entry = "Untitled.scad";
        let model = workbox_scad_ui::EditorModel {
            root: None,
            entry: entry.into(),
            buffers: [(entry.into(), b"width=3; cube(width);".as_slice())].into(),
            values: &Overrides::new(),
        };
        let d = Design::from_editor(&egui::Context::default(), model).unwrap();
        assert!(d.doc.render(&d.values, true, &|| false).is_ok());
        assert!(d.design_json().is_err());
    }

    #[test]
    fn edited_values_invalidate_export_before_the_worker_returns() {
        let mut d = Design::sample(&egui::Context::default()).unwrap();
        d.result = d
            .doc
            .render(&d.values, false, &|| false)
            .unwrap()
            .rendered
            .geometry;
        d.final_render = true;
        assert!(d.ready());
        d.values
            .insert("width".into(), customizer_runtime::Literal::Number(70.));
        d.schedule(false);
        assert!(d.export(Format::ThreeMf, None).is_err());
        assert!(!d.ready());
        assert!(d.doc.save(&d.values).unwrap().contains("70.0"));
    }

    #[test]
    fn reconnect_ignores_unrelated_and_invalid_source_links() {
        let url = format!(
            "https://github.com/org/repo/blob/{}/main.scad",
            "a".repeat(40)
        );
        let mut file = FileData {
            github: Some(url.clone()),
            design: serde_json::json!({"entry":"different.scad"}),
        };
        assert_eq!(file.matching_link(), None);
        file.design["entry"] = "main.scad".into();
        assert_eq!(file.matching_link(), Some(url.as_str()));
        file.github = Some("not a permalink".into());
        assert_eq!(file.matching_link(), None);
    }

    #[test]
    fn design_size_limit_is_symmetric() {
        let mut data = "a".repeat(LIMIT as usize);
        assert!(check_size(&data).is_ok());
        data.push('b');
        assert!(check_size(&data).is_err());
    }
}
