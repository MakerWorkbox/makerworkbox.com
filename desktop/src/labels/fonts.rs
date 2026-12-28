use super::*;
use harfrust::{Font, ShaperFont};
use scad_engine::{Engine, Fonts};
use std::io::{Cursor, Read};

struct Face {
    family: String,
    weight: i32,
    italic: bool,
    bytes: Vec<u8>,
    spec: String,
}
static FACES: LazyLock<Vec<Face>> = LazyLock::new(|| {
    let mut zip =
        zip::ZipArchive::new(Cursor::new(include_bytes!("../../label-fonts.zip"))).unwrap();
    let mut faces = vec![];
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).unwrap();
        let file = f.name().unwrap();
        let Some((family, tail)) = file.split_once("-latin-") else {
            continue;
        };
        let (weight, style) = tail.split_once('-').unwrap();
        let family = family.to_string();
        let weight = weight.parse().unwrap();
        let italic = style == "italic.ttf";
        let mut bytes = vec![];
        f.read_to_end(&mut bytes).unwrap();
        let mut fonts = Fonts::default();
        assert_eq!(fonts.add(bytes.clone()), 1);
        faces.push(Face {
            family,
            weight,
            italic,
            bytes,
            spec: fonts.names().remove(0),
        });
    }
    faces
});
pub fn select(engine: &mut Engine, t: &TextBlock) -> Result<String, String> {
    let family = t.font.to_ascii_lowercase().replace(' ', "-");
    let italic = t.style.contains("Italic");
    let weight = match t.style.trim_end_matches("Italic").trim() {
        "Thin" => 100,
        "ExtraLight" => 200,
        "Light" => 300,
        "Medium" => 500,
        "SemiBold" => 600,
        "Bold" => 700,
        "ExtraBold" => 800,
        "Black" => 900,
        _ => 400,
    };
    let face = FACES
        .iter()
        .filter(|f| f.family == family)
        .min_by_key(|f| (f.weight - weight).abs() + if f.italic == italic { 0 } else { 450 })
        .ok_or("Missing bundled label font.")?;
    let font = Font::new(face.bytes.clone(), 0).ok_or("Invalid font.")?;
    let shaper = ShaperFont::new(&font);
    if let Some(c) = t
        .text
        .chars()
        .find(|&c| shaper.nominal_glyph(c as u32).is_none())
    {
        return Err(format!(
            "{} has no glyph for “{c}”. Choose a different font or character.",
            t.font
        ));
    }
    if !engine.fonts().names().contains(&face.spec) {
        engine.fonts_mut().add(face.bytes.clone());
    }
    Ok(face.spec.clone())
}

#[test]
fn faces_are_available_for_all_web_choices() {
    let mut e = Engine::default();
    let mut t = TextBlock {
        text: "M3".into(),
        ..Default::default()
    };
    assert_eq!(FACES.len(), 143);
    for family in &CATALOG.fonts {
        t.font.clone_from(family);
        for style in &CATALOG.font_styles {
            t.style.clone_from(style);
            let spec = select(&mut e, &t).unwrap();
            assert!(e.fonts().has_family(&spec));
        }
    }
}
