use super::CATALOG;
use eframe::egui;

fn title(name: &str) -> String {
    let mut s = match name {
        "roundh" => "Round",
        "tapping" => "Self-tapping",
        "washer_locking" => "Lock washer",
        "nut_square" => "Square nut",
        "nut_nylon" => "Nylon lock nut",
        "tnut_1" => "T-nut 1",
        "tnut_2" => "T-nut 2",
        "phillips_slot" => "Phillips / slot",
        "phillips_square" => "Phillips / square",
        other => other,
    }
    .replace('_', " ");
    s[..1].make_ascii_uppercase();
    s
}

const STRIP: &[u8] = include_bytes!("symbols.png");
pub(super) fn options(ui: &mut egui::Ui, key: &str, value: &mut String) {
    let groups = categories();
    let offset = groups
        .iter()
        .take_while(|(k, _)| *k != key)
        .map(|(_, items)| items.len())
        .sum::<usize>();
    let items = groups.iter().find(|(k, _)| *k == key).unwrap().1;
    let id = egui::Id::unique(("label-symbol-strip", key));
    let texture = ui
        .data(|d| d.get_temp::<egui::TextureHandle>(id))
        .unwrap_or_else(|| {
            let pixels = image::load_from_memory(STRIP)
                .unwrap()
                .crop_imm(0, 72 * offset as u32, 96, 72 * items.len() as u32)
                .into_rgba8();
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [pixels.width() as usize, pixels.height() as usize],
                &pixels,
            );
            let t = ui
                .ctx()
                .load_texture("Label symbols", image, egui::TextureOptions::LINEAR);
            ui.data_mut(|d| d.insert_temp(id, t.clone()));
            t
        });
    let count = texture.size()[1] as f32 / 72.;
    let color = ui.visuals().strong_text_color();
    let item = |i: usize| {
        let y = i as f32;
        let uv =
            egui::Rect::from_min_max(egui::pos2(0., y / count), egui::pos2(1., (y + 1.) / count));
        (
            egui::Image::new((texture.id(), egui::vec2(24., 18.)))
                .uv(uv)
                .tint(color),
            title(&items[i]),
        )
    };
    let current = items.iter().position(|s| s == value).unwrap_or(0);
    crate::shell::field_response(ui, key, |ui| {
        egui::ComboBox::from_id_salt(key)
            .width(ui.available_width())
            .truncate()
            .selected_text(item(current))
            .show_ui(ui, |ui| {
                for (i, s) in items.iter().enumerate() {
                    ui.selectable_value(value, s.clone(), item(i));
                }
            })
            .response
            .on_hover_text(title(value))
    });
}

#[test]
fn every_option_has_an_icon() {
    let pixels = image::load_from_memory(STRIP).unwrap().into_rgba8();
    let rows = categories()
        .iter()
        .map(|(_, items)| items.len())
        .sum::<usize>();
    assert_eq!(pixels.dimensions(), (96, 72 * rows as u32));
    for row in pixels.as_chunks::<{ 96 * 72 * 4 }>().0 {
        assert!(row.iter().any(|v| *v != 0));
    }
}

fn categories() -> [(&'static str, &'static [String]); 5] {
    [
        ("Hardware", &CATALOG.hardware),
        ("Head", &CATALOG.fastener_heads),
        ("Shaft", &CATALOG.fastener_shafts),
        ("Threads", &CATALOG.fastener_threads),
        ("Driver", &CATALOG.fastener_drivers),
    ]
}

// Render one strip directly from the same modules used by the printed label.
#[test]
#[ignore = "Regenerate the icon strip after editing the label model or catalog"]
fn rebuild_symbol_icons() {
    use resvg::tiny_skia::*;
    let mut engine = scad_engine::Engine::default();
    let source = super::render::MODEL
        .rsplit_once("selected_model();")
        .unwrap()
        .0;
    let count = categories()
        .iter()
        .map(|(_, items)| items.len())
        .sum::<usize>();
    let mut atlas = Pixmap::new(96, 72 * count as u32).unwrap();
    let mut paint = Paint::default();
    paint.set_color_rgba8(255, 255, 255, 255);
    paint.anti_alias = true;
    let mut index = 0;
    for (group, items) in categories() {
        for name in items {
            let cy = 36. + 72. * index as f32;
            index += 1;
            if name == "none" {
                let mut path = PathBuilder::new();
                path.push_circle(48., cy, 22.);
                path.move_to(32., cy + 16.);
                path.line_to(64., cy - 16.);
                atlas.stroke_path(
                    &path.finish().unwrap(),
                    &paint,
                    &Stroke {
                        width: 5.,
                        ..Default::default()
                    },
                    Transform::identity(),
                    None,
                );
                continue;
            }
            let call = match group {
                "Hardware" => format!("cullenect_hardware(\"{name}\");"),
                "Head" => format!("cullenect_head(\"{name}\");"),
                "Shaft" => format!("cullenect_shaft(\"{name}\",\"none\");"),
                "Threads" => format!("cullenect_shaft(\"machine\",\"{name}\");"),
                _ => format!("cullenect_driver(\"{name}\");"),
            };
            let mesh = super::render::run(
                &mut engine,
                &format!("{source}\n{call}"),
                &serde_json::json!({}),
                &|| false,
            )
            .unwrap_or_else(|e| panic!("{call}: {e}"));
            let b = mesh.bounds().unwrap();
            let scale = (84. / b.size()[0]).min(60. / b.size()[1]);
            let mut path = PathBuilder::new();
            for tri in &mesh.triangles {
                let [a, b, c] = tri.map(|v| {
                    let p = mesh.vertices[v as usize];
                    [
                        48. + ((p[0] - (b.min[0] + b.max[0]) * 0.5) * scale) as f32,
                        cy - ((p[1] - (b.min[1] + b.max[1]) * 0.5) * scale) as f32,
                    ]
                });
                if (b[0] - a[0]) * (c[1] - a[1]) >= (c[0] - a[0]) * (b[1] - a[1]) {
                    continue;
                }
                path.move_to(a[0], a[1]);
                path.line_to(b[0], b[1]);
                path.line_to(c[0], c[1]);
                path.close();
            }
            atlas.fill_path(
                &path.finish().unwrap(),
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }
    atlas.save_png("src/labels/symbols.png").unwrap();
}
