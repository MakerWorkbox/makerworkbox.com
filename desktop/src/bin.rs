use rmcp::schemars::{self, JsonSchema};
use scad_engine::{Engine, Geometry, Job, MemoryFiles};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[test]
fn gridfinity_chamfer_profile_matches_on_all_four_sides() {
    let mut engine = Engine::default();
    for span in [[4, 6], [3, 4], [1, 2], [2, 1], [1, 1]] {
        let mut bin = Bin::default();
        bin.set_half_units(span);
        let geometry = bin.render(&mut engine, &|| false).unwrap();
        let Geometry::Solid(mesh) = geometry.as_ref() else {
            panic!()
        };
        for (axis, units) in bin.units().into_iter().enumerate() {
            for sign in [-1., 1.] {
                for (z, inset) in [(0., 3.2), (0.8, 2.4), (2.6, 2.4), (4.75, 0.25)] {
                    let extent = mesh
                        .vertices
                        .iter()
                        .filter(|p| (p[2] - z).abs() < 1e-5)
                        .map(|p| p[axis] * sign)
                        .fold(f64::NEG_INFINITY, f64::max);
                    assert!(
                        (extent - (units * 21. - inset)).abs() < 1e-4,
                        "{span:?} axis {axis} sign {sign} z {z}: {extent}"
                    );
                }
            }
        }
        let mut bevels = 0;
        for t in &mesh.triangles {
            let [a, b, c] = t.map(|v| mesh.vertices[v as usize]);
            if ![a, b, c]
                .iter()
                .all(|p| (2.59999..=5.00001).contains(&p[2]))
            {
                continue;
            }
            let [u, v] = [b, c].map(|p| [0, 1, 2].map(|i| p[i] - a[i]));
            let nx = u[1] * v[2] - u[2] * v[1];
            let ny = u[2] * v[0] - u[0] * v[2];
            let nz = (u[0] * v[1] - u[1] * v[0]).abs();
            let horizontal = nx.hypot(ny);
            if horizontal.min(nz) < 1e-8 {
                continue;
            }
            assert!(
                (nz / horizontal - 1.).abs() < 0.002,
                "{span:?} {a:?} {b:?} {c:?}"
            );
            bevels += 1;
        }
        assert!(bevels > 0);
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Lip {
    #[default]
    Standard,
    Reduced,
    Minimum,
    None,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Label {
    #[default]
    None,
    Snap,
    Adhesive,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Placement {
    Left,
    Center,
    Right,
    #[default]
    Fill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Finish {
    pub lip: Lip,
    pub label: Label,
    pub placement: Placement,
    pub front: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<Side>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub per_slot: bool,
    pub units: u8,
    pub tape: u8,
    pub notches: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Side {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wall {
    Back,
    Front,
    Left,
    Right,
}

impl Placement {
    fn reversed(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
            v => v,
        }
    }
}
impl Finish {
    pub fn local_placement(self) -> Placement {
        if matches!(self.wall(), Wall::Front | Wall::Right) {
            self.placement.reversed()
        } else {
            self.placement
        }
    }
    pub fn wall(self) -> Wall {
        match self.side {
            Some(Side::Left) => Wall::Left,
            Some(Side::Right) => Wall::Right,
            None if self.front => Wall::Front,
            None => Wall::Back,
        }
    }
    pub fn set_wall(&mut self, wall: Wall) {
        self.front = wall == Wall::Front;
        self.side = match wall {
            Wall::Left => Some(Side::Left),
            Wall::Right => Some(Side::Right),
            _ => None,
        };
    }
    pub fn axis(self) -> usize {
        usize::from(self.side.is_some())
    }
    pub fn slots(self, columns: u8, rows: u8) -> u8 {
        if self.label == Label::Snap && self.per_slot {
            [columns, rows][self.axis()]
        } else {
            1
        }
    }
}

impl Default for Finish {
    fn default() -> Self {
        Self {
            lip: Lip::Standard,
            label: Label::None,
            placement: Placement::Fill,
            front: false,
            side: None,
            per_slot: false,
            units: 1,
            tape: 9,
            notches: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Bin {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<u64>,
    /// Each set bit subtracts half a cell from the corresponding whole-cell envelope.
    #[serde(default, skip_serializing_if = "whole")]
    pub half: [bool; 2],
    /// A whole-size bin placed across a grid line also needs 21 mm feet.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub half_pitch: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<Arc<crate::tools::Tools>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hf: Option<crate::hf::Hf>,
    pub width: u8,
    pub depth: u8,
    pub height: u8,
    pub columns: u8,
    pub rows: u8,
    pub magnets: bool,
    pub screws: bool,
    pub scoop: bool,
    #[serde(default)]
    pub finish: Finish,
}

impl Default for Bin {
    fn default() -> Self {
        Self {
            half: [false; 2],
            half_pitch: false,
            shape: None,
            tools: None,
            hf: None,
            width: 2,
            depth: 3,
            height: 4,
            columns: 1,
            rows: 1,
            magnets: false,
            screws: false,
            scoop: false,
            finish: Finish::default(),
        }
    }
}

fn whole(h: &[bool; 2]) -> bool {
    *h == [false; 2]
}
impl Bin {
    pub fn needs_v18(&self) -> bool {
        self.finish.side.is_some()
            || self.finish.per_slot
            || (self.hf.is_some() && self.finish.front)
    }
    pub fn needs_v17(&self) -> bool {
        self.tools.is_some() || self.half_pitch || !whole(&self.half)
    }
    pub fn half_units(&self) -> [u8; 2] {
        [0, 1].map(|i| {
            [self.width, self.depth][i]
                .saturating_mul(2)
                .saturating_sub(self.half[i] as u8)
        })
    }
    pub fn units(&self) -> [f64; 2] {
        self.half_units().map(|v| f64::from(v) / 2.)
    }
    pub fn set_half_units(&mut self, span: [u8; 2]) {
        [self.width, self.depth] = span.map(|n| n.div_ceil(2));
        self.half = span.map(|n| n % 2 == 1);
    }
    pub fn rotate(&mut self) {
        std::mem::swap(&mut self.width, &mut self.depth);
        self.half.swap(0, 1);
        std::mem::swap(&mut self.columns, &mut self.rows);
        if self.hf.is_none() && self.finish.label != Label::None {
            if self.finish.side.is_none() {
                self.finish.placement = self.finish.placement.reversed();
            }
            self.finish.set_wall(match self.finish.wall() {
                Wall::Back => Wall::Right,
                Wall::Right => Wall::Front,
                Wall::Front => Wall::Left,
                Wall::Left => Wall::Back,
            });
        }
        if self.hf.is_none()
            && let Some(tools) = &mut self.tools
        {
            for pocket in &mut Arc::make_mut(tools).pockets {
                (pocket.x, pocket.y) = (pocket.y, -pocket.x);
                pocket.angle = (pocket.angle - 90.) % 360.;
            }
        }
    }
    pub fn tool_space(&self) -> [f64; 3] {
        if let Some(h) = self.hf {
            let inset =
                2. * (h.height * h.draft.to_radians().tan() + h.reinforcement + h.wall.max(2.5));
            [
                f64::from(self.width) * h.pitch_x - h.gap - inset,
                self.units()[1] * h.pitch_y - h.gap_y - inset,
                h.height - h.floor() - 0.5,
            ]
        } else {
            let [w, d] = self.units();
            [w * 42. - 8., d * 42. - 8., f64::from(self.height) * 7. - 7.]
        }
    }
    fn tool_source(&self, source: &str) -> Result<String, String> {
        let Some(tools) = &self.tools else {
            return Ok(source.to_owned());
        };
        let (defs, body, top) = if let Some(h) = self.hf {
            (source, "outer();", h.height)
        } else {
            let i = source
                .rfind("\nset_environment(")
                .ok_or("Missing Gridfinity entry point.")?;
            (
                &source[..i],
                &source[i..],
                f64::from(self.height) * 7. - 0.01,
            )
        };
        let mut code = format!("{defs}\ndifference(){{\n{body}\n");
        for cut in tools.cuts() {
            let points = serde_json::to_string(&cut.points).map_err(|e| e.to_string())?;
            let offset = if cut.clearance > 0. {
                format!("offset(r={},$fn=32)", cut.clearance)
            } else {
                String::new()
            };
            code.push_str(&format!("translate([0,0,{}]) linear_extrude(height={}) {offset} polygon(points={points});\n",top-cut.depth,cut.depth+6.));
        }
        code.push_str("}\n");
        Ok(code)
    }

    pub fn web_preset() -> Self {
        Self {
            depth: 1,
            finish: Finish {
                lip: Lip::Reduced,
                label: Label::Snap,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    pub fn size_label(&self) -> String {
        if let Some(mask) = self.shape {
            return format!("HF · {} cells", mask.count_ones());
        }
        if let Some(h) = self.hf {
            format!("{} × {} · {} mm", self.width, self.units()[1], h.height)
        } else {
            format!(
                "{} × {} × {} U",
                self.units()[0],
                self.units()[1],
                self.height
            )
        }
    }
    pub fn export_name(&self) -> String {
        if let Some(mask) = self.shape {
            return format!("HF {} cells-{mask:x}", mask.count_ones());
        }
        if let Some(h) = self.hf {
            format!("HF {}x{}x{}mm", self.width, self.units()[1], h.height)
        } else {
            format!("{}x{}x{}U", self.units()[0], self.units()[1], self.height)
        }
    }
    pub fn validate(&self) -> Result<Self, String> {
        if let Some(mask) = self.shape {
            crate::hf::shape::validate(self, mask)?;
            return Ok(self.clone());
        }
        if let Some(t) = &self.tools {
            if self.columns != 1
                || self.rows != 1
                || self.finish.label != Label::None
                || self.scoop
                || self.hf.is_some_and(|h| h.scoop != 0.)
            {
                return Err("Solid bins cannot have dividers, shelves or scoops.".into());
            }
            if self.tool_space()[2] < 0.5 {
                return Err("Increase the bin height to at least 2 U.".into());
            }
            t.validate(self.tool_space())?;
        }
        if self.hf.is_some() && (self.half_pitch || self.half[0]) {
            return Err("HF bins can split only the long edge (depth).".into());
        }
        if self.finish.front && self.finish.side.is_some() {
            return Err("Choose one label wall.".into());
        }
        let along = self.finish.axis();
        let slots = self.finish.slots(self.columns, self.rows);
        if self.hf.is_none()
            && self.finish.label != Label::None
            && (self.finish.label == Label::Snap || self.finish.placement != Placement::Fill)
            && f64::from(self.finish.units) * f64::from(slots) > self.units()[along]
        {
            return Err("Use a narrower label or fewer slots along this wall.".into());
        }

        if let Some(h) = self.hf {
            h.parameters(self.clone())?;
            return Ok(self.clone());
        }
        if !(1..=7).contains(&self.width)
            || !(1..=7).contains(&self.depth)
            || !(1..=20).contains(&self.height)
        {
            return Err("Choose 1–7 cells per side and a height of 1–20 U.".into());
        }
        if !(1..=self.width).contains(&self.columns) || !(1..=self.depth).contains(&self.rows) {
            return Err("The divider count exceeds the grid size.".into());
        }
        let f = self.finish;
        if !(1..=[self.width, self.depth][along]).contains(&f.units) || !(1..=36).contains(&f.tape)
        {
            return Err("Check the label width and tape size.".into());
        }
        if f.label != Label::None && self.height < 3 {
            return Err("Labels need a height of at least 3 U.".into());
        }
        if f.label == Label::Adhesive
            && (f.tape + 10 > self.height * 7
                || u16::from(f.tape + 14) * u16::from([self.rows, self.columns][along])
                    > u16::from(self.half_units()[1 - along]) * 21)
        {
            return Err("Use narrower tape or increase the compartment size.".into());
        }
        Ok(self.clone())
    }

    // Keep this subset in sync with apps/generators/src/model.js.
    fn overrides(&self) -> Vec<(String, String)> {
        let f = self.finish;
        let lip = match f.lip {
            Lip::Standard => "normal",
            Lip::Reduced => "reduced",
            Lip::Minimum => "minimum",
            Lip::None => "none",
        };
        let style = match f.label {
            Label::Snap => "cullenect",
            Label::Adhesive => "gflabel",
            Label::None => "disabled",
        };
        let position = match f.local_placement() {
            Placement::Center | Placement::Fill => "center",
            Placement::Left => "left",
            Placement::Right => "right",
        };
        let fill = f.placement == Placement::Fill;
        let adhesive = f.label == Label::Adhesive;
        let radius = if adhesive {
            0.4
        } else {
            match position {
                "left" => 0.6,
                "right" => 0.2,
                _ => 0.4,
            }
        };
        let width = if fill {
            self.units()[f.axis()]
        } else {
            f64::from(f.units)
        } * 42.;
        let relief = if adhesive {
            [width - 8., f64::from(f.tape) + 0.4, 0.51, 0.5]
        } else {
            [42. * f64::from(f.units) - 5.7, 11.3, 0., 0.6]
        };
        let walls = match f.wall() {
            Wall::Front => [1, 0, 0, 0],
            Wall::Back => [0, 1, 0, 0],
            Wall::Left => [0, 0, 1, 0],
            Wall::Right => [0, 0, 0, 1],
        };
        let repeat = f.slots(self.columns, self.rows) > 1;
        // A zero width disables chamber splitting. Request the full wall and
        // let the generator clip each shelf to its own chamber.
        let shelf_units = if fill && repeat {
            [self.width, self.depth][f.axis()]
        } else if fill {
            0
        } else {
            f.units
        };
        let position = if repeat {
            format!("{position}chamber")
        } else {
            position.to_owned()
        };
        let defs = serde_json::json!({
            "sub_pitch":if !self.half_pitch && whole(&self.half){1}else{2},"filled_in":if self.tools.is_some(){"enabled"}else{"disabled"},
            "width":[self.units()[0],0],"depth":[self.units()[1],0],"height":[self.height,0],"fn":64,
            "vertical_chambers":self.columns,"horizontal_chambers":self.rows,
            "enable_magnets":self.magnets,"enable_screws":self.screws,"lip_style":lip,
            "lip_side_relief_trigger":[1,1],"lip_top_relief_height":-1,"lip_top_relief_width":-1,
            "lip_top_notches":f.notches && f.lip!=Lip::None,"lip_clip_position":"disabled","fingerslide":if self.scoop {"rounded"} else {"none"},
            "fingerslide_walls":if f.front && f.label!=Label::None{[0,1,0,0]}else{[1,0,0,0]},"label_style":style,"label_position":position,
            "label_size":[shelf_units,if adhesive{f.tape+4}else{14},0,radius],"label_relief":relief,
            "label_walls":walls,"text_size":5
        });
        defs.as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.to_string()))
            .collect()
    }

    pub fn render(
        &self,
        engine: &mut Engine,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<Arc<Geometry>, String> {
        self.validate()?;
        let mut files = MemoryFiles::default();
        let (source, mut overrides) = if let Some(h) = self.hf {
            let parameters = h.parameters(self.clone())?;
            let mut defs: Vec<(String, String)> = parameters
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.clone(), v.to_string()))
                .collect();
            if self.tools.is_some() {
                defs.push(("solidBody".into(), "true".into()));
            }
            (
                include_bytes!("../../apps/generators/src/storehouse.scad").as_slice(),
                defs,
            )
        } else {
            (
                include_bytes!("../../apps/generators/vendor/bin.scad").as_slice(),
                self.overrides(),
            )
        };
        let code = if let Some(mask) = self.shape {
            overrides.clear();
            crate::hf::shape::source(self.hf.unwrap().case, mask).into_bytes()
        } else if self.tools.is_some() {
            self.tool_source(std::str::from_utf8(source).map_err(|e| e.to_string())?)?
                .into_bytes()
        } else {
            source.to_vec()
        };
        files.insert("bin.scad", code);
        let result = engine.render(&Job {
            path: "bin.scad",
            files: &files,
            overrides: &overrides,
            options: Default::default(),
            cancelled,
        });
        if result.aborted || result.has_errors() {
            return Err(result
                .log()
                .last()
                .map(|line| line.text)
                .unwrap_or_else(|| "The bin could not be built.".into()));
        }
        let mut geometry = result
            .rendered
            .geometry
            .ok_or("The model did not produce a solid.")?;
        // The generator colors its construction steps. The bin viewer uses one material.
        let Geometry::Solid(mesh) = Arc::make_mut(&mut geometry) else {
            return Err("Expected a solid bin.".into());
        };
        if self.hf.is_some() && self.finish.label != Label::None {
            for v in &mut mesh.vertices {
                [v[0], v[1]] = match self.finish.wall() {
                    Wall::Back => [v[0], v[1]],
                    Wall::Front => [-v[0], -v[1]],
                    Wall::Left => [-v[1], v[0]],
                    Wall::Right => [v[1], -v[0]],
                };
            }
        }
        mesh.paint(scad_engine::Color::NONE);
        Ok(geometry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wall_slots() {
        let mut e = Engine::default();
        for hf in [false, true] {
            for wall in [Wall::Back, Wall::Front, Wall::Left, Wall::Right] {
                let mut b = if hf {
                    crate::hf::Case::Medium.bin()
                } else {
                    Bin::web_preset()
                };
                b.width = 2;
                b.depth = 3;
                b.columns = 2;
                b.rows = 3;
                b.finish.label = Label::Snap;
                b.finish.set_wall(wall);
                if let Some(h) = b.hf.as_mut() {
                    h.snap_tenths = 7;
                    h.distribution = crate::hf::Distribution::Columns;
                } else {
                    b.finish.per_slot = true;
                }
                let geometry = b.render(&mut e, &|| false).unwrap();
                let Geometry::Solid(m) = geometry.as_ref() else {
                    panic!()
                };
                let size = m.bounds().unwrap().size();
                let axis = b.finish.axis();
                let n = [2, 3][axis];
                let sockets = crate::labels::installed::slots(m, &b);
                assert_eq!(sockets.len(), n as usize, "{hf} {wall:?} {sockets:?}");
                for [x, y, z] in sockets {
                    assert!((top(m, x, y) - z).abs() < 0.01);
                }
                let depths = (0..n)
                    .map(|i| {
                        let x = if hf {
                            let usable = size[axis] - 4. - 1.48 * 0.7 / (49.25 - 0.02);
                            let pitch = (usable + 23.7) / f64::from(n + 1);
                            (f64::from(i) - f64::from(n - 1) / 2.) * pitch
                        } else {
                            size[axis] * ((f64::from(i) + 0.5) / f64::from(n) - 0.5)
                        };
                        let y = size[1 - axis] * 0.5 - 9.;
                        let sample = |u| match wall {
                            Wall::Back => top(m, u, y),
                            Wall::Front => top(m, u, -y),
                            Wall::Left => top(m, -y, u),
                            Wall::Right => top(m, y, u),
                        };
                        [sample(x), sample(x + if hf { 15. } else { 20.5 })]
                    })
                    .collect::<Vec<_>>();
                let expected = if hf {
                    [80.45, 165.75, 49.25]
                } else {
                    [83.5, 125.5, 31.74]
                };
                assert!(
                    size.into_iter()
                        .zip(expected)
                        .all(|(a, b)| (a - b).abs() < 0.001)
                );
                for &[floor, edge] in &depths {
                    assert!(
                        (floor - if hf { 46.25 } else { 25.71 }).abs() < 0.01 && edge > floor + 1.,
                        "{hf} {wall:?} {depths:?}"
                    );
                }
            }
        }
    }
    fn top(m: &scad_engine::Mesh, x: f64, y: f64) -> f64 {
        m.triangles
            .iter()
            .filter_map(|t| {
                let [a, b, c] = t.map(|v| m.vertices[v as usize]);
                let cross =
                    |p: [f64; 3], q: [f64; 3]| (p[0] - x) * (q[1] - y) - (q[0] - x) * (p[1] - y);
                let (u, v, w) = (cross(b, c), cross(c, a), cross(a, b));
                let area = u + v + w;
                (area.abs() > 1e-9 && [u, v, w].iter().all(|n| n / area >= -1e-8))
                    .then(|| (u * a[2] + v * b[2] + w * c[2]) / area)
            })
            .fold(f64::NEG_INFINITY, f64::max)
    }

    #[test]
    fn fractional_feet() {
        let mut e = Engine::default();
        for span in [[1, 1], [1, 4], [3, 2], [2, 3], [3, 3]] {
            let mut bin = Bin::default();
            bin.set_half_units(span);
            let geo = bin.render(&mut e, &|| false).unwrap();
            let Geometry::Solid(m) = geo.as_ref() else {
                panic!()
            };
            let bounds = m.bounds().unwrap();
            let mut pads = std::collections::BTreeSet::new();
            for v in m.vertices.iter().filter(|p| p[2].abs() < 0.001) {
                pads.insert([0, 1].map(|i| ((v[i] - bounds.min[i]) / 21.).floor() as i32));
            }
            assert_eq!(
                pads.len(),
                usize::from(span[0] * span[1]),
                "{span:?}: {bounds:?} {pads:?}"
            );
            for i in 0..2 {
                assert!(
                    (bounds.size()[i] - f64::from(span[i]) * 21. + 0.5).abs() < 0.01,
                    "{span:?}: {bounds:?}"
                );
                for k in 1..span[i] {
                    assert!(
                        m.vertices.iter().any(|v| v[2].abs() < 0.001
                            && (v[i] - bounds.min[i] - f64::from(k) * 21. + 0.25).abs() < 4.),
                        "missing internal foot boundary {i} {k}"
                    );
                }
            }
        }
    }

    #[test]
    fn tool_depths() {
        use crate::tools::{Pocket, Shape, Tools};
        let mut e = Engine::default();
        for mut bin in [Bin::default(), crate::hf::Case::Medium.bin()] {
            bin.width = 2;
            bin.depth = 2;
            let p = Pocket {
                name: "driver".into(),
                shape: Shape::Rectangle,
                width: 15.,
                length: 28.,
                x: -14.,
                y: 0.,
                angle: 0.,
                depth: 6.,
                clearance: 0.25,
            };
            bin.tools = Some(Arc::new(Tools {
                pockets: vec![
                    p.clone(),
                    Pocket {
                        x: 14.,
                        depth: 13.,
                        shape: Shape::Capsule,
                        ..p
                    },
                ],
            }));
            let geo = bin.render(&mut e, &|| false).unwrap();
            let Geometry::Solid(m) = geo.as_ref() else {
                panic!()
            };
            let z = top(m, 0., 0.);
            let a = top(m, -14., 0.);
            let b = top(m, 14., 0.);
            assert!(
                (z - a - 6.).abs() < 0.03 && (z - b - 13.).abs() < 0.03,
                "{:?}: {z} {a} {b}",
                bin.hf
            );
            assert!(scad_engine::write_mesh(m, scad_engine::Format::StlBinary).is_some());
            if bin.hf.is_none() {
                bin.rotate();
                let g = bin.render(&mut e, &|| false).unwrap();
                let Geometry::Solid(rotated) = g.as_ref() else {
                    panic!()
                };
                assert!((top(rotated, 0., 14.) - a).abs() < 0.01);
                assert!((top(rotated, 0., -14.) - b).abs() < 0.01);
            }
        }
    }

    #[test]
    fn reject_invalid_dimensions() {
        for bin in [
            Bin {
                width: 0,
                ..Default::default()
            },
            Bin {
                columns: 3,
                ..Default::default()
            },
            Bin {
                rows: 4,
                ..Default::default()
            },
            Bin {
                height: 21,
                ..Default::default()
            },
        ] {
            assert!(bin.validate().is_err());
        }
    }

    #[test]
    fn website_snap_label_matches_reference() {
        let geometry = Bin::web_preset()
            .render(&mut Engine::default(), &|| false)
            .unwrap();
        let Geometry::Solid(mesh) = &*geometry else {
            panic!("Expected solid")
        };
        let size = mesh.bounds().unwrap().size();
        assert!(
            (size[0] - 83.5).abs() < 0.01
                && (size[1] - 41.5).abs() < 0.01
                && (size[2] - 31.74).abs() < 0.01
        );
        assert_eq!(mesh.triangles.len(), 4928);
        assert!(mesh.colors.iter().all(|c| *c == scad_engine::Color::NONE));
    }

    #[test]
    fn front_label_mirrors_placement_and_rejects_bad_fit() {
        let mut bin = Bin::web_preset();
        bin.finish.placement = Placement::Left;
        bin.rotate();
        assert_eq!(
            (bin.finish.wall(), bin.finish.placement),
            (Wall::Right, Placement::Right)
        );
        for _ in 0..3 {
            bin.rotate();
        }
        assert_eq!(
            (bin.finish.wall(), bin.finish.placement),
            (Wall::Back, Placement::Left)
        );
        bin.finish.front = true;
        bin.finish.placement = Placement::Left;
        let defs: std::collections::HashMap<_, _> = bin.overrides().into_iter().collect();
        assert_eq!(defs["label_position"], r#""right""#);
        assert_eq!(defs["label_walls"], "[1,0,0,0]");
        bin.finish.label = Label::Adhesive;
        bin.finish.tape = 36;
        assert!(bin.validate().is_err());
        bin.finish.tape = 9;
        assert!(bin.validate().is_ok());
        bin.height = 2;
        assert!(bin.validate().is_err());
    }

    #[test]
    fn gridfinity_fixture() {
        let geometry = Bin::default()
            .render(&mut Engine::default(), &|| false)
            .unwrap();
        let Geometry::Solid(mesh) = &*geometry else {
            panic!("Expected solid")
        };
        let size = mesh.bounds().unwrap().size();
        eprintln!("Bin size {size:?}, {} triangles", mesh.triangles.len());
        assert!((size[0] - 83.5).abs() < 0.01 && (size[1] - 125.5).abs() < 0.01);
        assert!(mesh.triangles.len() > 100);
    }
}
