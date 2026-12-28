//! Model discovery is independent of loading. Only explicit activation changes the viewport.
use super::*;
use egui::{Color32, Rect, RichText, Stroke, vec2};

#[derive(Default)]
pub(super) struct Browser {
    query: String,
    cursor: usize,
    pub(super) github: bool,
    open: Option<Action>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Target {
    Builtin(Tab, bool),
    Editor(usize),
    Document,
    Sample,
}

struct Model {
    thumbnail: Option<egui::TextureId>,
    name: String,
    detail: String,
    target: Target,
    active: bool,
}

impl Model {
    fn matches(&self, query: &str) -> bool {
        let key = format!("{} {}", self.name, self.detail).to_lowercase();
        query
            .split_whitespace()
            .all(|s| key.contains(&s.to_lowercase()))
    }
    fn group(&self) -> &'static str {
        match self.target {
            Target::Builtin(..) => "Built-in models",
            Target::Document | Target::Sample => "SCAD model",
            Target::Editor(_) => "Open in SCAD Editor",
        }
    }
    fn show(&self, ui: &mut Ui, highlight: bool) -> egui::Response {
        let (rect, r) =
            ui.allocate_exact_size(vec2(ui.available_width(), 46.), egui::Sense::click());
        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
        r.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, r.enabled(), self.active, &self.name)
        });
        if !ui.is_rect_visible(rect) {
            return r;
        }
        let p = ui.painter();
        let accent = workbox_cad_ui::theme::accent(ui);
        let fill = if self.active {
            ui.visuals().selection.bg_fill
        } else if r.hovered() || highlight {
            ui.visuals().widgets.hovered.bg_fill
        } else {
            Color32::TRANSPARENT
        };
        p.rect_filled(rect, 6., fill);
        if highlight || r.has_focus() {
            p.rect_stroke(rect, 6., Stroke::new(1., accent), egui::StrokeKind::Inside);
        }
        if self.active {
            p.rect_filled(
                Rect::from_min_size(rect.min + vec2(0., 6.), vec2(3., 34.)),
                2.,
                accent,
            );
        }
        let thumb = Rect::from_min_size(rect.min + vec2(9., 5.), vec2(48., 36.));
        if matches!(self.target, Target::Builtin(..)) {
            crate::home::model_art(ui, &self.name, thumb);
        } else if let Some(id) = self.thumbnail {
            egui::Image::new((id, thumb.size()))
                .corner_radius(5.)
                .paint_at(ui, thumb);
        } else {
            p.rect_filled(thumb, 5., ui.visuals().extreme_bg_color);
            Icon::FileCode
                .image(ui)
                .tint(accent)
                .paint_at(ui, Rect::from_center_size(thumb.center(), vec2(21., 21.)));
        }
        let text = Rect::from_min_max(
            rect.min + vec2(67., 4.),
            rect.max - vec2(if self.active { 30. } else { 6. }, 2.),
        );
        let mut labels = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(text)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        labels.spacing_mut().item_spacing.y = 1.;
        labels.spacing_mut().interact_size.y = 16.;
        labels.shrink_clip_rect(text);
        for label in [
            RichText::new(&self.name).text_style(egui::TextStyle::Button),
            RichText::new(&self.detail).small().weak(),
        ] {
            labels.add(
                egui::Label::new(label)
                    .truncate()
                    .selectable(false)
                    .sense(egui::Sense::hover()),
            );
        }
        if self.active {
            Icon::SlidersHorizontal.image(ui).tint(accent).paint_at(
                ui,
                Rect::from_center_size(rect.right_center() - vec2(16., 0.), vec2(16., 16.)),
            );
        }
        r.on_hover_text(match self.target {
            Target::Editor(_) => format!("Customize a copy of {} with unsaved edits.", self.name),
            _ => format!("{} · {}", self.name, self.detail),
        })
    }
}

