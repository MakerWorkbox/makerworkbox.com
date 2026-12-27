//! Portable Cut Optimizer version 1 projects. Geometry is always in millimetres.
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
mod blades;
mod engine;
pub use blades::Blades;

#[cfg(test)]
mod tests;
macro_rules! options {
    ($name:ident,$($v:ident),+) => {
        #[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize, Deserialize, JsonSchema)]
        #[serde(rename_all="lowercase")]
        enum $name{$($v),+}
    }
}

#[cfg(test)]
pub(crate) fn sample_sheet() -> serde_json::Value {
    serde_json::to_value(&engine::optimize(&Job::cabinet())[0].layouts[0]).unwrap()
}
options!(Mode, Sheet, Linear);
options!(Units, Mm, In);
options!(Grain, None, Length, Width);
options!(Algorithm, Auto, Guillotine, Strip);
options!(Objective, Alignment, Cuts, Offcut, Material);
options!(Direction, Mixed, Horizontal, Vertical);
options!(Inches, Decimal, Fraction);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Row {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stock_id: Option<String>,
    id: String,
    label: String,
    material: String,
    thickness: f64,
    length: f64,
    width: f64,
    quantity: usize,
    grain: Grain,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Settings {
    kerf: f64,
    trim: f64,
    algorithm: Algorithm,
    objective: Objective,
    #[serde(skip_serializing_if = "Option::is_none")]
    strip_direction: Option<Direction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    min_usable_offcut_width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    blade_profile_id: Option<String>,
}
#[derive(Default, Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Overrides {
    #[serde(skip_serializing_if = "Option::is_none")]
    algorithm: Option<Algorithm>,
    #[serde(skip_serializing_if = "Option::is_none")]
    objective: Option<Objective>,
    #[serde(skip_serializing_if = "Option::is_none")]
    strip_direction: Option<Direction>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    min_usable_offcut_width: Option<Option<f64>>,
}
impl Overrides {
    fn update(&mut self, before: &Settings, after: &Settings) {
        if after.algorithm != before.algorithm {
            self.algorithm = Some(after.algorithm);
        }
        if after.objective != before.objective {
            self.objective = Some(after.objective);
        }
        if after.strip_direction != before.strip_direction {
            self.strip_direction = after.strip_direction;
        }
        if after.min_usable_offcut_width != before.min_usable_offcut_width {
            self.min_usable_offcut_width = Some(after.min_usable_offcut_width);
        }
    }
}
fn nullable<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<f64>>, D::Error> {
    Option::<f64>::deserialize(d).map(Some)
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Job {
    version: u8,
    name: String,
    mode: Mode,
    units: Units,
    #[serde(skip_serializing_if = "Option::is_none")]
    inch_format: Option<Inches>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fraction_precision: Option<u8>,
    settings: Settings,
    parts: Vec<Row>,
    stock: Vec<Row>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    material_colors: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    sheet_settings: BTreeMap<String, Overrides>,
}
mod stock;
impl Job {
    pub fn cabinet() -> Self {
        Self::parse(include_bytes!(
            "../../apps/cut-optimizer/examples/cabinet-whole-mm.cutcraft.json"
        ))
        .expect("Bundled cabinet")
    }
    pub fn frame() -> Self {
        let mut j = Self::cabinet();
        let bar = |id: &str, label: &str, length, quantity| Row {
            stock_id: None,
            id: id.into(),
            label: label.into(),
            length,
            quantity,
            width: 20.,
            thickness: 20.,
            material: "Aluminum extrusion".into(),
            grain: Grain::None,
        };
        j.mode = Mode::Linear;
        j.name = "Workshop frame".into();
        j.settings.kerf = 2.;
        j.settings.trim = 5.;
        j.settings.objective = Objective::Material;
        j.parts = vec![
            bar("rail", "Long rail", 700., 4),
            bar("cross", "Cross member", 450., 6),
        ];
        j.stock = vec![bar("bar", "Stock bar", 3000., 3)];
        j.sheet_settings.clear();
        j.material_colors.clear();
        j
    }
    fn parse(bytes: &[u8]) -> Result<Self, String> {
        let j: Self =
            serde_json::from_slice(bytes).map_err(|e| format!("Invalid cut project. {e}"))?;
        j.validate()?;
        Ok(j)
    }
    pub(crate) fn check_agent_limits(&self) -> Result<(), String> {
        if self
            .parts
            .iter()
            .chain(&self.stock)
            .any(|r| r.id.len() > 1000)
            || self.material_colors.len() > 1000
            || self.sheet_settings.len() > 1000
            || self.sheet_settings.keys().any(|k| k.len() > 1024)
            || self
                .settings
                .blade_profile_id
                .as_ref()
                .is_some_and(|s| s.len() > 1024)
        {
            return Err("Too many cut settings or an oversized setting ID.".into());
        }

        Ok(())
    }
    pub fn validate(&self) -> Result<(), String> {
        self.validate_links()?;
        if self.version != 1 || self.name.chars().count() > 200 {
            return Err("Use a version 1 cut project with a name up to 200 characters.".into());
        }
        if ![self.settings.kerf, self.settings.trim]
            .iter()
            .all(|v| (0.0..=1000.).contains(v))
            || self
                .fraction_precision
                .is_some_and(|v| !matches!(v, 2 | 4 | 8 | 16 | 32 | 64))
        {
            return Err("Check blade kerf, edge trim and fraction precision.".into());
        }
        if self.material_colors.iter().any(|(k, v)| {
            k.chars().count() > 200
                || v.len() != 7
                || !v.starts_with('#')
                || !v[1..].bytes().all(|b| b.is_ascii_hexdigit())
        }) {
            return Err("Use six-digit hex material colors.".into());
        }
        if self
            .sheet_settings
            .values()
            .filter_map(|s| s.min_usable_offcut_width.flatten())
            .chain(self.settings.min_usable_offcut_width)
            .any(|n| !(0.0..=1e6).contains(&n))
        {
            return Err("Check the minimum usable offcut width.".into());
        }
        for (name, rows) in [("part", &self.parts), ("stock", &self.stock)] {
            let mut ids = HashSet::new();
            let mut total = 0;
            for r in rows {
                if r.id.is_empty()
                    || !ids.insert(&r.id)
                    || r.label.chars().count() > 200
                    || r.material.trim().is_empty()
                    || r.material.chars().count() > 200
                {
                    return Err(format!(
                        "Check {name} labels, material names and unique IDs."
                    ));
                }
                if [r.length, r.width, r.thickness]
                    .iter()
                    .any(|&v| !(v > 0. && v <= 1e6))
                {
                    return Err(format!(
                        "{} needs positive dimensions up to 1,000,000 mm.",
                        r.label
                    ));
                }
                if !(1..=500).contains(&r.quantity) {
                    return Err(format!("Enter 1–500 pieces for {}.", r.label));
                }
                total += r.quantity;
                if total > 500 {
                    return Err(format!("Use at most 500 {name} pieces."));
                }
            }
            if rows.is_empty() {
                return Err(format!("Add at least one {name} row."));
            }
        }
        Ok(())
    }
    fn settings_for(&self, instance: &str) -> Settings {
        let mut s = self.settings.clone();
        if let Some(o) = self.sheet_settings.get(instance) {
            s.algorithm = o.algorithm.unwrap_or(s.algorithm);
            s.objective = o.objective.unwrap_or(s.objective);
            s.strip_direction = o.strip_direction.or(s.strip_direction);
            s.min_usable_offcut_width = o
                .min_usable_offcut_width
                .unwrap_or(s.min_usable_offcut_width);
        }
        s
    }
    pub(crate) fn linear(&self) -> bool {
        self.mode == Mode::Linear
    }
    fn scale(&self) -> f64 {
        if self.units == Units::In { 25.4 } else { 1. }
    }
    fn unit(&self) -> &'static str {
        if self.units == Units::In { "in" } else { "mm" }
    }
    fn dim(&self, n: f64) -> String {
        let d = n / self.scale();
        if self.units == Units::In && self.inch_format == Some(Inches::Fraction) {
            let mut den = self.fraction_precision.unwrap_or(16) as u64;
            let value = (d * den as f64).round() as u64;
            if (d - value as f64 / den as f64).abs() > 1e-9 {
                return Self::decimal(d);
            }
            let whole = value / den;
            let mut num = value % den;
            if num == 0 {
                return whole.to_string();
            }
            while num.is_multiple_of(2) {
                den /= 2;
                num /= 2;
            }
            if whole == 0 {
                return format!("{num}/{den}");
            }
            return format!("{whole} {num}/{den}");
        }
        Self::decimal(d)
    }
    fn decimal(d: f64) -> String {
        format!("{d:.8}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    }
}

mod print;
mod ui;
pub use ui::Workbench;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Design {
    pub job: Job,
    pub choice: usize,
}
impl Design {
    // Portable web projects omit the desktop's selected alternative.
    fn preferred(job: Job) -> Result<Self, String> {
        job.validate()?;
        let choice = if job.linear() || job.sheet_settings.is_empty() {
            0
        } else {
            let plans = engine::optimize(&job);
            plans
                .iter()
                .position(|p| p.conflict.is_none())
                .ok_or_else(|| plans[0].conflict.clone().unwrap())?
        };
        Ok(Self { job, choice })
    }
    pub fn validate(&self) -> Result<(), String> {
        self.job.validate()?;
        if self.choice != 0 || !self.job.sheet_settings.is_empty() {
            let plans = engine::optimize(&self.job);
            let p = plans
                .get(self.choice)
                .ok_or("The selected cutting layout is unavailable.")?;
            if let Some(e) = &p.conflict {
                return Err(e.clone());
            }
        }
        Ok(())
    }
}
impl Default for Design {
    fn default() -> Self {
        Self {
            job: Job::cabinet(),
            choice: 0,
        }
    }
}
