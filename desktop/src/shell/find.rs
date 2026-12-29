//! One searchable index of destinations and property groups. SCAD keeps its own editor commands.
use super::{Desktop, Tab, app, navigate, tabs};
use crate::Action;
use eframe::egui::{self, Key, Modifiers, Ui};

#[derive(Default)]
pub(crate) struct Find {
    open: bool,
    focus: bool,
    query: String,
    selected: usize,
}
#[derive(Clone, Copy)]
enum Target {
    Workspace(Tab),
    Group(Tab, &'static str),
    Settings,
    Printer,
    Save,
    Open,
    Import,
}
struct Item {
    title: &'static str,
    keywords: &'static str,
    target: Target,
}
fn matches(query: &str) -> Vec<Item> {
    let mut entries = vec![
        Item {
            title: "Settings",
            keywords: "theme system dark light color zoom",
            target: Target::Settings,
        },
        Item {
            title: "Printer",
            keywords: "profile bed nozzle size volume",
            target: Target::Printer,
        },
        Item {
            title: "Open project…",
            keywords: "file mwb",
            target: Target::Open,
        },
        Item {
            title: "Import from web…",
            keywords: "link website backup json transfer",
            target: Target::Import,
        },
        Item {
            title: "Save as…",
            keywords: "file project copy",
            target: Target::Save,
        },
    ];
    for tab in tabs().iter().copied().chain([Tab::Home, Tab::Queue]) {
        if !entries
            .iter()
            .any(|i| matches!(i.target,Target::Workspace(t) if t==tab))
        {
            let a = app(tab);
            entries.push(Item {
                title: a.name,
                keywords: a.description,
                target: Target::Workspace(tab),
            });
        }
    }
    for (tab, title, keywords) in [
        (
            Tab::Bins,
            "Dimensions",
            "width depth height grid half size footprint",
        ),
        (
            Tab::Bins,
            "Interior",
            "scoop pocket compartment column row dividers",
        ),
        (
            Tab::Bins,
            "Label shelf",
            "snap adhesive sticker tape side slot",
        ),
        (
            Tab::Bins,
            "Base and rim",
            "stacking lip screw magnet hole notch",
        ),
        (Tab::Baseplates, "Solid borders (21 mm)", "half cell edge"),
        (Tab::Baseplates, "Grid alignment", "center margin"),
        (Tab::Baseplates, "Joints and edges", "radius puzzle chamfer"),
        (Tab::Cases, "Case dimensions", "width depth base height"),
        (Tab::Cases, "Lid", "stack clear acrylic"),
        (Tab::Cases, "Hardware", "latch hinge screw"),
    ] {
        entries.push(Item {
            title,
            keywords,
            target: Target::Group(tab, title),
        });
    }
    let query = query.trim().to_lowercase();
    entries.retain(|i| {
        let text = format!("{} {} {}", i.title, i.keywords, detail(i.target)).to_lowercase();
        query.split_whitespace().all(|w| text.contains(w))
    });
    entries.sort_by_key(|i| !i.title.to_lowercase().starts_with(&query));
    entries
}
fn detail(target: Target) -> &'static str {
    match target {
        Target::Workspace(_) => "Workspace",
        Target::Group(tab, _) => app(tab).name,
        _ => "Command",
    }
}
impl Find {
    pub fn open(&mut self) {
        *self = Self {
            open: true,
            focus: true,
            ..Default::default()
        };
    }
    fn content(&mut self, ui: &mut Ui) -> Option<Target> {
        ui.set_width((ui.ctx().content_rect().width() - 70.).clamp(235., 480.));
        let label = ui.heading("Find tools and settings");
        let key = |k| ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        let down = key(Key::ArrowDown);
        let up = key(Key::ArrowUp);
        let submit = ui.input(|i| i.key_pressed(Key::Enter));
        let edit = ui
            .add(
                egui::TextEdit::singleline(&mut self.query)
                    .desired_width(f32::INFINITY)
                    .hint_text("Search workspaces, commands and properties"),
            )
            .labelled_by(label.id);
        if std::mem::take(&mut self.focus) {
            edit.request_focus();
        }
        if edit.changed() {
            self.selected = 0;
        }
        let items = matches(&self.query);
        if items.is_empty() {
            ui.weak("No matching tools or settings.");
            return None;
        }
        if down {
            self.selected += 1;
        }
        if up {
            self.selected = self.selected.saturating_sub(1);
        }
        self.selected = self.selected.min(items.len() - 1);
        if submit {
            return Some(items[self.selected].target);
        }
        let mut hit = None;
        egui::ScrollArea::vertical()
            .max_height((ui.ctx().content_rect().height() - 180.).clamp(100., 380.))
            .show(ui, |ui| {
                for (index, item) in items.iter().enumerate() {
                    let selected = index == self.selected;
                    let row = super::list_row(ui, selected, item.title, detail(item.target));
                    if selected && (up || down || edit.changed()) {
                        row.scroll_to_me(None);
                    }
                    if row.clicked() {
                        hit = Some(item.target);
                    }
                }
            });
        hit
    }
}

impl Desktop {
    pub(crate) fn search(&mut self, ctx: &egui::Context) {
        if self.editor.project_busy() || self.batch.saving.is_some() {
            return;
        }
        if ctx.memory(|m| m.top_modal_layer().is_none())
            && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K))
        {
            self.find.open();
        }
        if !self.find.open {
            return;
        }
        if self.find.focus {
            egui::Popup::close_all(ctx);
        }
        let modal =
            egui::Modal::new(egui::Id::unique("find-tools")).show(ctx, |ui| self.find.content(ui));
        if modal.should_close() {
            self.find.open = false;
            return;
        }
        let Some(target) = modal.inner else {
            return;
        };
        self.find.open = false;
        match target {
            Target::Workspace(tab) => navigate(ctx, tab),
            Target::Group(tab, title) => {
                self.source.show_controls();
                self.find_group(ctx, tab, title);
                navigate(ctx, tab);
            }
            Target::Settings => self.editor.show_settings(),
            Target::Printer => {
                self.edit_printer();
                if matches!(
                    self.tab,
                    Tab::Scad | Tab::Document | Tab::Gallery | Tab::Cuts
                ) {
                    navigate(ctx, Tab::Home);
                }
            }
            Target::Save => self.files.pending = Some(Action::Save(true)),
            Target::Open => self.files.pending = Some(Action::Open),
            Target::Import => self.files.start_transfer(),
        }
        ctx.request_repaint();
    }
    fn find_group(&self, ctx: &egui::Context, tab: Tab, title: &'static str) {
        let unavailable = tab == Tab::Bins && {
            let bin = self.history.bin();
            title != "Dimensions"
                && (bin.shape.is_some()
                    || (title == "Base and rim" && bin.hf.is_some())
                    || (bin.tools.is_some() && title != "Base and rim"))
        };
        let title = if unavailable { "Dimensions" } else { title };
        let now = ctx.cumulative_frame_nr();
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("find-property"), (title, now)));
    }
}
#[test]
fn matches_both_feature_and_workspace() {
    assert!(matches!(
        matches("puzzle base")[0].target,
        Target::Group(Tab::Baseplates, "Joints and edges")
    ));
    assert!(matches!(
        matches("divider")[0].target,
        Target::Group(Tab::Bins, "Interior")
    ));
    assert!(matches!(matches("theme")[0].target, Target::Settings));
}