fn builtins(tab: Tab, hf: bool) -> impl Iterator<Item = Model> {
    [
        (
            Tab::Bins,
            false,
            "Gridfinity bins",
            "Dividers, pockets and labels",
        ),
        (Tab::Bins, true, "HF bins", "Harbor Freight 93928 / 93927"),
        (
            Tab::Baseplates,
            false,
            "Baseplates",
            "Drawer sizing and split plates",
        ),
        (Tab::Cases, false, "Cases", "Rugged case, lid and hardware"),
        (
            Tab::Sbc,
            false,
            "SBC cases",
            "Board, ports and expansion layers",
        ),
    ]
    .into_iter()
    .map(move |(kind, storehouse, name, detail)| Model {
        thumbnail: None,
        name: name.into(),
        detail: detail.into(),
        target: Target::Builtin(kind, storehouse),
        active: tab == kind && (kind != Tab::Bins || hf == storehouse),
    })
}

impl Browser {
    fn list(&mut self, ui: &mut Ui, models: &[Model]) -> Option<Target> {
        let mut activate = None;
        let mut open = None;
        let mut key_select = false;
        let mut keyboard = false;
        let mut enter = false;
        ui.horizontal(|ui| {
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search models")
                    .desired_width((ui.available_width() - 173.).max(80.)),
            );
            field.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::TextInput, true, "Search models")
            });
            if field.changed() {
                self.cursor = 0;
            }
            key_select = field.changed() || field.gained_focus();
            keyboard = field.has_focus();
            if keyboard {
                ui.input(|i| {
                    if i.key_pressed(egui::Key::ArrowDown) {
                        self.cursor = self.cursor.saturating_add(1);
                        key_select = true;
                    }
                    if i.key_pressed(egui::Key::ArrowUp) {
                        self.cursor = self.cursor.saturating_sub(1);
                        key_select = true;
                    }
                });
            }
            enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.query.clear();
            }
            ui.menu_button(("Open", Icon::ChevronDown.image(ui)), |ui| {
                for (label, icon, choice) in [
                    ("SCAD file…", Icon::FileCode, Action::File(false)),
                    ("Saved design…", Icon::FileBox, Action::File(true)),
                ] {
                    if ui.button((icon.image(ui), label)).clicked() {
                        open = Some(choice);
                        ui.close();
                    }
                }
            });
            if ui
                .button((Icon::Link.image(ui), "GitHub"))
                .on_hover_text("Import a SCAD file from GitHub")
                .clicked()
            {
                open = Some(Action::Github);
            }
        });
        self.open = open;
        let filtered: Vec<_> = models.iter().filter(|m| m.matches(&self.query)).collect();
        self.cursor = self.cursor.min(filtered.len().saturating_sub(1));
        egui::ScrollArea::vertical()
            .id_salt(("model-list", self.query.trim().is_empty()))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 3.;
                if filtered.is_empty() {
                    ui.add_space(16.);
                    ui.label("No matching models.");
                    if ui.button("Clear search").clicked() {
                        self.query.clear();
                    }
                }
                let mut group = None;
                for (index, m) in filtered.iter().enumerate() {
                    if group != Some(m.group()) {
                        group = Some(m.group());
                        shell::section(ui, m.group());
                    }
                    let focused = index == self.cursor;
                    let response = m.show(ui, keyboard && focused);
                    if focused && key_select {
                        response.scroll_to_me(None);
                    }
                    if response.clicked() || (focused && enter) {
                        activate = Some(m.target);
                    }
                }
            });
        activate
    }
}

enum Action {
    File(bool),
    Github,
}

