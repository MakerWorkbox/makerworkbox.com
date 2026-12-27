#[cfg(test)]
mod render;
use crate::{Desktop, Tab, shell};
use eframe::egui::{self, Align2, Color32, ColorImage, FontId, Rect, Stroke, Ui, vec2};
use std::io::Cursor;

struct Card {
    title: &'static str,
    blurb: &'static str,
    tab: Tab,
    color: u32,
    art: &'static [u8],
}
const CARDS: [Card; 9] = [
    Card {
        title: "Planner",
        blurb: "Arrange bins to fit a drawer or case.",
        tab: Tab::Layout,
        color: 0xeee9fa,
        art: include_bytes!("home/planner.webp"),
    },
    Card {
        title: "Baseplates",
        blurb: "Size and split Gridfinity baseplates for your drawers.",
        tab: Tab::Baseplates,
        color: 0xe5f2ec,
        art: include_bytes!("home/plates.webp"),
    },
    Card {
        title: "Gridfinity bins",
        blurb: "Build bins with dividers and Cullenect label sockets.",
        tab: Tab::Bins,
        color: 0xe1f1f3,
        art: include_bytes!("home/bins.webp"),
    },
    Card {
        title: "HF bins",
        blurb: "Fit Harbor Freight Storehouse organizers 93928 and 93927.",
        tab: Tab::Bins,
        color: 0xf5efce,
        art: include_bytes!("home/hf.webp"),
    },
    Card {
        title: "Cases",
        blurb: "Design a rugged Gridfinity case with a solid or clear lid.",
        tab: Tab::Cases,
        color: 0xe5f2ec,
        art: include_bytes!("home/case.webp"),
    },
    Card {
        title: "SBC cases",
        blurb: "Build a board enclosure with extra layers and port openings.",
        tab: Tab::Sbc,
        color: 0xe2f1fb,
        art: include_bytes!("home/sbc.webp"),
    },
    Card {
        title: "Labels",
        blurb: "Make snap labels for bins and slide-in nameplates for cases.",
        tab: Tab::Labels,
        color: 0xf8edd9,
        art: include_bytes!("home/labels.webp"),
    },
    Card {
        title: "Cut optimizer",
        blurb: "Plan linear and panel cuts and print both lists together.",
        tab: Tab::Cuts,
        color: 0xe7eef7,
        art: include_bytes!("home/cuts.webp"),
    },
    Card {
        title: "SCAD Editor",
        blurb: "Write OpenSCAD code or customize a template with a live 3D preview.",
        tab: Tab::Scad,
        color: 0x1c3042,
        art: include_bytes!("home/bracket.webp"),
    },
];

