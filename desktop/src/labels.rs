//! Cullenect labels share the planner's model, font catalog and portable label format.
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
mod fonts;
pub(crate) fn case_asset(name: &str) -> Result<Vec<u8>, String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(include_bytes!("../label-fonts.zip")))
        .map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(
        &mut zip.by_name(name).map_err(|e| e.to_string())?,
        &mut bytes,
    )
    .map_err(|e| e.to_string())?;
    Ok(bytes)
}
pub(crate) const CASE_FACE: &str = "roboto-condensed-latin-700-normal.ttf";
pub(crate) fn frame_plate(view: &mut workbox_cad_ui::SolidView, bounds: scad_engine::Bounds) {
    view.focus_region(workbox_cad_ui::Region {
        min: bounds.min,
        max: bounds.max,
        facing: [0., -0.6, 0.8],
    });
}
pub fn case_font(engine: &mut scad_engine::Engine, text: &str) -> Result<String, String> {
    fonts::select(
        engine,
        &TextBlock {
            font: "Roboto Condensed".into(),
            style: "Bold".into(),
            text: text.into(),
            ..Default::default()
        },
    )
}
mod grid;
mod icons;
pub(crate) mod installed;
pub(crate) mod sheets;
pub use grid::Defaults;
mod ui;
pub use ui::Workbench;
pub(crate) mod accessory;
mod render;
#[derive(Deserialize)]
struct Catalog {
    fonts: Vec<String>,
    font_styles: Vec<String>,
    hardware: Vec<String>,
    fastener_heads: Vec<String>,
    fastener_shafts: Vec<String>,
    fastener_threads: Vec<String>,
    fastener_drivers: Vec<String>,
}
static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../apps/labels/app/src/catalog.json")).unwrap()
});
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
struct TextBlock {
    text: String,
    align: String,
    font: String,
    style: String,
    size: f64,
    dx: f64,
    dy: f64,
}
impl Default for TextBlock {
    fn default() -> Self {
        Self {
            text: String::new(),
            align: "left".into(),
            font: "Open Sans".into(),
            style: "Regular".into(),
            size: 5.,
            dx: 0.,
            dy: 0.,
        }
    }
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
struct Fastener {
    show: bool,
    head: String,
    shaft: String,
    threads: String,
    driver: String,
    flange: bool,
    security: bool,
}
impl Default for Fastener {
    fn default() -> Self {
        Self {
            show: false,
            head: "socket".into(),
            shaft: "machine".into(),
            threads: "full".into(),
            driver: "phillips".into(),
            flange: false,
            security: false,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
struct Size {
    width: f64,
    height: f64,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Label {
    pub id: String,
    name: String,
    pub qty: u16,
    tags: Vec<String>,
    target: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    nameplate: Option<Size>,
    width_u: f64,
    surface: String,
    pub text_color: String,
    backward_compatible: bool,
    text1: TextBlock,
    text2: TextBlock,
    fastener: Fastener,
    hardware: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    overrides: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    created_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    updated_at: Option<String>,
}
impl Default for Label {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            qty: 1,
            tags: vec![],
            target: "gridfinity".into(),
            nameplate: None,
            width_u: 1.,
            surface: "flush".into(),
            text_color: "#333333".into(),
            backward_compatible: true,
            text1: TextBlock::default(),
            text2: TextBlock {
                align: "right".into(),
                size: 6.,
                ..Default::default()
            },
            fastener: Fastener::default(),
            hardware: "none".into(),
            overrides: vec![],
            created_at: None,
            updated_at: None,
        }
    }
}
impl Defaults {
    pub(crate) fn nameplate(
        &self,
        [width, height]: [f64; 2],
        title: &str,
        size: f64,
        ams: bool,
    ) -> Result<Label, String> {
        let mut label = self.blank();
        label.id = uuid::Uuid::new_v4().to_string();
        label.name = title.into();
        label.target = "case".into();
        label.nameplate = Some(Size { width, height });
        label.text1.text = title.into();
        label.text1.align = "center".into();
        label.text1.size = size.min(11.).min(height * 0.6);
        label.overrides.push("target".into());
        if !ams && label.flush() {
            label.surface = "emboss".into();
            label.overrides.push("surface".into());
        }
        label.validate()?;
        Ok(label)
    }
    pub(crate) fn bin_label(&self, name: &str, units: u8, ams: bool) -> Result<Label, String> {
        let mut label = self.blank();
        label.id = format!("interior-{units}");
        label.name = name.into();
        label.target = "gridfinity".into();
        label.text1.text = name.into();
        label.width_u = units.into();
        if !ams && label.flush() {
            label.surface = "emboss".into();
        }
        label.validate()?;
        Ok(label)
    }
}
impl Label {
    pub(crate) fn is_case(&self) -> bool {
        self.target == "case"
    }
    pub(crate) fn with_symbol(mut self) -> Self {
        self.fastener.show = true;
        self
    }
    pub fn sample() -> Self {
        let mut l = Self {
            id: "m3-lock-nut".into(),
            name: "M3 nylon lock nuts".into(),
            hardware: "nut_nylon".into(),
            ..Default::default()
        };
        l.text1.text = "M3".into();
        l
    }
    pub fn title(&self) -> &str {
        [&self.name, &self.text1.text, &self.text2.text]
            .into_iter()
            .find(|s| !s.trim().is_empty())
            .map_or("Label", String::as_str)
    }
    pub fn size(&self) -> [f64; 3] {
        if self.target == "case"
            && let Some(s) = self.nameplate
        {
            return [s.width, s.height, 2.];
        }
        [42. * self.width_u - 6., 11., 1.2]
    }
    pub fn flush(&self) -> bool {
        self.surface == "flush"
    }
    pub fn flip(&self, m: &mut scad_engine::Mesh) {
        let [_, h, z] = self.size();
        for v in &mut m.vertices {
            v[1] = h - v[1];
            v[2] = z - v[2];
            if v[2].abs() < 1e-7 {
                v[2] = 0.;
            }
        }
    }
    pub fn marked(&self) -> bool {
        self.fastener.show
            || self.hardware != "none"
            || !self.text1.text.trim().is_empty()
            || !self.text2.text.trim().is_empty()
    }
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=50).contains(&self.qty)
            || !(0.25..=8.).contains(&self.width_u)
            || self.name.len() > 1024
            || self.id.len() > 128
            || !self
                .id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
            || !matches!(self.target.as_str(), "gridfinity" | "hf" | "case")
            || !matches!(self.surface.as_str(), "flush" | "deboss" | "emboss")
            || self.target == "case"
                && !self.nameplate.is_some_and(|s| {
                    (5.0..=600.).contains(&s.width) && (5.0..=30.).contains(&s.height)
                })
            || self.text_color.len() != 7
            || !self.text_color.starts_with('#')
            || !self.text_color[1..].bytes().all(|c| c.is_ascii_hexdigit())
        {
            return Err("Check the label size, target, color and quantity.".into());
        }
        let c = &*CATALOG;
        let f = &self.fastener;
        if !c.hardware.contains(&self.hardware)
            || !c.fastener_heads.contains(&f.head)
            || !c.fastener_shafts.contains(&f.shaft)
            || !c.fastener_threads.contains(&f.threads)
            || !c.fastener_drivers.contains(&f.driver)
        {
            return Err("Choose a supported hardware or fastener symbol.".into());
        }
        for t in [&self.text1, &self.text2] {
            if !c.fonts.contains(&t.font)
                || !c.font_styles.contains(&t.style)
                || t.text.encode_utf16().count() > 200
                || t.text.chars().any(char::is_control)
                || !matches!(t.align.as_str(), "left" | "center" | "right")
                || !(1.0..=11.).contains(&t.size)
                || !(-50.0..=50.).contains(&t.dx)
                || !(-50.0..=50.).contains(&t.dy)
            {
                return Err("Check the label font, size and offsets.".into());
            }
        }
        Ok(())
    }
}

pub fn validate(labels: &[Label]) -> Result<(), String> {
    let mut ids = std::collections::HashSet::new();
    for label in labels {
        label.validate()?;
        if label.id.is_empty() || !ids.insert(&label.id) {
            return Err("Each label needs a unique ID.".into());
        }
    }
    Ok(())
}
