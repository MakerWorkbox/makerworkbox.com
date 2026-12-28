//! GridClick solid borders and staggered puzzle joints, in millimeters.
use crate::printer::Printer;
use manifold3d::{CrossSection as Section, JoinType, Manifold, MeshGL};
use scad_engine::{Color, Geometry, Mesh};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Baseplate {
    pub size: [f64; 2],
    pub alignment: [f64; 2],
    /// Solid 21 mm borders, ordered back, right, front, left.
    #[serde(default, skip_serializing_if = "crate::layout::no_edges")]
    pub half_edges: [bool; 4],
    pub joints: bool,
    pub chamfer: f64,
    pub radius: f64,
    pub separate: bool,
}

impl Default for Baseplate {
    fn default() -> Self {
        Self {
            size: [575.5, 364.5],
            alignment: [0.5, 0.],
            half_edges: [false; 4],
            joints: true,
            chamfer: 0.3,
            radius: 4.,
            separate: false,
        }
    }
}

pub fn default_printer() -> Printer {
    default_profile().clone()
}
pub fn default_profile() -> &'static Printer {
    crate::printer::MODELS
        .iter()
        .find(|p| p.preset == "h3c")
        .expect("Built-in H3C printer")
}

pub fn bed(printer: Option<&Printer>) -> [f64; 2] {
    match printer {
        None => [320., 280.],
        Some(p) => match p.preset.as_str() {
            "h3c" => [320., 280.],
            "x2d" => [225.5, 216.],
            "x1c" => [246., 216.],
            _ => [
                (p.width - 10.).max(46.),
                (p.depth - if p.ams { 40. } else { 10. }).max(46.),
            ],
        },
    }
}

#[derive(Clone, Debug)]
pub struct Segment {
    pub id: usize,
    pub cells: [u32; 2],
    pad: [f64; 4],
    seams: [bool; 4],
    origin: [f64; 2],
    display: [f64; 2],
}

impl Baseplate {
    pub fn grid(self) -> [u32; 2] {
        let borders = self.borders();
        [0, 1].map(|i| ((self.size[i] - borders[i][0] - borders[i][1]) / 42.).floor() as u32)
    }
    fn borders(self) -> [[f64; 2]; 2] {
        let [n, e, s, w] = self.half_edges.map(|on| if on { 21. } else { 0. });
        [[w, e], [s, n]]
    }

    pub fn validate(self) -> Result<(), String> {
        for (size, [lo, hi]) in self.size.into_iter().zip(self.borders()) {
            if size - lo - hi < 42. {
                return Err("Allow at least one whole cell between the borders.".into());
            }
        }
        if !self.size.iter().all(|x| (42.0..=2000.).contains(x))
            || !self.alignment.iter().all(|x| (0.0..=1.).contains(x))
            || !(0.0..=1.).contains(&self.chamfer)
            || !(0.0..=20.).contains(&self.radius)
        {
            return Err("Check the baseplate dimensions and edge settings.".into());
        }
        Ok(())
    }

