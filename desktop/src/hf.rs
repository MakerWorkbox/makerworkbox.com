pub mod shape;
use crate::bin::{Bin, Finish, Label, Placement};
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Case {
    Medium,
    Legacy,
    Large,
}
impl Case {
    pub fn offers_half_depth(self) -> bool {
        matches!(self, Self::Medium | Self::Legacy)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Medium => "HF medium · New",
            Self::Legacy => "HF medium · Old",
            Self::Large => "HF large",
        }
    }
    pub fn preset(self) -> Hf {
        let (pitch_x, pitch_y, height, draft, gap) = match self {
            Self::Medium => (40.6, 55.5, 49.25, 0.40717, 0.75),
            Self::Legacy => (40.6, 55.5, 46.25, 0.43358, 0.75),
            Self::Large => (40., 55., 94., 1., 1.7),
        };
        Hf {
            case: self,
            pitch_x,
            pitch_y,
            height,
            draft,
            gap,
            gap_y: gap,
            wall: 1.2,
            floor: None,
            reinforcement: 0.8,
            slope: 45.,
            scoop: 0.,
            distribution: Distribution::One,
            snap_tenths: 10,
            tape_length: None,
            tape_width: None,
        }
    }
    pub fn bin(self) -> Bin {
        Bin {
            width: 1,
            depth: 1,
            height: 0,
            hf: Some(self.preset()),
            ..Bin::default()
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Distribution {
    One,
    Columns,
    Rows,
    Each,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Hf {
    pub case: Case,
    pub pitch_x: f64,
    pub pitch_y: f64,
    pub height: f64,
    pub draft: f64,
    pub gap: f64,
    pub gap_y: f64,
    pub wall: f64,
    /// Floor thickness in mm. Omit it to match the wall, or to use 1.2 mm with walls under 1 mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub floor: Option<f64>,
    pub reinforcement: f64,
    pub slope: f64,
    pub scoop: f64,
    pub distribution: Distribution,
    pub snap_tenths: u8,
    pub tape_length: Option<f64>,
    pub tape_width: Option<f64>,
}

impl Hf {
    fn matching_floor(self) -> f64 {
        if self.wall >= 1. { self.wall } else { 1.2 }
    }
    pub fn floor(self) -> f64 {
        self.floor.unwrap_or(self.matching_floor())
    }
    pub fn set_floor(&mut self, floor: f64) {
        self.floor = (floor != self.matching_floor()).then_some(floor);
    }
    /// Earlier versions cannot read these settings.
    pub fn needs_v23(self) -> bool {
        self.wall < 1. || self.floor.is_some()
    }

    // Match the Storehouse generator in apps/generators/src/storehouse.js.
    pub fn parameters(self, mut b: Bin) -> Result<serde_json::Value, String> {
        let f = b.finish;
        if b.height != 0
            || b.magnets
            || b.screws
            || b.scoop
            || f != (Finish {
                label: f.label,
                placement: f.placement,
                side: f.side,
                front: f.front,
                tape: f.tape,
                ..Default::default()
            })
        {
            return Err("Remove Gridfinity-only options from the HF bin.".into());
        }
        if ![b.width, b.depth, b.columns, b.rows]
            .iter()
            .all(|v| (1..=10).contains(v))
        {
            return Err("Use 1–10 cells or compartments on each axis.".into());
        }
        for (name, n, lo, hi) in [
            ("Width pitch", self.pitch_x, 36., 44.),
            ("Depth pitch", self.pitch_y, 50., 60.),
            ("Height", self.height, 20., 105.),
            ("Draft", self.draft, 0., 3.),
            ("Wall", self.wall, 0.8, 2.4),
            ("Floor", self.floor(), 1., 2.4),
            ("Shelf angle", self.slope, 45., 60.),
            ("Scoop", self.scoop, 0., 40.),
            ("Width clearance", self.gap, 0.1, 8.),
            ("Depth clearance", self.gap_y, 0.1, 8.),
            ("Rim", self.reinforcement, 0., 1.2),
        ] {
            if !(lo..=hi).contains(&n) {
                return Err(format!("{name} must be between {lo} and {hi}."));
            }
        }
        let tape_width = self.tape_width.unwrap_or(f64::from(f.tape));
        if (f.label == Label::Snap && !(5..=80).contains(&self.snap_tenths))
            || (f.label == Label::Adhesive && !(1.0..=36.).contains(&tape_width))
        {
            return Err("Check the snap width or tape size.".into());
        }
        let tangent = self.draft.to_radians().tan();
        let flare = 2. * self.height * tangent;
        // Construct the shelf on local +Y, then rotate the mesh back to the bin axes.
        let mut rim = f64::from(b.width) * self.pitch_x - self.gap;
        let mut length = b.units()[1] * self.pitch_y - self.gap_y;
        if f.label != Label::None && f.side.is_some() {
            std::mem::swap(&mut rim, &mut length);
            std::mem::swap(&mut b.columns, &mut b.rows);
        }
        let w = rim - flare - 2. * self.reinforcement;
        let d = length - flare - 2. * self.reinforcement;
        let wall = self.wall;
        let floor = self.floor();
        if b.half[1]
            && (w <= 8.
                || d <= 8.
                || (d - wall) / f64::from(b.rows) <= wall
                || (w - wall) / f64::from(b.columns) <= wall)
        {
            return Err("Reduce the wall thickness or number of compartments.".into());
        }
        let front = (d - wall) / f64::from(b.rows) - wall;
        if self.scoop != 0.
            && (self.scoop < 5. || self.scoop + 3. > front || self.scoop + floor + 3. > self.height)
        {
            return Err("Use a smaller scoop or fewer compartments across the bin.".into());
        }
        let (style, recess, drop) = match f.label {
            Label::None => ("none", 0., 0.),
            Label::Adhesive => ("adhesive", 0.5, 1.5),
            Label::Snap => ("v2", 1.5, 1.5),
        };
        let underside = drop + recess + wall;
        let dist = if f.label == Label::None {
            Distribution::One
        } else {
            self.distribution
        };
        let cols = if matches!(dist, Distribution::Each | Distribution::Columns) {
            b.columns
        } else {
            1
        };
        let rows = if matches!(dist, Distribution::Each | Distribution::Rows) {
            b.rows
        } else {
            1
        };
        let edges: Vec<_> = (0..=cols)
            .map(|i| {
                if i == 0 {
                    -rim / 2.
                } else if i == cols {
                    rim / 2.
                } else {
                    (f64::from(i) / f64::from(cols) - 0.5) * (w - wall)
                }
            })
            .collect();
        let min_span = edges
            .windows(2)
            .map(|e| e[1] - e[0])
            .fold(f64::INFINITY, f64::min);
        let margin = (0.8 + 3. * tangent).max(if cols > 1 { wall / 2. + 0.2 } else { 0. });
        let max_socket = min_span - 2. * margin;
        let full = f.placement == Placement::Fill;
        let edge = wall + self.reinforcement;
        let clear_width = min_span - 2. * (edge + 2.);
        let max_tape = ((clear_width - 0.5 + 1e-6) * 10.).floor() / 10.;
        let tape = self.tape_length.unwrap_or(30_f64.min(max_tape));
        let snap = f.label == Label::Snap;
        let pocket = if snap {
            42. * f64::from(self.snap_tenths) / 10. - 5.7
        } else if full {
            clear_width
        } else {
            tape + 0.5
        };
        if snap && (max_socket < 15.3 || pocket > max_socket) {
            return Err("Use a narrower snap label or fewer slots along this wall.".into());
        }
        if f.label == Label::Adhesive
            && (pocket < 5. || (!full && !(5.0..=max_tape).contains(&tape)))
        {
            return Err("Use shorter tape or fewer slots along this wall.".into());
        }
        let direction = match f.local_placement() {
            Placement::Left => -1.,
            Placement::Right => 1.,
            _ => 0.,
        };
        // Distribute the free space over the two ends and every gap on a
        // continuous shelf. Its usable width excludes the rim and wall draft.
        let shelf_width = w + flare * (self.height - drop) / (self.height - 0.02) - 2. * wall;
        let gap = (shelf_width - f64::from(cols) * pocket) / f64::from(cols + 1);
        if full && cols > 1 && gap <= recess * tangent {
            return Err(
                "The slots reach the outer wall. Use narrower labels or fewer slots.".into(),
            );
        }
        let centers: Vec<_> = edges
            .windows(2)
            .enumerate()
            .map(|(i, e)| {
                if full && cols > 1 {
                    return (i as f64 - f64::from(cols - 1) / 2.) * (pocket + gap);
                }
                let outside = if direction < 0. {
                    i == 0
                } else {
                    i + 1 == usize::from(cols)
                };
                let inset = if outside { edge } else { wall / 2. };
                let span = e[1] - e[0];
                e[0] + span / 2. + direction * ((span - pocket) / 2. - inset - 1.).max(0.)
            })
            .collect();
        let pocket_depth = if snap {
            11.3
        } else if f.label == Label::Adhesive {
            tape_width + 0.4
        } else {
            0.4
        };
        let setback = if snap { 4. } else { edge + 1. };
        let shelf = if f.label == Label::None {
            0.
        } else {
            setback + pocket_depth + 1. - edge
        };
        for (span, count, ledge) in [(w, b.columns, 0.), (d, b.rows, shelf)] {
            let clear = (span - wall) / f64::from(count) - wall;
            let shrink = if ledge > 0. && count == 1 {
                underside * tangent
            } else {
                0.
            };
            let opening = clear + if count == 1 { flare } else { flare / 2. } - ledge - shrink;
            if clear.min(opening) < 9. {
                return Err("Allow 9 mm of clear space in each compartment.".into());
            }
        }
        let extra = if rows == 2 {
            flare / 2. * (1. - underside / self.height)
        } else {
            0.
        };
        if rows > 1 && front - pocket_depth - 2. + extra < 9. {
            return Err(
                "Use a shared shelf, narrower tape or fewer compartments across the bin.".into(),
            );
        }
        let reach = shelf.max(if rows > 1 { pocket_depth + 2. } else { 0. });
        if shelf > 0. && reach * self.slope.to_radians().tan() + underside + floor >= self.height {
            return Err("Reduce the shelf angle or tape width.".into());
        }
        Ok(serde_json::json!({
            "w":w,"d":d,"baseBevel":if self.case==Case::Large{2.}else{0.35},
            "reinforcement":self.reinforcement,"h":self.height,"wall":wall,"floorThickness":floor,"flare":flare,"cols":b.columns,"rows":b.rows,
            "ledge":shelf,"scoop":self.scoop,"label":style,"centers":centers,"shelfWidth":if full{0.}else{pocket+2.},
            "labelCols":cols,"labelRows":rows,"slope":self.slope,"pocketWidth":pocket,"pocketDepth":pocket_depth,
            "shelfDrop":drop,"recess":recess,"setback":setback
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        project::{self, Project},
        queue::{Batch, Bed, Job},
    };
    use scad_engine::{Engine, Geometry};
    #[test]
    fn continuous_shelves_have_equal_end_and_middle_gaps() {
        for wall in [crate::bin::Wall::Back, crate::bin::Wall::Right] {
            for n in [2, 3] {
                let mut b = Case::Medium.bin();
                b.width = n;
                b.columns = n;
                b.depth = n;
                b.rows = n;
                b.finish.set_wall(wall);
                b.hf.as_mut().unwrap().distribution = Distribution::Columns;
                for label in [Label::Snap, Label::Adhesive] {
                    b.finish.label = label;
                    let h = b.hf.unwrap();
                    let p = h.parameters(b.clone()).unwrap();
                    let width = p["w"].as_f64().unwrap()
                        + p["flare"].as_f64().unwrap() * (h.height - 1.5) / (h.height - 0.02)
                        - 2. * h.wall;
                    let socket = p["pocketWidth"].as_f64().unwrap();
                    let centers = p["centers"].as_array().unwrap();
                    let gap = (width - f64::from(n) * socket) / f64::from(n + 1);
                    let mut end = -width / 2.;
                    for x in centers {
                        let x = x.as_f64().unwrap();
                        assert!((x - socket / 2. - end - gap).abs() < 1e-6);
                        end = x + socket / 2.;
                    }
                    assert!((width / 2. - end - gap).abs() < 1e-6);
                }
            }
        }
    }

    #[test]
    fn dividers_are_flush_on_both_axes_and_leave_the_outer_rim_intact() {
        let mut b = Case::Medium.bin();
        b.width = 2;
        b.depth = 2;
        b.columns = 2;
        b.rows = 2;
        b.finish.placement = Placement::Fill;
        let mut engine = Engine::default();
        for (side, distribution, placement) in [
            (crate::bin::Wall::Back, Distribution::Each, Placement::Fill),
            (crate::bin::Wall::Front, Distribution::Rows, Placement::Fill),
            (
                crate::bin::Wall::Right,
                Distribution::Columns,
                Placement::Fill,
            ),
            (
                crate::bin::Wall::Left,
                Distribution::Columns,
                Placement::Center,
            ),
        ] {
            b.finish.set_wall(side);
            b.finish.placement = placement;
            b.hf.as_mut().unwrap().distribution = distribution;
            for label in [Label::Adhesive, Label::Snap, Label::None] {
                b.finish.label = label;
                let geometry = b.render(&mut engine, &|| false).unwrap();
                let Geometry::Solid(mesh) = geometry.as_ref() else {
                    panic!()
                };
                // Intersect a vertical ray with the printable triangles on the divider.
                let top = |x: f64, y: f64| {
                    mesh.triangles
                        .iter()
                        .filter_map(|t| {
                            let [a, b, c] = t.map(|v| mesh.vertices[v as usize]);
                            let cross = |p: [f64; 3], q: [f64; 3]| {
                                (p[0] - x) * (q[1] - y) - (q[0] - x) * (p[1] - y)
                            };
                            let (u, v, w) = (cross(b, c), cross(c, a), cross(a, b));
                            let area = u + v + w;
                            (area.abs() > 1e-9 && [u, v, w].iter().all(|n| n / area >= -1e-8))
                                .then(|| (u * a[2] + v * b[2] + w * c[2]) / area)
                        })
                        .fold(f64::NEG_INFINITY, f64::max)
                };
                let h = b.hf.unwrap().height;
                let level = if label == Label::None { h } else { h - 1.5 };
                for (x, y) in [(0., 0.), (0., 24.), (18., 0.), (-18., 0.), (0., -24.)] {
                    assert!(
                        (top(x, y) - level).abs() < 0.001,
                        "{side:?} {label:?} at {x},{y}: {}",
                        top(x, y)
                    );
                }
                for (x, y) in [(0., -6.), (0., 48.), (35., 0.), (-35., 0.)] {
                    assert!(
                        (level - 1.501..=level + 0.001).contains(&top(x, y)),
                        "{side:?} {label:?} at {x},{y}: {}",
                        top(x, y)
                    );
                }
                assert!((top(39.5, 0.) - h).abs() < 0.001);
                assert!((top(0., 54.5) - h).abs() < 0.001);
            }
        }
    }

    #[test]
    fn storehouse_geometry_matches_website() {
        let mut engine = Engine::default();
        for (case, expected, centers) in [
            (Case::Legacy, [80.45, 110.25, 46.25], [-19.75, 20.1125]),
            (Case::Medium, [80.45, 110.25, 49.25], [-19.75, 20.1125]),
            (Case::Large, [78.3, 108.3, 94.], [-19.575, 19.575]),
        ] {
            let mut b = case.bin();
            b.width = 2;
            b.depth = 2;
            b.columns = 2;
            b.rows = 2;
            b.hf.as_mut().unwrap().distribution = Distribution::Each;
            b.finish.placement = Placement::Right;
            for label in [Label::None, Label::Snap, Label::Adhesive] {
                b.finish.label = label;
                let p = b.hf.unwrap().parameters(b.clone()).unwrap();
                let ledge = match label {
                    Label::None => 0.,
                    Label::Snap => 14.3,
                    Label::Adhesive => 11.4,
                };
                assert!((p["ledge"].as_f64().unwrap() - ledge).abs() < 1e-6);
                if label == Label::Snap {
                    for (i, value) in centers.iter().enumerate() {
                        assert!((p["centers"][i].as_f64().unwrap() - value).abs() < 1e-6);
                    }
                }
                let geometry = b.render(&mut engine, &|| false).unwrap();
                let Geometry::Solid(mesh) = geometry.as_ref() else {
                    panic!()
                };
                for (v, want) in mesh.bounds().unwrap().size().into_iter().zip(expected) {
                    assert!((v - want).abs() < 0.001, "{case:?} {label:?} {v} != {want}");
                }
            }
        }
    }
    // Cast a vertical ray through one compartment and a horizontal one through the divider.
    fn sections(mesh: &scad_engine::Mesh, axis: usize, at: [f64; 2]) -> Vec<f64> {
        let [i, j] = [(axis + 1) % 3, (axis + 2) % 3];
        let mut hits: Vec<f64> = mesh
            .triangles
            .iter()
            .filter_map(|t| {
                let [a, b, c] = t.map(|v| mesh.vertices[v as usize]);
                let cross = |p: [f64; 3], q: [f64; 3]| {
                    (p[i] - at[0]) * (q[j] - at[1]) - (q[i] - at[0]) * (p[j] - at[1])
                };
                let (u, v, w) = (cross(b, c), cross(c, a), cross(a, b));
                let area = u + v + w;
                (area.abs() > 1e-9 && [u, v, w].iter().all(|n| n / area >= -1e-8))
                    .then(|| (u * a[axis] + v * b[axis] + w * c[axis]) / area)
            })
            .collect();
        hits.sort_by(f64::total_cmp);
        hits.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        hits
    }

    #[test]
    fn wall_and_floor_are_independent_in_the_printed_mesh() {
        let mut engine = Engine::default();
        for (wall, floor, expected) in [
            (0.8, None, 1.2),
            (1.2, None, 1.2),
            (1.6, None, 1.6),
            (0.8, Some(2.), 2.),
            (1.6, Some(1.2), 1.2),
        ] {
            for case in [Case::Medium, Case::Legacy, Case::Large] {
                let mut b = case.bin();
                b.width = 2;
                b.columns = 2;
                b.finish.label = Label::None;
                let h = b.hf.as_mut().unwrap();
                h.wall = wall;
                h.floor = floor;
                let geometry = b.render(&mut engine, &|| false).unwrap();
                let Geometry::Solid(mesh) = geometry.as_ref() else {
                    panic!()
                };
                let up = sections(mesh, 2, [15.3, 0.7]);
                assert!(
                    (up[1] - expected).abs() < 0.001,
                    "{case:?} {wall} {floor:?} {up:?}"
                );
                let across = sections(mesh, 0, [0.7, 20.3]);
                let half = across.iter().copied().find(|x| *x > 0.).unwrap();
                assert!(
                    (half - wall / 2.).abs() < 0.001,
                    "{case:?} {wall} {across:?}"
                );
            }
        }
    }

    #[test]
    fn thin_walls_need_a_floor_they_can_print_and_a_new_project_version() {
        let save = |b: Bin| {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("Walls.mwb");
            let p = Project {
                bin: b,
                ..Default::default()
            };
            project::save(&path, &p).unwrap();
            assert_eq!(project::open(&path).unwrap(), p);
            let v: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            (v["version"].as_u64().unwrap(), v["bin"]["hf"].clone())
        };
        let mut b = Case::Medium.bin();
        b.hf.as_mut().unwrap().wall = 1.6;
        let (version, hf) = save(b.clone());
        assert!(version < 23 && hf.get("floor").is_none());
        b.hf.as_mut().unwrap().set_floor(1.2);
        let (version, hf) = save(b.clone());
        assert_eq!((version, hf["floor"].as_f64()), (23, Some(1.2)));
        b.hf.as_mut().unwrap().wall = 0.8;
        b.hf.as_mut().unwrap().set_floor(1.2);
        assert_eq!(b.hf.unwrap().floor, None);
        assert_eq!(save(b.clone()).0, 23);
        b.hf.as_mut().unwrap().wall = 0.79;
        assert!(b.validate().is_err());
        b.hf.as_mut().unwrap().wall = 0.8;
        b.hf.as_mut().unwrap().floor = Some(0.8);
        assert!(b.validate().is_err());
    }

    #[test]
    fn thin_walls_leave_room_that_standard_walls_do_not() {
        // A half-depth bin with a back snap label just clears the 9 mm limit.
        let mut b = Case::Medium.bin();
        b.set_half_units([2, 1]);
        b.finish.label = Label::Snap;
        assert!(b.validate().unwrap_err().contains("9 mm"));
        b.hf.as_mut().unwrap().wall = 0.8;
        b.validate().unwrap();
    }

    #[test]
    fn reject_invalid_hf_settings() {
        let mut narrow = Case::Medium.bin();
        narrow.width = 2;
        narrow.columns = 2;
        narrow.finish.label = Label::Snap;
        let h = narrow.hf.as_mut().unwrap();
        h.pitch_x = 38.5;
        h.distribution = Distribution::Columns;
        assert!(narrow.validate().unwrap_err().contains("outer wall"));
        let mut b = Case::Medium.bin();
        b.columns = 2;
        b.finish.label = Label::Snap;
        b.hf.as_mut().unwrap().distribution = Distribution::Columns;
        assert!(b.validate().is_err());
        b.hf.as_mut().unwrap().distribution = Distribution::One;
        assert!(b.validate().is_ok());
        b.rows = 2;
        b.hf.as_mut().unwrap().scoop = 40.;
        assert!(b.validate().is_err());
        b.hf.as_mut().unwrap().draft = f64::NAN;
        assert!(b.validate().is_err());
    }
    #[test]
    fn fractional_tape_and_inactive_options() {
        let mut b = Case::Medium.bin();
        b.finish.tape = 0;
        let mut h = b.hf.unwrap();
        h.snap_tenths = 0;
        h.tape_length = Some(0.);
        assert!(h.parameters(b.clone()).is_ok());
        b.finish.label = Label::Adhesive;
        assert!(h.parameters(b.clone()).is_err());
        h.tape_width = Some(12.5);
        assert_eq!(h.parameters(b.clone()).unwrap()["pocketDepth"], 12.9);
        b.finish.placement = Placement::Right;
        assert!(h.parameters(b.clone()).is_err());
    }
    #[test]
    fn mixed_queue_round_trip() {
        let p = Project {
            bin: Case::Large.bin(),
            jobs: vec![
                Job::Bin {
                    bin: Case::Medium.bin(),
                    copies: 2,
                },
                Job::Bin {
                    bin: Bin::web_preset(),
                    copies: 1,
                },
            ],
            ..Default::default()
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Mixed.mwb");
        project::save(&path, &p).unwrap();
        let restored = project::open(&path).unwrap();
        assert_eq!(p, restored);
        let batch = Batch::build(
            &mut Engine::default(),
            restored.jobs.clone(),
            Bed::new(None),
            &|| false,
        )
        .unwrap();
        assert_eq!(batch.count(), 1);
        batch
            .export(&restored, &dir.path().join("Mixed.3mf"), None)
            .unwrap();
    }
}
