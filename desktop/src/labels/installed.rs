//! Bin editor only. The print path always receives the bare bin.
use super::Label;
use crate::bin::{Bin, Wall};
use scad_engine::{Engine, Geometry, Mesh};
use std::sync::Arc;

type Model = Result<Arc<Geometry>, String>;
pub(crate) type Pending = std::sync::mpsc::Receiver<Model>;
pub(crate) type Display = std::sync::mpsc::Sender<Model>;
#[derive(Default)]
pub(crate) struct Cache {
    bin: Option<(Bin, Arc<Geometry>)>,
    artwork: Vec<(Label, Vec<Mesh>)>,
}

impl Cache {
    pub fn render(
        &mut self,
        bin: Bin,
        labels: Result<Vec<Label>, String>,
        display: Display,
        engine: &mut Engine,
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Model {
        let raw = match &self.bin {
            Some((old, model)) if old == &bin => model.clone(),
            _ => {
                let model = bin.render(engine, cancel)?;
                self.bin = Some((bin.clone(), model.clone()));
                model
            }
        };
        if !matches!(&labels, Ok(v) if v.is_empty()) {
            let scene = labels.and_then(|items| self.install(&bin, &raw, items, engine, cancel));
            let _ = display.send(scene);
        }
        Ok(raw)
    }

    fn install(
        &mut self,
        bin: &Bin,
        raw: &Geometry,
        items: Vec<Label>,
        engine: &mut Engine,
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Model {
        let Geometry::Solid(mesh) = raw else {
            return Err("Expected a solid bin.".into());
        };
        let positions = slots(mesh, bin);
        if positions.len() != items.len() {
            return Err(format!(
                "Found {} of {} label sockets.",
                positions.len(),
                items.len()
            ));
        }
        let mut scene = mesh.clone();
        scene.surfaces = None;
        self.artwork.retain(|(l, _)| items.contains(l));
        for (i, (label, [cx, cy, z])) in items.into_iter().zip(positions).enumerate() {
            if cancel() {
                return Err("Preview cancelled.".into());
            }
            let [width, height, _] = label.size();
            let parts = if let Some((_, parts)) = self.artwork.iter().find(|(l, _)| *l == label) {
                parts
            } else {
                let parts = label
                    .render(engine, cancel)
                    .map_err(|e| format!("Label {}. {e}", i + 1))?;
                self.artwork.push((label, parts));
                &self.artwork.last().unwrap().1
            };
            for part in parts {
                let mut insert = part.clone();
                for v in &mut insert.vertices {
                    let (x, y) = (v[0] - width / 2., v[1] - height / 2.);
                    let (x, y) = match bin.finish.wall() {
                        Wall::Back => (x, y),
                        Wall::Left => (-y, x),
                        Wall::Right => (y, -x),
                        Wall::Front => (-x, -y),
                    };
                    *v = [cx + x, cy + y, z + v[2] + 0.01];
                }
                scene.append(&insert);
            }
        }
        Ok(Arc::new(Geometry::Solid(scene)))
    }
}

// Measure connected horizontal socket floors after all generator transforms.
// This also handles off-centre shelves, tapered walls and multi-row HF bins.
pub(crate) fn slots(m: &Mesh, bin: &Bin) -> Vec<[f64; 3]> {
    fn root(parents: &mut [usize], mut i: usize) -> usize {
        while parents[i] != i {
            parents[i] = parents[parents[i]];
            i = parents[i];
        }
        i
    }
    let mut parents: Vec<_> = (0..m.vertices.len()).collect();
    let mut flat = Vec::new();
    for tri in &m.triangles {
        let [a, b, c] = tri.map(|i| i as usize);
        let z = m.vertices[a][2];
        if (z - m.vertices[b][2]).abs() < 1e-5 && (z - m.vertices[c][2]).abs() < 1e-5 {
            // Ignore downward lips and the thin ledges around the opening.
            let [p, q, r] = [a, b, c].map(|i| m.vertices[i]);
            let area = ((q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])) * 0.5;
            if area <= 0. {
                continue;
            }
            let r = root(&mut parents, a);
            for i in [b, c] {
                let j = root(&mut parents, i);
                parents[j] = r;
            }
            flat.push(([a, b, c], area));
        }
    }
    let mut bounds = std::collections::HashMap::new();
    for (tri, area) in flat {
        let v = m.vertices[tri[0]];
        let (lo, hi, total) = bounds
            .entry(root(&mut parents, tri[0]))
            .or_insert((v, v, 0.));
        *total += area;
        for i in tri {
            let v = m.vertices[i];
            for k in 0..2 {
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
            }
        }
    }
    let a = bin.finish.axis();
    let units = bin.hf.map_or(f64::from(bin.finish.units), |h| {
        f64::from(h.snap_tenths) / 10.
    });
    let (w, h) = (42. * units - 6., 11.);
    let top = m.bounds().unwrap().max[2];
    let mut centers: Vec<_> = bounds
        .into_values()
        .filter(|(lo, hi, area)| {
            *area > w * h * 0.9
                && top - lo[2] < 12.
                && (hi[a] - lo[a] - w).abs() < 0.55
                && (hi[1 - a] - lo[1 - a] - h).abs() < 0.55
        })
        .map(|(lo, hi, _)| [(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2., lo[2]])
        .collect();
    centers.sort_by_key(|p| ((p[1] * 10.).round() as i32, (p[0] * 10.).round() as i32));
    centers
}