    pub fn plan(self, bed: [f64; 2]) -> Result<Vec<Segment>, String> {
        self.validate()?;
        let split = |d: usize, method| {
            let [lo, hi] = self.borders()[d];
            gridclick::split(
                self.size[d] - lo - hi,
                bed[d] - if self.joints { 3.5 } else { 0. },
                self.alignment[d],
                -1.,
                lo,
                hi,
                self.separate,
                method,
                0,
                0,
            )
            .ok_or("Allow room for a 42 mm cell and its joints.")
        };
        let (west, east, cols) = split(0, 0)?;
        let (south, north, even) = split(1, 2)?;
        let (_, _, odd) = split(1, 3)?;
        let mut segments = vec![];
        let mut x = -self.size[0] / 2.;
        for (i, &nx) in cols.iter().enumerate() {
            let rows: Vec<_> = if i % 2 == 0 { &even } else { &odd }
                .iter()
                .copied()
                .filter(|&n| nx != 0 || n != 0)
                .collect();
            let mut y = -self.size[1] / 2.;
            for (j, &ny) in rows.iter().enumerate() {
                let edges = [j + 1 < rows.len(), i + 1 < cols.len(), j > 0, i > 0];
                let mut pad = [north, east, south, west];
                for (p, edge) in pad.iter_mut().zip(edges) {
                    if edge {
                        *p = 0.;
                    }
                }
                let [n, e, s, w] = pad;
                if nx > 12 || ny > 12 || (nx == 0 && w + e == 0.) || (ny == 0 && n + s == 0.) {
                    return Err("Choose a different bed or split.".into());
                }
                let thin = |v: &[i32], idx: usize, a: f64, b: f64| {
                    v.get(idx) == Some(&0) && (if idx == 0 { a } else { b }) <= 3.
                };
                let tx = |k| thin(&cols, k, west, east);
                let ty = |k| thin(&rows, k, south, north);
                let omit = [
                    ty(j) || ty(j + 1),
                    tx(i) || tx(i + 1),
                    ty(j) || ty(j.saturating_sub(1)),
                    tx(i) || tx(i.saturating_sub(1)),
                ];
                let seams = std::array::from_fn(|k| self.joints && edges[k] && !omit[k]);
                let gap = |idx: usize, len: usize| 10. * (idx as f64 - (len as f64 - 1.) / 2.);
                segments.push(Segment {
                    id: j + i.div_ceil(2) * even.len() + i / 2 * odd.len() + 1,
                    cells: [nx as u32, ny as u32],
                    pad,
                    seams,
                    origin: [x + w, y + s],
                    display: [x + w + gap(i, cols.len()), y + s + gap(j, rows.len())],
                });
                y += 42. * ny as f64 + s + n;
            }
            x += 42. * nx as f64 + if i == 0 { west } else { 0. };
        }
        Ok(segments)
    }

