use crate::Desktop;
pub use chrome::fonts;
use workbox_cad_ui::theme;
pub use workbox_cad_ui::theme::{field, field_response, list_row, section, tab_strip};

pub struct Canvas(pub(crate) bool);
impl Canvas {
    pub fn show<R>(
        self,
        ui: &mut Ui,
        draw: impl FnOnce(&mut Ui) -> R,
    ) -> Option<egui::InnerResponse<R>> {
        self.0.then(|| {
            egui::CentralPanel::default()
                .frame(egui::Frame::central_panel(ui.style()).inner_margin(theme::INSET))
                .show(ui, draw)
        })
    }
}

pub fn sidebar(ui: &mut Ui, id: &'static str, body: impl FnOnce(&mut Ui)) -> Canvas {
    let width = ui.available_width();
    let key = egui::Id::unique("compact-workspace").with(id);
    // Keep the same text editor state when a side panel becomes the main pane.
    let body = |ui: &mut Ui| {
        ui.scope_builder(egui::UiBuilder::new().scope_id(key.with("editor")), body);
    };
    if width < theme::SINGLE_PANE_WIDTH {
        let (names, initial) = match id {
            "cut-inputs" => (["Cut list", "Cutting plan"], 1),
            "queue-list" => (["Queued parts", "Plate preview"], 1),
            "drawer-settings" => (["Edit layout", "View"], 1),
            "label-editor" | "accessory-editor" => (["Edit", "Preview"], 1),
            _ => (["Customize", "Preview"], 1),
        };
        let last = ui.data(|d| d.get_temp::<usize>(key)).unwrap_or(initial);
        let page = theme::pane_tabs(ui, "workspace-panes", &names, last);
        ui.data_mut(|d| d.insert_temp(key, page));
        // Draw the previous editor through focus loss so pending text commits.
        if last != page {
            ui.ctx().request_repaint();
        }
        if last == 0 {
            egui::CentralPanel::default()
                .frame(theme::panel_frame(ui))
                .show(ui, |ui| {
                    theme::properties(ui);
                    body(ui);
                });
        }
        return Canvas(last == 1);
    }
    if ui.ctx().egui_wants_keyboard_input() {
        ui.data_mut(|d| d.insert_temp(key, 0usize));
    }
    if id == "cut-inputs" && width >= 1100. {
        egui::Panel::left("wide-cut-inputs")
            .default_size((width * 0.3).clamp(350., 510.))
            .size_range(310.0..=580.)
            .frame(theme::panel_frame(ui))
            .show(ui, |ui| {
                theme::properties(ui);
                body(ui);
            });
    } else {
        theme::sidebar(ui, id, body);
    }
    Canvas(true)
}

use eframe::egui::{self, Color32, Ui};
use workbox_scad_ui::{
    Icon,
    shell::{self as chrome, App, Host},
};

pub fn dimension(ui: &mut Ui, name: &str, value: &mut f64, min: f64, max: f64) {
    field_response(ui, name, |ui| {
        ui.add_sized(
            [ui.available_width(), theme::ROW],
            egui::DragValue::new(value)
                .range(min..=max)
                .speed(0.1)
                .suffix(" mm"),
        )
    });
}

pub fn option_button(ui: &Ui, selected: bool, label: impl Into<String>) -> egui::Button<'static> {
    let stroke = if selected {
        egui::Stroke::new(1., theme::accent(ui))
    } else {
        ui.visuals().widgets.noninteractive.bg_stroke
    };
    egui::Button::selectable(selected, label.into()).stroke(stroke)
}

pub fn model_preview(
    ui: &mut Ui,
    editor: &mut workbox_scad_ui::Workbench,
    view: &mut workbox_cad_ui::SolidView,
    current: bool,
) {
    let rect = ui.available_rect_before_wrap();
    editor.show_model_view(ui, view);
    if !current {
        let pos = rect.left_top() + egui::vec2(12., 12.);
        let paint = ui.painter();
        let text = paint.layout_no_wrap(
            "Updating preview…".into(),
            egui::FontId::proportional(12.),
            ui.visuals().text_color(),
        );
        paint.rect_filled(
            egui::Rect::from_min_size(pos, text.size()).expand(5.),
            5.,
            ui.visuals().panel_fill,
        );
        paint.galley(pos, text, ui.visuals().text_color());
    }
}

