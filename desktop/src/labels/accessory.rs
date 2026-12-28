//! Label fit checks and subtractive socket tools. Keep the design origin of negative volumes.
use super::render::{MODEL, run};
use scad_engine::{Color, Engine, Geometry};
use serde_json::json;
use std::sync::Arc;
pub mod ui;

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Part {
    #[default]
    Socket,
    Negative,
    Vertical,
    VerticalNegative,
    Spacer,
}
impl Part {
    const ALL: [Self; 5] = [
        Self::Socket,
        Self::Negative,
        Self::Vertical,
        Self::VerticalNegative,
        Self::Spacer,
    ];
    fn output(self) -> i32 {
        match self {
            Self::Socket => 10,
            Self::Negative => 11,
            Self::Vertical => 20,
            Self::VerticalNegative => 21,
            Self::Spacer => 1,
        }
    }
    fn negative(self) -> bool {
        matches!(self, Self::Negative | Self::VerticalNegative)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Design {
    part: Part,
    width: f64,
    thickness: f64,
}
impl Default for Design {
    fn default() -> Self {
        Self {
            part: Part::Socket,
            width: 1.,
            thickness: 0.2,
        }
    }
}
impl Design {
    pub fn validate(self) -> Result<(), String> {
        if !(0.3..=8.).contains(&self.width) || !(0.05..=0.6).contains(&self.thickness) {
            return Err(
                "Choose a width of 0.3 to 8 U and a shim thickness of 0.05 to 0.6 mm.".into(),
            );
        }
        Ok(())
    }
    pub fn render(
        self,
        engine: &mut Engine,
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Result<Arc<Geometry>, String> {
        self.validate()?;
        let mut mesh = if self.part == Part::Spacer {
            // The upstream output selector omits the spacer. Use a single unmarked shim.
            run(
                engine,
                "label_width=1; thickness=0.2; linear_extrude(height=thickness) translate([0.5,0.5]) offset(r=0.5,$fn=48) square([42*label_width-7,10]);",
                &json!({"label_width":self.width,"thickness":self.thickness}),
                cancel,
            )?
        } else {
            run(
                engine,
                MODEL,
                &json!({"Select_Output":self.part.output(),"label_width":self.width,"backward_compatible":true}),
                cancel,
            )?
        };
        let bounds = mesh.bounds().ok_or("Empty accessory.")?;
        if !self.part.negative() {
            for v in &mut mesh.vertices {
                v[2] -= bounds.min[2];
            }
        }
        // Adjacent ribs can share a vertex at STL precision. Weld once before
        // preview and export so the 3MF and the binary STL have the same faces.
        for coordinate in mesh.vertices.iter_mut().flatten() {
            *coordinate = f64::from(*coordinate as f32);
        }
        mesh.weld();
        if !mesh.is_closed() || mesh.volume() <= 0. {
            return Err("The accessory is not a closed solid. Check its dimensions.".into());
        }
        mesh.paint(Color::NONE);
        Ok(Arc::new(Geometry::Solid(mesh)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accessory_geometry() {
        let mut engine = Engine::default();
        for part in Part::ALL {
            for width in (3..=80).map(|tick| tick as f64 / 10.) {
                let design = Design {
                    part,
                    width,
                    ..Default::default()
                };
                let g = design.render(&mut engine, &|| false).unwrap();
                let Geometry::Solid(m) = g.as_ref() else {
                    panic!()
                };
                let b = m.bounds().unwrap();
                let x = 42. * width - 6.;
                let expected = match part {
                    Part::Socket => [x + 4., 15.3, 2.2],
                    Part::Negative => [x + 0.3, 11.3, 1.2],
                    Part::Vertical => [x + 4.4, 2.4, 16.3],
                    Part::VerticalNegative => [x + 0.6, 1.4, 12.7],
                    Part::Spacer => [x, 11., 0.2],
                };
                for (actual, target) in b.size().into_iter().zip(expected) {
                    assert!(
                        (actual - target).abs() < 0.001,
                        "{part:?} {width} {:?}",
                        b.size()
                    );
                }
                assert!(b.min[2].abs() < 0.001 && m.volume() > 0.);
            }
        }
    }
    #[test]
    fn project_and_history_keep_the_shim_and_reject_invalid_files() {
        use crate::project::{self, History};
        let mut h = History::default();
        let mut d = Design {
            part: Part::Spacer,
            width: 1.5,
            thickness: 0.15,
        };
        h.set_accessory(d, None).unwrap();
        let revision = h.revision();
        d.thickness = 0.25;
        h.set_accessory(d, Some(revision)).unwrap();
        h.undo();
        assert!(!h.dirty());
        h.redo();
        assert_eq!(h.project().accessory, Some(d));
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("shim.mwb");
        project::save(&path, h.project()).unwrap();
        assert_eq!(project::open(&path).unwrap(), *h.project());
        let mut json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(json["version"], 11);
        for version in [10, 12] {
            json["version"] = json!(version);
            std::fs::write(&path, json.to_string()).unwrap();
            assert!(project::open(&path).is_err());
        }
        json["version"] = json!(11);
        json["accessory"]["width"] = json!(0.);
        std::fs::write(&path, json.to_string()).unwrap();
        assert!(project::open(&path).is_err());
        d.width = f64::NAN;
        assert!(h.set_accessory(d, None).is_err());
        assert_eq!(h.project().accessory.unwrap().width, 1.5);
    }
}
