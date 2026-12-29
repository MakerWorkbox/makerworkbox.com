use super::{MAX, import_at, names};
use crate::project::Project;
use eframe::egui;
use std::io::Read;

#[derive(Default)]
pub(crate) struct Dialog {
    link: String,
    input: String,
    names: Vec<String>,
    index: usize,
    preview: Option<(Project, Vec<String>)>,
    error: Option<String>,
}
impl Dialog {
    fn load(&mut self, input: String) -> Result<(), String> {
        self.names.clear();
        self.preview = None;
        self.names = names(&input)?;
        self.input = input;
        self.index = 0;
        self.choose()
    }
    fn choose(&mut self) -> Result<(), String> {
        self.preview = None;
        let (p, notes) = import_at(&self.input, self.index)?;
        crate::project::encode(&p)?;
        self.preview = Some((p, notes));
        Ok(())
    }
    fn browse(&mut self) -> Result<(), String> {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Web project or backup", &["json"])
            .pick_file()
        else {
            return Ok(());
        };
        self.preview = None;
        self.names.clear();
        let mut data = String::new();
        std::fs::File::open(path)
            .and_then(|f| f.take(MAX as u64 + 1).read_to_string(&mut data))
            .map_err(|e| e.to_string())?;
        self.link.clear();
        self.load(data)
    }
    pub fn show(&mut self, ctx: &egui::Context) -> (bool, Option<(String, Project)>) {
        let mut result = None;
        let modal = egui::Modal::new(egui::Id::unique("transfer-project")).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 72.).clamp(220., 490.));
            ui.heading("Import from web");
            ui.label("Open a Maker Workbox download or backup as a new desktop project.");
            ui.add_space(6.);
            if ui.button("Choose JSON file…").clicked() {
                self.error = self.browse().err();
            }
            ui.separator();
            let id = ui.label("Design link").id;
            ui.horizontal(|ui| {
                let field = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.link)
                            .desired_width((ui.available_width() - 92.).max(90.))
                            .hint_text("https://makerworkbox.com/#design=…"),
                    )
                    .labelled_by(id);
                if field.changed() {
                    self.preview = None;
                    self.names.clear();
                    self.error = None;
                }
                if ui
                    .add_enabled(!self.link.is_empty(), egui::Button::new("Preview"))
                    .clicked()
                    || (field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                {
                    self.error = self.load(self.link.clone()).err();
                }
            });
            if !self.names.is_empty() {
                ui.add_space(8.);
                let last = self.index;
                egui::ComboBox::from_label("Project")
                    .width((ui.available_width() - 80.).max(120.))
                    .truncate()
                    .show_index(ui, &mut self.index, self.names.len(), |i| &self.names[i]);
                if self.index != last {
                    self.error = self.choose().err();
                }
            }
            egui::ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 370.).clamp(60., 350.))
                .show(ui, |ui| {
                    if let Some(e) = &self.error {
                        ui.colored_label(ui.visuals().error_fg_color, e);
                    }
                    if let Some((_, notes)) = &self.preview {
                        for note in notes {
                            ui.add(egui::Label::new(note).wrap());
                        }
                    }
                });
            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(
                        self.preview.is_some(),
                        egui::Button::new("Open as new project"),
                    )
                    .clicked()
                {
                    result = self
                        .preview
                        .take()
                        .map(|(p, _)| (self.names[self.index].clone(), p));
                }
                ui.button("Cancel").clicked()
            })
            .inner
        });
        (
            modal.inner || modal.should_close() || result.is_some(),
            result,
        )
    }
}
