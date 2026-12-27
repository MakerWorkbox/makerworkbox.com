use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Slicer {
    #[default]
    #[serde(rename = "")]
    Ask,
    Orca,
    Bambu,
    Creality,
    Prusa,
    Cura,
}

impl Slicer {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ask => "Ask each time",
            Self::Orca => "OrcaSlicer",
            Self::Bambu => "Bambu Studio",
            Self::Creality => "Creality Print",
            Self::Prusa => "PrusaSlicer",
            Self::Cura => "Cura",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Printer {
    pub name: String,
    pub width: f64,
    pub depth: f64,
    pub height: f64,
    pub nozzle: f64,
    pub layer: f64,
    pub ams: bool,
    pub preset: String,
    pub slicer: Slicer,
}

pub static MODELS: LazyLock<Vec<Printer>> = LazyLock::new(|| {
    let rows: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("printers.json")).expect("printer catalog");
    rows.into_iter()
        .map(|mut row| {
            row["nozzle"] = 0.4.into();
            row["layer"] = 0.2.into();
            row["slicer"] = "".into();
            serde_json::from_value(row).expect("printer model")
        })
        .collect()
});

#[derive(Debug, PartialEq)]
pub enum Fit {
    Fits,
    Rotate,
    TooLarge,
}

impl Printer {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty()
            || self.name.chars().count() > 60
            || self.name.chars().any(char::is_control)
        {
            return Err("Enter a printer name of 1 to 60 characters.".into());
        }
        if !matches!(self.preset.as_str(), "" | "x1c" | "x2d" | "h3c") {
            return Err("Unknown printer preset.".into());
        }
        for (field, value, min, max) in [
            ("Bed width", self.width, 56., 510.),
            ("Bed depth", self.depth, 56., 510.),
            ("Build height", self.height, 1., 2000.),
            ("Nozzle", self.nozzle, 0.1, 1.2),
            ("Layer height", self.layer, 0.04, 0.8),
        ] {
            if !(min..=max).contains(&value) {
                return Err(format!("{field} must be {min} to {max} mm."));
            }
        }
        Ok(())
    }

    pub fn fit(&self, [x, y, z]: [f64; 3]) -> Fit {
        if z <= self.height {
            if x <= self.width && y <= self.depth {
                return Fit::Fits;
            }
            if y <= self.width && x <= self.depth {
                return Fit::Rotate;
            }
        }
        Fit::TooLarge
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validate_models_and_check_all_axes() {
        assert_eq!(MODELS.len(), 34);
        for p in MODELS.iter() {
            p.validate().unwrap();
        }
        let mut p = MODELS
            .iter()
            .find(|p| p.name == "Prusa MK4S")
            .unwrap()
            .clone();
        assert_eq!(p.fit([250., 210., 220.]), Fit::Fits);
        assert_eq!(p.fit([210., 250., 220.]), Fit::Rotate);
        assert_eq!(p.fit([210., 250., 221.]), Fit::TooLarge);
        assert_eq!(p.fit([212., 212., 10.]), Fit::TooLarge);
        p.nozzle = f64::NAN;
        assert!(p.validate().is_err());
    }
}