pub fn mark(ctx: &egui::Context) -> egui::TextureHandle {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(include_bytes!(
        "../../apps/dashboard/icons/favicon-32.png"
    )));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [info.width as usize, info.height as usize],
        &pixels[..info.buffer_size()],
    );
    ctx.load_texture("Maker Workbox", image, Default::default())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Home,
    Gallery,
    Document,
    Bins,
    Baseplates,
    Scad,
    Queue,
    Layout,
    Labels,
    Cases,
    Sbc,
    Cuts,
}

const LEGACY_TABS: [Tab; 8] = [
    Tab::Bins,
    Tab::Scad,
    Tab::Layout,
    Tab::Baseplates,
    Tab::Labels,
    Tab::Cases,
    Tab::Cuts,
    Tab::Queue,
];
const LEGACY_APPS: [App; 8] = [
    App {
        name: "Bins",
        description: "Design Gridfinity and HF storage bins",
        icon: Icon::Box,
        color: Color32::from_rgb(102, 221, 179),
    },
    chrome::SCAD,
    App {
        name: "Layout",
        description: "Arrange bins in a drawer or case",
        icon: Icon::SquareSplitHorizontal,
        color: Color32::from_rgb(134, 200, 255),
    },
    App {
        name: "Baseplates",
        description: "Divide a GridClick base into printable tiles",
        icon: Icon::Shapes,
        color: Color32::from_rgb(160, 220, 152),
    },
    App {
        name: "Labels",
        description: "Create labels, sockets and test pieces",
        icon: Icon::FileText,
        color: Color32::from_rgb(255, 211, 110),
    },
    App {
        name: "Cases",
        description: "Build a rugged case with a fitted interior",
        icon: Icon::FileBox,
        color: Color32::from_rgb(192, 167, 253),
    },
    App {
        name: "Cut optimizer",
        description: "Plan linear and panel cuts in one project",
        icon: Icon::Ruler,
        color: Color32::from_rgb(255, 168, 114),
    },
    App {
        name: "Print queue",
        description: "Arrange parts on plates and export 3MF",
        icon: Icon::PrinterCheck,
        color: Color32::from_rgb(255, 184, 186),
    },
];
pub const SCAD_MODELS: App = App {
    name: "SCAD models",
    description: "Customize a local or GitHub SCAD model",
    icon: Icon::SlidersHorizontal,
    color: Color32::from_rgb(114, 213, 208),
};
const SBC: App = App {
    name: "SBC cases",
    description: "Fit an enclosure to a single-board computer",
    icon: Icon::SquareRoundCorner,
    color: Color32::from_rgb(240, 161, 199),
};
const HOME: App = App {
    name: "Home",
    description: "Choose a tool or open a design",
    ..LEGACY_APPS[3]
};
const PRIMARY: [Tab; 9] = [
    Tab::Scad,
    Tab::Gallery,
    Tab::Bins,
    Tab::Baseplates,
    Tab::Cases,
    Tab::Sbc,
    Tab::Layout,
    Tab::Labels,
    Tab::Cuts,
];
const PLANNER: App = App {
    name: "Planner",
    ..LEGACY_APPS[2]
};
const WORKSPACES: [App; PRIMARY.len()] = [
    chrome::SCAD,
    SCAD_MODELS,
    LEGACY_APPS[0],
    LEGACY_APPS[3],
    LEGACY_APPS[5],
    SBC,
    PLANNER,
    LEGACY_APPS[4],
    LEGACY_APPS[6],
];
const UTILITIES: [&str; 2] = [HOME.name, "Print queue"];
const PILOT: bool = cfg!(feature = "customizer");
pub fn model(tab: Tab) -> App {
    if tab == Tab::Sbc {
        return SBC;
    }
    LEGACY_APPS[LEGACY_TABS.iter().position(|&t| t == tab).unwrap()]
}
pub fn app(tab: Tab) -> App {
    if tab == Tab::Home {
        return HOME;
    }
    if PILOT {
        match tab {
            Tab::Document | Tab::Gallery => return SCAD_MODELS,
            Tab::Layout => return PLANNER,
            _ => {}
        }
    }
    model(tab)
}
fn tabs() -> &'static [Tab] {
    if PILOT { &PRIMARY } else { &LEGACY_TABS }
}
pub fn host(mark: egui::TextureId) -> Host<'static> {
    Host {
        thumbnail: Some(crate::home::workspace_art),
        mark,
        apps: if PILOT { &WORKSPACES } else { &LEGACY_APPS },
        utilities: if PILOT { &UTILITIES } else { &[] },
        version: env!("CARGO_PKG_VERSION"),
    }
}
pub fn navigate(ctx: &egui::Context, tab: Tab) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("destination"), Some(tab)));
    ctx.request_repaint();
}
pub fn switch(ctx: &egui::Context) -> Option<Tab> {
    if let Some(tab) = ctx.data_mut(|d| {
        d.remove_temp::<Option<Tab>>(egui::Id::unique("destination"))
            .flatten()
    }) {
        return Some(tab);
    }
    let name = chrome::take_switch(ctx)?;
    if PILOT && let Some(i) = UTILITIES.iter().position(|&s| s == name) {
        return Some([Tab::Home, Tab::Queue][i]);
    }
    tabs().iter().copied().find(|&tab| app(tab).name == name)
}
pub fn tools(ui: &mut Ui, mark: egui::TextureId, tab: Tab, actions: impl FnOnce(&mut Ui)) {
    chrome::toolbar(ui, &host(mark), app(tab), actions)
}
pub fn output_tools(ui: &mut Ui, actions: impl FnOnce(&mut Ui)) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), actions);
}