    pub fn render(
        self,
        parts: Vec<Segment>,
        layer: Option<f64>,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Arc<Geometry>, String> {
        let mut mesh = Mesh::default();
        let single = parts.len() == 1;
        for part in parts {
            if cancel() {
                return Err("Cancelled".into());
            }
            let mut body = part.body(self)?;
            if let Some(h) = layer {
                body = Section::from_polygons(&body.slice_at_z(0.0001)).extrude(h);
            }
            body.status().map_err(|e| e.to_string())?;
            if body.is_empty() {
                return Err("The segment is empty.".into());
            }
            let [dx, dy] = if single { [0., 0.] } else { part.display };
            let raw = body.to_meshgl64();
            let vertices: Vec<_> = raw
                .vert_properties()
                .chunks_exact(raw.num_prop())
                .map(|v| [v[0] + dx, v[1] + dy, v[2]])
                .collect();
            let mut target: Vec<_> = (0..vertices.len() as u32).collect();
            for (from, to) in raw.merge_from_vert().into_iter().zip(raw.merge_to_vert()) {
                target[from as usize] = to as u32;
            }
            let triangles: Vec<_> = raw
                .tri_verts()
                .as_chunks::<3>()
                .0
                .iter()
                .map(|t| t.map(|i| target[i as usize]))
                .collect();
            mesh.append(&Mesh {
                vertices,
                colors: vec![Color::NONE; triangles.len()],
                triangles,
                surfaces: None,
            });
        }
        Ok(Arc::new(Geometry::Solid(mesh)))
    }
}

fn solid(m: gridclick::Mesh) -> Result<Manifold, String> {
    let raw = MeshGL::new(m.vertices.as_flattened(), 3, m.faces.as_flattened())
        .map_err(|e| e.to_string())?;
    Manifold::from_meshgl(&raw).map_err(|e| e.to_string())
}

impl Segment {
    fn body(&self, settings: Baseplate) -> Result<Manifold, String> {
        let [nx, ny] = self.cells;
        let [x, y] = self.cells.map(|n| 42. * n as f64);
        let [pn, pe, pb, pw] = self.pad;
        let [n, e, b, w] = self.seams;
        let cells = if nx == 0 || ny == 0 {
            let strips = [
                [
                    -pw,
                    -pb - 3.,
                    pw + if e { 2. } else { 0. },
                    y + pn + pb + 6.,
                ],
                [x, -pb - 3., pe, y + pn + pb + 6.],
                [
                    -pw - 3.,
                    -pb,
                    x + pw + pe + 6.,
                    pb + if n { 2. } else { 0. },
                ],
                [-pw - 3., y, x + pw + pe + 6., pn],
            ];
            strips
                .into_iter()
                .filter(|a| a[2] > 0. && a[3] > 0.)
                .map(|[a, b, u, v]| Manifold::cube(u, v, 4., false).translate(a, b, 0.))
                .reduce(|a, b| a.union(&b))
                .ok_or("Invalid border.")?
        } else {
            solid(gridclick::grid(
                nx + u32::from(e),
                ny + u32::from(n),
                self.pad.map(|p| p as f32),
            ))?
        };
        let [cx, cy] = self.origin;
        let [rx, ry] = settings.size.map(|d| d / 2.);
        let envelope = |h| {
            solid(gridclick::outline(
                (-rx - cx) as f32,
                (-ry - cy) as f32,
                (rx - cx) as f32,
                (ry - cy) as f32,
                settings.radius as f32,
                h,
            ))
        };
        // Keep a printable flat face on a separate strip narrower than the bevel.
        let h = if nx == 0 {
            settings.chamfer.min((pw + pe) * 0.5)
        } else if ny == 0 {
            settings.chamfer.min((pb + pn) * 0.5)
        } else {
            settings.chamfer
        };
        let mut env = envelope(h as f32)?;
        let mut mask = Section::from_polygons(&[vec![
            [-pw, -pb],
            [x + pe, -pb],
            [x + pe, y + pn],
            [-pw, y + pn],
        ]]);
        if self.seams.contains(&true) {
            // East/west owns the half keys at a four-way crossing.
            let key = vec![[-1.6, 0.], [-1.6, -1.2], [0., -1.2], [2., -1.6], [2., 0.]];
            let mut whole = key.clone();
            whole.extend(key[1..4].iter().rev().map(|[a, b]| [*a, -b]));
            let clip = Section::from_polygons(&[vec![
                [-10., -10.],
                [10., -10.],
                [10., 0.15],
                [-10., 0.15],
            ]]);
            let socket = Section::from_polygons(&[whole])
                .offset(0.15, JoinType::Miter, 2., 0)
                .intersection(&clip)
                .to_polygons()
                .pop()
                .ok_or("Invalid puzzle socket.")?;
            let mut add = vec![];
            let mut cut = vec![];
            let mut joint = |male: bool, vertical: bool, px: f64, py: f64, sign: f64| {
                let mut pts: Vec<_> = if male { &key } else { &socket }
                    .iter()
                    .map(|[a, b]| {
                        if vertical {
                            [px + sign * b, py + a]
                        } else {
                            [px + a, py + sign * b]
                        }
                    })
                    .collect();
                if vertical == (sign > 0.) {
                    pts.reverse();
                }
                if male { add.push(pts) } else { cut.push(pts) }
            };
            for j in 0..=ny {
                if (j == 0 && !b && pb <= 3.) || (j == ny && !n && pn <= 3.) {
                    continue;
                }
                for sign in [-1., 1.] {
                    if (j == 0 && b && sign > 0.) || (j == ny && n && sign < 0.) {
                        continue;
                    }
                    if e && ny > 0 {
                        joint(true, false, x, 42. * j as f64, sign)
                    }
                    if w {
                        joint(false, false, 0., 42. * j as f64, sign)
                    }
                }
            }
            for i in 0..=nx {
                if (i == 0 && (w || pw <= 3.)) || (i == nx && (e || pe <= 3.)) {
                    continue;
                }
                for sign in [-1., 1.] {
                    if n && nx > 0 {
                        joint(true, true, 42. * i as f64, y, sign)
                    }
                    if b {
                        joint(false, true, 42. * i as f64, 0., sign)
                    }
                }
            }
            if !cut.is_empty() {
                mask = mask.difference(&Section::from_polygons(&cut));
            }
            if !add.is_empty() {
                mask = mask.union(&Section::from_polygons(&add));
            }
            if settings.chamfer > 0.
                && self.pad.iter().any(|&p| p > 3. && p < 4.)
                && !(add.is_empty() && cut.is_empty())
            {
                add.extend(cut);
                let guard = Section::from_polygons(&add)
                    .offset(1.2, JoinType::Round, 2., 0)
                    .extrude(4.);
                env = env.union(&guard).intersection(&envelope(0.)?);
            }
        }
        Ok(cells.intersection(&env.intersection(&mask.extrude(6.).translate(0., 0., -1.))))
    }
}

#[test]
fn half_borders_leave_only_whole_cells() {
    let mut plate = Baseplate {
        size: [130., 110.],
        half_edges: [true, true, false, true],
        alignment: [0.5, 0.],
        ..Default::default()
    };
    let parts = plate.plan(bed(None)).unwrap();
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].cells, [2, 2]);
    assert_eq!(plate.grid(), parts[0].cells);
    assert_eq!(parts[0].pad, [26., 23., 0., 23.]);
    plate.size[0] = 83.;
    assert!(plate.validate().is_err());
}