fn decode(data: &[u8]) -> Option<ColorImage> {
    let mut decoder = image_webp::WebPDecoder::new(Cursor::new(data)).ok()?;
    let (w, h) = decoder.dimensions();
    let mut pixels = vec![0; decoder.output_buffer_size()?];
    decoder.read_image(&mut pixels).ok()?;
    let size = [w as usize, h as usize];
    Some(if decoder.has_alpha() {
        ColorImage::from_rgba_unmultiplied(size, &pixels)
    } else {
        ColorImage::from_rgb(size, &pixels)
    })
}
fn texture(ui: &Ui, card: &Card) -> egui::TextureHandle {
    let id = egui::Id::unique(("workbox-art", card.title));
    if let Some(t) = ui.ctx().data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return t;
    }
    let handle = ui.ctx().load_texture(
        card.title,
        decode(card.art).expect("embedded launcher artwork"),
        egui::TextureOptions::LINEAR,
    );
    ui.ctx().data_mut(|d| d.insert_temp(id, handle.clone()));
    handle
}
pub(crate) fn model_art(ui: &Ui, title: &str, rect: Rect) {
    if let Some(card) = CARDS.iter().find(|card| card.title == title) {
        paint_art(ui, card, rect);
    }
}
pub(crate) fn workspace_art(ui: &Ui, name: &str, rect: Rect) -> bool {
    let title = match name {
        "Bins" => "Gridfinity bins",
        "SCAD models" => "SCAD Editor",
        "SCAD Editor" => return false,
        name => name,
    };
    let Some(card) = CARDS.iter().find(|c| c.title == title) else {
        return false;
    };
    paint_art(ui, card, rect);
    true
}
fn heading(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name("Workbox heading".into()))
}
fn paint_art(ui: &Ui, card: &Card, art: Rect) {
    let p = ui.painter();
    let [_, red, g, b] = card.color.to_be_bytes();
    p.rect_filled(art, 8., Color32::from_rgb(red, g, b));
    let t = texture(ui, card);
    let fit = art;
    let size = t.size_vec2();
    let img = Rect::from_center_size(
        fit.center(),
        size * (fit.width() / size.x).min(fit.height() / size.y),
    );
    p.image(
        t.id(),
        img,
        Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
        Color32::WHITE,
    );
}
fn tile(ui: &Ui, card: &Card, r: Rect, pad: f32) -> bool {
    let res = ui
        .interact(r, ui.make_persistent_id(card.title), egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, res.enabled(), card.title));
    let p = ui.painter();
    let dark = ui.visuals().dark_mode;
    let active = res.hovered() || res.has_focus();
    let border = if active {
        workbox_cad_ui::theme::accent(ui)
    } else if dark {
        Color32::from_rgb(69, 81, 86)
    } else {
        Color32::from_gray(196)
    };
    let fill = if dark {
        Color32::from_rgb(37, 43, 47)
    } else {
        Color32::WHITE
    };
    p.rect(
        r,
        14.,
        fill,
        Stroke::new(if active { 2. } else { 1. }, border),
        egui::StrokeKind::Inside,
    );
    let inner = r.shrink(pad);
    let mut art = inner;
    art.max.y -= if pad >= 17. { 94. } else { 78. };
    paint_art(ui, card, art);
    let fg = ui.visuals().strong_text_color();
    let title = art.left_bottom() + vec2(0., if pad >= 17. { 15. } else { 7. });
    p.text(title, Align2::LEFT_TOP, card.title, heading(20.), fg);
    p.text(
        egui::pos2(inner.right(), title.y),
        Align2::RIGHT_TOP,
        "→",
        FontId::proportional(19.),
        fg,
    );
    let muted = if dark {
        Color32::from_rgb(193, 208, 205)
    } else {
        Color32::from_gray(71)
    };
    let desc = p.layout(
        card.blurb.into(),
        FontId::proportional(if inner.width() < 270. { 13. } else { 15. }),
        muted,
        inner.width(),
    );
    p.galley(title + vec2(0., 29.), desc, muted);
    res.clicked()
}
impl Desktop {
    pub fn home_ui(&mut self, ui: &mut Ui) {
        self.project_bar(ui);
        shell::tools(ui, self.mark.id(), Tab::Home, |ui| {
            ui.strong("Project");
            ui.add(egui::Label::new(&self.title).truncate());
            shell::output_tools(ui, |ui| self.printer_button(ui));
        });
        self.printer_dialog(ui.ctx());
        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(e) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            let height = ui.available_height();
            egui::ScrollArea::vertical().show(ui, |ui| {
                let width = (ui.available_width() - 32.).min(1086.);
                let cols = if width >= 900. {
                    3
                } else if width >= 596. {
                    2
                } else {
                    1
                };
                let spacious = height >= 970.;
                let gap = if spacious { 18. } else { 14. };
                let top = if spacious { 38. } else { 12. };
                let head = if spacious { 90. } else { 68. };
                let h = ((height - top - head - 3. * gap) / 3.).clamp(212., 287.);
                let w = (width - gap * (cols - 1) as f32) / cols as f32;
                let (zone, _) = ui.allocate_exact_size(
                    vec2(
                        width,
                        top + head + (h + gap) * CARDS.len().div_ceil(cols) as f32,
                    ),
                    egui::Sense::hover(),
                );
                let start = egui::pos2(ui.max_rect().center().x - width / 2., zone.top() + top);
                let size = if spacious && cols == 3 {
                    56.
                } else if cols == 3 {
                    44.
                } else {
                    30.
                };
                ui.painter().text(
                    start,
                    Align2::LEFT_TOP,
                    "What are you making?",
                    heading(size),
                    ui.visuals().strong_text_color(),
                );
                let bar = Rect::from_min_size(
                    start + vec2(0., if cols == 1 { 36. } else { 4. }),
                    vec2(width, 32.),
                );
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(bar)
                        .layout(egui::Layout::right_to_left(egui::Align::Center)),
                    |ui| {
                        if ui
                            .add_sized([100., 30.], egui::Button::new("Print queue"))
                            .clicked()
                        {
                            shell::navigate(ui.ctx(), Tab::Queue);
                        }
                        if ui
                            .add_sized([118., 30.], egui::Button::new("Open project…"))
                            .clicked()
                        {
                            self.error = self.open().err();
                        }
                    },
                );
                for (i, card) in CARDS.iter().enumerate() {
                    let pos = start
                        + vec2(
                            (i % cols) as f32 * (w + gap),
                            head + (i / cols) as f32 * (h + gap),
                        );
                    if tile(
                        ui,
                        card,
                        Rect::from_min_size(pos, vec2(w, h)),
                        if spacious { 18. } else { 14. },
                    ) {
                        let tab = card.tab;
                        if tab == Tab::Bins
                            && let Err(err) =
                                self.history.choose_bin_system(card.title == "HF bins")
                        {
                            self.error = Some(err);
                            continue;
                        }
                        shell::navigate(ui.ctx(), tab);
                    }
                }
            });
        });
    }
}
#[test]
fn all_card_art_decodes() {
    for card in &CARDS {
        assert!(decode(card.art).is_some(), "{}", card.title);
    }
}