pub fn export_dropdown(ui: &mut Ui, enabled: bool, contents: impl FnOnce(&mut Ui)) {
    ui.add_enabled_ui(enabled, |ui| {
        ui.menu_button(
            (
                Icon::Download.image(ui),
                "Export",
                Icon::ChevronDown.image(ui),
            ),
            contents,
        );
    });
}

pub fn export_menu(ui: &mut Ui, enabled: bool) -> Option<(&'static str, scad_engine::Format)> {
    let mut selected = None;
    export_dropdown(ui, enabled, |ui| {
        for (label, ext, format) in [
            ("3MF…", "3mf", scad_engine::Format::ThreeMf),
            ("STL…", "stl", scad_engine::Format::StlBinary),
        ] {
            if ui.button(label).clicked() {
                selected = Some((ext, format));
                ui.close();
            }
        }
    });
    selected.filter(|_| enabled)
}

impl Desktop {
    pub fn project_bar(&mut self, ui: &mut Ui) {
        let doc = self.title.clone();
        let settings = chrome::title(
            ui,
            &host(self.mark.id()),
            app(self.tab),
            &doc,
            self.history.dirty(),
            |ui| {
                if self.batch.saving.is_some() {
                    ui.disable();
                }
                let mut open = false;
                let mut save = false;
                ui.menu_button(("File", Icon::ChevronDown.image(ui)), |ui| {
                    if ui
                        .button("Open project…")
                        .on_hover_text("Open a Maker Workbox project (.mwb)")
                        .clicked()
                    {
                        open = true;
                        ui.close();
                    }
                    if ui
                        .button("Save project as…")
                        .on_hover_text("Save the Maker Workbox project (.mwb)")
                        .clicked()
                    {
                        save = true;
                        ui.close();
                    }
                });
                if open {
                    self.error = self.open().err();
                }
                if save {
                    self.error = self.save().err();
                }
                if matches!(self.tab, Tab::Home | Tab::Gallery) {
                    return;
                }
                let undo = ui
                    .add_enabled_ui(self.history.can_undo(), |ui| Icon::Undo2.tool(ui, "Undo"))
                    .inner
                    .clicked();
                let redo = ui
                    .add_enabled(
                        self.history.can_redo(),
                        egui::Button::image(Icon::Undo2.image(ui).uv(egui::Rect {
                            min: egui::pos2(1., 0.),
                            max: egui::pos2(0., 1.),
                        }))
                        .frame_when_inactive(false),
                    )
                    .on_hover_text("Redo")
                    .clicked();
                if undo || redo {
                    if undo {
                        self.history.undo();
                    } else {
                        self.history.redo();
                    }
                    self.planner.clear_selection();
                    self.error = None;
                }
            },
        );
        if settings {
            self.editor.show_settings();
        }
        self.editor.settings_dialog(ui.ctx());
    }
}