#[test]
fn website_reference_bodies_and_peels() {
    let p = Baseplate {
        size: [84., 84.],
        ..Default::default()
    };
    let reference: Vec<serde_json::Value> = serde_json::from_str(include_str!(
        "../../apps/generators/tests/gridclick-reference.json"
    ))
    .unwrap();
    for index in [0, 3] {
        let fixture = &reference[index];
        let parts = p
            .plan(serde_json::from_value(fixture["options"]["bed_size"].clone()).unwrap())
            .unwrap();
        assert_eq!(parts.len(), fixture["segments"].as_array().unwrap().len());
        for (i, part) in parts.iter().enumerate() {
            for (j, layer) in [None, Some(0.2)].into_iter().enumerate() {
                let geom = p.render(vec![part.clone()], layer, &|| false).unwrap();
                let Geometry::Solid(m) = geom.as_ref() else {
                    panic!()
                };
                let expected = fixture["meshes"][2 * i + j]["volume_mm3"].as_f64().unwrap();
                assert!(
                    (m.volume() - expected).abs() < expected * 0.0005,
                    "{} vs {expected}",
                    m.volume()
                );
            }
        }
    }
}

#[test]
fn separate_strips_keep_keys_and_peel() {
    for (size, axis) in [([94., 84.], 0), ([84., 94.], 1), ([84.4, 84.], 0)] {
        let p = Baseplate {
            size,
            separate: true,
            alignment: [0.5; 2],
            ..Default::default()
        };
        let parts = p.plan(bed(None)).unwrap();
        let first = parts[0].clone();
        let solid = p.render(vec![first.clone()], None, &|| false).unwrap();
        let Geometry::Solid(body) = solid.as_ref() else {
            panic!()
        };
        if size[axis] == 94. {
            assert!(
                body.bounds().unwrap().max[axis] > 1.99,
                "{:?}",
                body.bounds()
            );
        }
        p.render(vec![first], Some(0.2), &|| false).unwrap();
    }
}
#[test]
fn project_keeps_plate_through_bin_edits_and_history() {
    use crate::project::{self, History};
    let mut history = History::default();
    let p = Baseplate {
        size: [350., 250.],
        ..Default::default()
    };
    history.set_baseplate(p).unwrap();
    history
        .edit(
            history.revision(),
            crate::bin::Bin {
                depth: 5,
                ..Default::default()
            },
        )
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plate.mwb");
    project::save(&path, history.project()).unwrap();
    assert_eq!(project::open(&path).unwrap().baseplate, p);
    history.undo();
    assert_eq!(history.project().baseplate, p);
    history.undo();
    assert_eq!(history.project().baseplate, Baseplate::default());
}