impl Desktop {
    pub(super) fn model_library(&mut self, ui: &mut Ui, local: bool) {
        let mut models: Vec<_> = builtins(self.tab, self.history.bin().hf.is_some()).collect();
        if let Some(d) = &self.custom {
            models.push(Model {
                thumbnail: d.art.as_ref().map(|art| art.id()),
                name: d.doc.entry().into(),
                detail: d.model_detail(),
                active: local,
                target: Target::Document,
            });
        } else {
            models.push(Model {
                thumbnail: None,
                name: "Bracket.scad".into(),
                detail: "Sample model".into(),
                active: false,
                target: Target::Sample,
            });
        }
        models.extend(
            self.editor
                .customizer_models()
                .into_iter()
                .map(|(i, name)| Model {
                    thumbnail: None,
                    name,
                    detail: "Customize a copy".into(),
                    active: false,
                    target: Target::Editor(i),
                }),
        );
        if let Some(e) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        let target = self.source.library.list(ui, &models);
        match self.source.library.open.take() {
            Some(Action::File(reopen)) => {
                self.error = self.choose(ui.ctx(), reopen).err();
                return;
            }
            Some(Action::Github) => {
                self.source.library.github = true;
            }
            None => {}
        }
        if self.source.library.github {
            self.github_dialog(ui.ctx());
            return;
        }
        if let Some(target) = target {
            match target {
                Target::Builtin(tab, hf) => {
                    if tab == Tab::Bins
                        && (self.history.bin().hf.is_some() != hf)
                        && let Err(e) = self.history.choose_bin_system(hf)
                    {
                        self.error = Some(e);
                        return;
                    }
                    self.source.cancel();
                    shell::navigate(ui.ctx(), tab);
                }
                Target::Document | Target::Sample => {
                    self.source.cancel();
                    shell::navigate(ui.ctx(), Tab::Document);
                }
                Target::Editor(index) => {
                    match self
                        .editor
                        .editor_model(index)
                        .and_then(|m| Design::from_editor(ui.ctx(), m))
                    {
                        Ok(d) => self.install_design(ui.ctx(), d),
                        Err(e) => self.error = Some(e),
                    }
                }
            }
        }
    }

    fn github_dialog(&mut self, ctx: &egui::Context) {
        let modal =
            egui::Modal::new(egui::Id::unique("github-model")).show(ctx, |ui| self.github_form(ui));
        if modal.inner || modal.should_close() {
            self.source.library.github = false;
        }
    }

    fn github_form(&mut self, ui: &mut Ui) -> bool {
        let ctx = ui.ctx().clone();
        ui.set_width((ctx.content_rect().width() - 70.).clamp(250., 460.));
        shell::section(ui, "Import from GitHub");
        ui.label("On GitHub, open a public SCAD file and press Y. Copy the resulting permanent link and paste it here.");
        let id = ui.label("File permalink").id;
        let response = ui
            .add(
                egui::TextEdit::singleline(&mut self.source.url)
                    .desired_width(f32::INFINITY)
                    .hint_text("https://github.com/…")
                    .char_limit(2048),
            )
            .labelled_by(id);
        let url = self.source.url.trim();
        let valid = github::parts(url);
        if !url.is_empty() {
            match &valid {
                Ok((base, path)) => {
                    ui.label(format!("{} · {}", path, &base[base.len() - 8..]));
                }
                Err(e) => {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let submit = ui
                .add_enabled(valid.is_ok(), workbox_cad_ui::theme::primary("Import"))
                .clicked();
            let enter = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if valid.is_ok() && (submit || enter) {
                match github::Download::start(&ctx, url.into(), None) {
                    Ok(task) => {
                        self.source.download = Some(task);
                        self.error = None;
                        ui.close();
                    }
                    Err(e) => {
                        self.error = Some(e);
                        ui.close();
                    }
                }
            }
            ui.button("Cancel").clicked()
        })
        .inner
    }
}

#[test]
fn searching_only_activates_a_model_on_enter() {
    use egui_kittest::{Harness, kittest::Queryable};
    let mut h = Harness::new_ui_state(
        |ui, (browser, selected): &mut (Browser, Option<Target>)| {
            let models = builtins(Tab::Bins, false).collect::<Vec<_>>();
            if let Some(target) = browser.list(ui, &models) {
                *selected = Some(target);
            }
        },
        (Browser::default(), None),
    );
    h.run();
    h.get_by_label("Search models").click();
    h.run();
    h.get_by_label("Search models").type_text("bins");
    h.run();
    h.key_press(egui::Key::ArrowDown);
    h.run();
    assert_eq!(h.state().1, None);
    h.key_press(egui::Key::Enter);
    h.run();
    assert_eq!(h.state().1, Some(Target::Builtin(Tab::Bins, true)));
}