#[test]
fn tab_groups_have_independent_selection_and_keyboard_focus() {
    use egui_kittest::{Harness, kittest::Queryable};
    let mut h = Harness::new_ui_state(
        |ui, state: &mut [usize; 2]| {
            state[0] = tab_strip(ui, 260., &["Parts", "Stock", "Setup"], state[0]);
            state[1] = tab_strip(ui, 260., &["Plan settings", "Sheet 1"], state[1]);
        },
        [0, 0],
    );
    h.run();
    h.get_by_label("Setup").click();
    h.run();
    assert_eq!(*h.state(), [2, 0]);
    h.get_by_label("Sheet 1").click();
    h.run();
    assert_eq!(*h.state(), [2, 1]);
    h.key_press(egui::Key::ArrowLeft);
    h.run();
    assert_eq!(*h.state(), [2, 0]);
}
#[test]
fn picker_reaches_every_workspace() {
    use egui_kittest::{Harness, kittest::Queryable};
    let mut h = Harness::new_ui_state(
        |ui, tab: &mut Tab| {
            if let Some(next) = switch(ui.ctx()) {
                *tab = next;
            }
            tools(ui, egui::TextureId::default(), *tab, |ui| {
                ui.label("Commands");
            });
        },
        tabs()[0],
    );
    for wanted in tabs().iter().copied().skip(1).chain([tabs()[0]]) {
        h.run();
        let label = format!("Switch app · {}", app(*h.state()).name);
        h.get_by_label(&label).click();
        h.run();
        h.get_by_label(app(wanted).name).click();
        h.run();
        assert_eq!(*h.state(), wanted);
    }
}

#[cfg(all(test, feature = "customizer"))]
#[test]
fn utilities_are_separate_from_workspaces() {
    use egui_kittest::{Harness, kittest::Queryable};
    let mut h = Harness::new_ui_state(
        |ui, tab: &mut Tab| {
            if let Some(next) = switch(ui.ctx()) {
                *tab = next;
            }
            tools(ui, egui::TextureId::default(), *tab, |_| {});
        },
        Tab::Scad,
    );
    for (label, wanted) in UTILITIES.into_iter().zip([Tab::Home, Tab::Queue]) {
        h.run();
        assert_eq!(host(egui::TextureId::default()).apps.len(), PRIMARY.len());
        h.get_by_label(&format!("Switch app · {}", app(*h.state()).name))
            .click();
        h.run();
        h.get_by_label(label).click();
        h.run();
        assert_eq!(*h.state(), wanted);
    }
}
#[test]
fn output_menu_routes_each_format_once() {
    use egui_kittest::{Harness, kittest::Queryable};
    let mut h = Harness::new_ui_state(
        |ui, chosen: &mut Vec<&'static str>| {
            ui.horizontal(|ui| {
                output_tools(ui, |ui| {
                    if let Some((ext, _)) = export_menu(ui, true) {
                        chosen.push(ext);
                    }
                })
            });
        },
        Vec::new(),
    );
    for name in ["3MF…", "STL…"] {
        h.run();
        h.get_by_label("Export").click();
        h.run();
        h.get_by_label(name).click();
        h.run();
    }
    assert_eq!(h.state(), &["3mf", "stl"]);
}
#[test]
fn home_shortcuts_dispatch_once_through_the_shell() {
    let ctx = egui::Context::default();
    for tab in [Tab::Queue, Tab::Layout, Tab::Bins, Tab::Cases, Tab::Gallery] {
        navigate(&ctx, tab);
        assert_eq!(switch(&ctx), Some(tab));
        assert_eq!(switch(&ctx), None);
    }
}
