use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

pub(crate) mod gizmo;
mod photo;
mod scad;
mod svg;
mod ui;

pub(crate) fn set_revision(ui: &eframe::egui::Ui, revision: u64) {
    ui.data_mut(|d| d.insert_temp(eframe::egui::Id::unique("tools-revision"), revision));
}

type Point = [f64; 2];
const LIMIT: usize = 32;
const MAX_POINTS: usize = 512;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct Tools {
    pub pockets: Vec<Pocket>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Pocket {
    pub name: String,
    pub shape: Shape,
    pub width: f64,
    pub length: f64,
    pub x: f64,
    pub y: f64,
    pub angle: f64,
    pub depth: f64,
    pub clearance: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub enum Shape {
    Rectangle,
    Ellipse,
    Capsule,
    /// Coordinates in the unit box [-0.5, 0.5], with positive Y toward the back.
    Outline(Vec<Point>),
}

pub struct Cut {
    pub points: Vec<Point>,
    pub depth: f64,
    pub clearance: f64,
}

impl Tools {
    pub fn validate(&self, size: [f64; 3]) -> Result<(), String> {
        if size.iter().any(|v| !v.is_finite() || *v <= 0.) {
            return Err("Choose a larger bin for tool pockets.".into());
        }
        if self.pockets.len() > LIMIT {
            return Err(format!("Use up to {LIMIT} pockets per bin."));
        }
        for (i, pocket) in self.pockets.iter().enumerate() {
            pocket
                .validate(size)
                .map_err(|msg| format!("Pocket {}. {msg}", i + 1))?;
        }
        Ok(())
    }

    pub fn cuts(&self) -> Vec<Cut> {
        self.pockets.iter().map(Pocket::cut).collect()
    }
}

#[test]
fn svg_tools_survive_project_and_queue() {
    use crate::{bin::Bin, project, queue::Job};
    use scad_engine::{Engine, Geometry};
    let (points,width,length)=svg::parse(r#"<svg xmlns="http://www.w3.org/2000/svg" width="20mm" height="20mm" viewBox="0 0 20 20"><path d="M0 0 H20 V8 H8 V20 H0 Z"/></svg>"#).unwrap();
    let tools = std::sync::Arc::new(Tools {
        pockets: vec![Pocket {
            name: "Square".into(),
            shape: Shape::Outline(points),
            width,
            length,
            x: 0.,
            y: 0.,
            angle: 0.,
            depth: 9.,
            clearance: 0.2,
        }],
    });
    let mut gf = Bin::default();
    gf.set_half_units([3, 2]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Tools.mwb");
    for mut bin in [gf, crate::hf::Case::Medium.bin()] {
        bin.tools = Some(tools.clone());
        let p = project::Project {
            bin: bin.clone(),
            jobs: vec![Job::Bin { bin, copies: 1 }],
            ..Default::default()
        };
        project::save(&path, &p).unwrap();
        let loaded = project::open(&path).unwrap();
        assert_eq!(loaded, p);
        let g = loaded.jobs[0]
            .bin()
            .unwrap()
            .render(&mut Engine::default(), &|| false)
            .unwrap();
        let Geometry::Solid(m) = g.as_ref() else {
            panic!()
        };
        let top = loaded
            .bin
            .hf
            .map_or(f64::from(loaded.bin.height) * 7. - 0.01, |h| h.height);
        assert!(m.vertices.iter().any(|v| (v[2] - top + 9.).abs() < 0.01));
    }
}

impl Pocket {
    fn validate(&self, [w, l, h]: [f64; 3]) -> Result<(), String> {
        if self.name.chars().count() > 64 || self.name.chars().any(char::is_control) {
            return Err("Use up to 64 characters on one line for the name.".into());
        }
        if !(0.1..=h).contains(&self.depth) {
            return Err(format!("Set the cut depth between 0.1 and {h:.2} mm."));
        }
        if !(0.1..=1000.).contains(&self.width)
            || !(0.1..=1000.).contains(&self.length)
            || !(0.0..=10.).contains(&self.clearance)
            || !(-360.0..=360.).contains(&self.angle)
            || !self.x.is_finite()
            || !self.y.is_finite()
        {
            return Err("Check the dimensions, position, rotation and clearance.".into());
        }
        if let Shape::Outline(points) = &self.shape {
            svg::validate(points)?;
        }
        if self.cut().points.iter().any(|[x, y]| {
            x.abs() + self.clearance > w / 2. + 1e-8 || y.abs() + self.clearance > l / 2. + 1e-8
        }) {
            return Err(
                "Move or resize the pocket to fit inside the bin, including clearance.".into(),
            );
        }
        Ok(())
    }

    fn cut(&self) -> Cut {
        let (a, b) = (self.width / 2., self.length / 2.);
        let mut points = match &self.shape {
            Shape::Rectangle => vec![[-a, -b], [a, -b], [a, b], [-a, b]],
            Shape::Outline(path) => path
                .iter()
                .map(|[x, y]| [x * self.width, y * self.length])
                .collect(),
            Shape::Capsule if a != b => {
                let radius = a.min(b);
                let offset = (a - b).abs();
                // Keep both endpoints of each semicircle for straight side walls.
                [1., -1.]
                    .into_iter()
                    .flat_map(|side| {
                        (0..=48).map(move |i| {
                            let theta = std::f64::consts::PI * (i as f64 / 48. - 0.5);
                            let (s, c) = theta.sin_cos();
                            let (x, y) = (side * (offset + radius * c), side * radius * s);
                            if a > b { [x, y] } else { [-y, x] }
                        })
                    })
                    .collect()
            }
            Shape::Ellipse | Shape::Capsule => (0..96)
                .map(|i| {
                    let (s, c) = (i as f64 * std::f64::consts::TAU / 96.).sin_cos();
                    [a * c, b * s]
                })
                .collect(),
        };
        let (sin, cos) = self.angle.to_radians().sin_cos();
        for p in &mut points {
            let [x, y] = *p;
            *p = [self.x + cos * x - sin * y, self.y + sin * x + cos * y];
        }
        Cut {
            points,
            depth: self.depth,
            clearance: self.clearance,
        }
    }
}
