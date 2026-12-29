use crate::{bin::Bin, printer::Printer};
pub mod export;
use scad_engine::{Engine, Geometry, Mesh};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

mod snapshot;
pub use snapshot::Snapshot;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GridPart {
    pub plate: crate::baseplate::Baseplate,
    pub bed: [f64; 2],
    pub segment: usize,
    pub peel: Option<f64>,
}
impl GridPart {
    fn resolve(&self) -> Result<crate::baseplate::Segment, String> {
        if !self.bed.iter().all(|v| (46.0..=500.).contains(v))
            || self.peel.is_some_and(|v| !(0.04..=0.8).contains(&v))
        {
            return Err("Invalid GridClick bed or peel height.".into());
        }
        self.plate
            .plan(self.bed)?
            .into_iter()
            .find(|p| p.id == self.segment)
            .ok_or_else(|| "Invalid GridClick segment.".into())
    }
    pub fn name(&self) -> String {
        let kind = if self.peel.is_some() { "peel" } else { "body" };
        let height = self.peel.map(|h| format!(" {h}mm")).unwrap_or_default();
        format!("GridClick {kind} {}{height}", self.segment)
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Job {
    Case {
        case: Box<crate::cases::Design>,
        part: crate::cases::Part,
        copies: u16,
    },
    Label {
        label: Box<crate::labels::Label>,
        copies: u16,
    },
    GridClick {
        gridclick: GridPart,
        copies: u16,
    },
    Bin {
        bin: Bin,
        copies: u16,
    },
    Scad {
        scad: Snapshot,
        copies: u16,
    },
}
impl Job {
    pub fn bin(&self) -> Option<Bin> {
        match self {
            Self::Bin { bin, .. } => Some(bin.clone()),
            _ => None,
        }
    }
    pub fn copies(&self) -> u16 {
        match self {
            Self::Case { copies, .. }
            | Self::Label { copies, .. }
            | Self::GridClick { copies, .. }
            | Self::Bin { copies, .. }
            | Self::Scad { copies, .. } => *copies,
        }
    }
    pub fn copies_mut(&mut self) -> &mut u16 {
        match self {
            Self::Case { copies, .. }
            | Self::Label { copies, .. }
            | Self::GridClick { copies, .. }
            | Self::Bin { copies, .. }
            | Self::Scad { copies, .. } => copies,
        }
    }
    fn pause(&self) -> Option<crate::cases::Pause> {
        if let Self::Case { case, part, .. } = self {
            case.pause_for(*part)
        } else {
            None
        }
    }
    fn same_model(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Case {
                    case: a, part: p, ..
                },
                Self::Case {
                    case: b, part: q, ..
                },
            ) => a == b && p == q,
            (Self::Label { label: a, .. }, Self::Label { label: b, .. }) => a == b,
            (Self::GridClick { gridclick: a, .. }, Self::GridClick { gridclick: b, .. }) => a == b,
            (Self::Bin { bin: a, .. }, Self::Bin { bin: b, .. }) => a == b,
            (Self::Scad { scad: a, .. }, Self::Scad { scad: b, .. }) => a == b,
            _ => false,
        }
    }
    pub fn add(jobs: &mut Vec<Self>, job: Self) {
        if let Some(existing) = jobs.iter_mut().find(|j| j.same_model(&job)) {
            *existing.copies_mut() += job.copies();
        } else {
            jobs.push(job);
        }
    }
    fn render(
        &self,
        engine: &mut Engine,
        split: &mut Option<(usize, usize)>,
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Result<Arc<Geometry>, String> {
        match self {
            Self::Case { case, part, .. } => {
                let g = case.render(engine, *part, 0, true, cancel)?;
                Ok(Arc::new(Geometry::Solid(part.print_mesh(&g)?)))
            }
            Self::Label { label, .. } => {
                let mut parts = label.render(engine, cancel)?;
                let mut body = parts.remove(0);
                if let Some(ink) = parts.first() {
                    *split = Some((body.vertices.len(), body.triangles.len()));
                    body.append(ink);
                }
                if label.flush() {
                    label.flip(&mut body);
                }
                Ok(Arc::new(Geometry::Solid(body)))
            }
            Self::GridClick { gridclick: g, .. } => {
                g.plate.render(vec![g.resolve()?], g.peel, cancel)
            }
            Self::Bin { bin, .. } => bin.render(engine, cancel),
            Self::Scad { scad, .. } => Ok(scad.solid()),
        }
    }
}
pub fn validate(jobs: &[Job]) -> Result<(), String> {
    if jobs.len() > 576 || jobs.iter().map(|j| usize::from(j.copies())).sum::<usize>() > 576 {
        return Err("Use at most 576 copies per batch.".into());
    }
    let mut inks = std::collections::HashSet::new();
    let mut bytes = 0;
    for j in jobs {
        match j {
            Job::Case { case, part, .. } => {
                if case.inserted().is_some() {
                    return Err("Queue the fitted nameplate as a separate label.".into());
                }
                case.validate_part(*part)?;
            }
            Job::Label { label, .. } => {
                label.validate()?;
                if label.flush() && label.marked() {
                    inks.insert(label.text_color.to_ascii_uppercase());
                }
                if inks.len() > 3 {
                    return Err("Choose up to three marking colors for one 3MF project.".into());
                }
            }
            Job::GridClick { gridclick, .. } => {
                gridclick.resolve()?;
            }
            Job::Bin { bin, .. } => {
                bin.validate()?;
            }
            Job::Scad { scad, .. } => {
                if scad.name.trim().is_empty()
                    || scad.name.chars().count() > 100
                    || scad.name.chars().any(char::is_control)
                {
                    return Err("Invalid SCAD part name.".into());
                }
                bytes += snapshot::length(scad.mesh());
                if bytes > snapshot::MAX_BYTES {
                    return Err(
                        "Split SCAD models across projects of up to 48 MiB of mesh data each."
                            .into(),
                    );
                }
            }
        }
        if j.copies() == 0 {
            return Err("Enter at least one copy.".into());
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bed {
    pub width: f64,
    pub depth: f64,
    pub height: f64,
    pub left: f64,
    pub gap: f64,
    layer: f64,
    usable: [f64; 2],
}
impl Bed {
    fn check_layers(self, jobs: &[Job], combined: bool) -> Result<(), String> {
        let mut layer = None;
        for job in jobs {
            if combined && let Some(pause) = job.pause() {
                if layer.is_some_and(|h| h != pause.layer) {
                    return Err(
                        "Queue acrylic lids with different layer heights separately.".into(),
                    );
                }
                layer = Some(pause.layer);
            }
        }
        for job in jobs {
            if let Job::GridClick { gridclick, .. } = job
                && let Some(h) = gridclick.peel
                && h != layer.unwrap_or(self.layer)
            {
                return Err(format!(
                    "Set the layer height to {h} mm or remove the queued GridClick peel."
                ));
            }
        }

        Ok(())
    }
    pub fn new(p: Option<&Printer>) -> Self {
        let p = p.unwrap_or(crate::baseplate::default_profile());
        Self {
            gap: 4.,
            width: p.width,
            layer: p.layer,
            usable: crate::baseplate::bed(Some(p)),
            depth: p.depth,
            height: p.height,
            left: if p.preset == "x2d" { 25.5 } else { 5. },
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    d: f64,
}
impl Rect {
    fn fits(&self, w: f64, d: f64) -> bool {
        w <= self.w && d <= self.d
    }
}
#[derive(Debug, PartialEq)]
struct Part {
    index: usize,
    rotate: bool,
    rect: Rect,
}
#[derive(Default)]
struct Plate {
    free: Vec<Rect>,
    parts: Vec<Part>,
}

impl Plate {
    fn single(r: Rect, index: usize, w: f64, d: f64) -> Self {
        let rotate = !r.fits(w, d) && r.fits(d, w);
        let (w, d) = if rotate { (d, w) } else { (w, d) };
        Self {
            free: vec![],
            parts: vec![Part {
                index,
                rotate,
                rect: Rect {
                    x: r.x + (r.w - w) / 2.,
                    y: r.y + (r.d - d) / 2.,
                    w,
                    d,
                },
            }],
        }
    }
}
// Match the stable, largest-first placement in apps/dashboard/pack.js.
fn arrange(bed: Bed, sizes: &[[f64; 3]], jobs: &[Job]) -> Result<Vec<Plate>, String> {
    if !bed.gap.is_finite() || bed.gap < 0. {
        return Err("Enter a nonnegative spacing in millimeters.".into());
    }
    let mut order: Vec<_> = (0..jobs.len()).collect();
    let area = |i: usize| sizes[i][0] * sizes[i][1];
    order.sort_by(|&a, &b| area(b).total_cmp(&area(a)));
    let mut initial = Rect {
        x: bed.left,
        y: 5.,
        w: bed.width - bed.left - 5.,
        d: bed.depth - 10.,
    };
    if jobs.iter().any(|j| matches!(j, Job::GridClick { .. })) {
        initial.w = initial.w.min(bed.usable[0]);
        initial.d = initial.d.min(bed.usable[1]);
    }
    // Keep multicolor label plates separate so their purge margin never
    // reduces the build area for case shells or other single-material jobs.
    let flush =
        |i: usize| matches!(&jobs[i],Job::Label{label,..} if label.flush() && label.marked());
    let base = initial;
    let mut plates: Vec<Plate> = vec![];
    for index in order {
        let pause = jobs[index].pause();
        let mut initial = base;
        if flush(index) {
            initial.y = 30.;
            initial.d = initial.d.min(bed.depth - 70.);
        }
        let [w, d, h] = sizes[index];
        let fits = |r: &Rect| r.fits(w, d) || r.fits(d, w);
        if h > bed.height || !fits(&initial) {
            return Err(format!(
                "Job {} needs {:.2} × {:.2} × {:.2} mm. Check the usable build volume.",
                index + 1,
                w,
                d,
                h
            ));
        }
        for _ in 0..jobs[index].copies() {
            if let Some(p) = pause {
                if p.trigger() > h {
                    return Err("The pause would occur above the lid.".into());
                }
                plates.push(Plate::single(initial, index, w, d));
                continue;
            }
            let (i, k) = plates
                .iter()
                .enumerate()
                .filter(|(_, p)| {
                    p.parts
                        .first()
                        .is_some_and(|first| flush(first.index) == flush(index))
                })
                .find_map(|(i, p)| p.free.iter().position(fits).map(|k| (i, k)))
                .unwrap_or_else(|| {
                    plates.push(Plate {
                        free: vec![initial],
                        parts: vec![],
                    });
                    (plates.len() - 1, 0)
                });
            let p = &mut plates[i];
            let r = p.free[k];
            let rotate = !r.fits(w, d);
            let (w, d) = if rotate { (d, w) } else { (w, d) };
            let Rect { x, y, .. } = r;
            p.parts.push(Part {
                index,
                rotate,
                rect: Rect { x, y, w, d },
            });
            p.free.splice(
                k..=k,
                [
                    Rect {
                        x: x + w + bed.gap,
                        y,
                        w: r.w - w - bed.gap,
                        d,
                    },
                    Rect {
                        x,
                        y: y + d + bed.gap,
                        w: r.w,
                        d: r.d - d - bed.gap,
                    },
                ],
            );
        }
    }
    Ok(plates)
}

pub struct Batch {
    jobs: Vec<Job>,
    bed: Bed,
    meshes: Vec<Arc<Geometry>>,
    splits: Vec<Option<(usize, usize)>>,
    plates: Vec<Plate>,
    pub placement_error: Option<String>,
}
impl Batch {
    pub fn matches(&self, jobs: &[Job], bed: Bed) -> bool {
        self.jobs == jobs && self.bed == bed
    }
    pub fn build(
        engine: &mut Engine,
        jobs: Vec<Job>,
        bed: Bed,
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Result<Self, String> {
        let batch = Self::preview(engine, jobs, bed, cancel)?;
        if let Some(e) = batch.placement_error {
            return Err(e);
        }
        Ok(batch)
    }
    /// Keep a single label available for viewing and STL even if it cannot be placed.
    pub fn preview(
        engine: &mut Engine,
        jobs: Vec<Job>,
        bed: Bed,
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Result<Self, String> {
        validate(&jobs)?;
        bed.check_layers(&jobs, true)?;
        let mut meshes: Vec<Arc<Geometry>> = vec![];
        let mut splits = vec![];
        let mut sizes = vec![];
        let mut triangles = 0;
        for (i, j) in jobs.iter().enumerate() {
            if cancel() {
                return Err("Canceled".into());
            }
            let mut split = None;
            let geo = if let Some(k) = jobs[..i].iter().position(|other| other.same_model(j)) {
                split = splits[k];
                meshes[k].clone()
            } else {
                let geo = j.render(engine, &mut split, cancel)?;
                if let Geometry::Solid(m) = geo.as_ref() {
                    triangles += m.triangles.len();
                }
                if triangles > 4_000_000 {
                    return Err("Split the queue into smaller batches.".into());
                }
                geo
            };
            let Geometry::Solid(m) = geo.as_ref() else {
                return Err("Expected a solid part.".into());
            };
            sizes.push(m.bounds().ok_or("Empty part mesh.")?.size());
            splits.push(split);
            meshes.push(geo);
        }
        let (plates, placement_error) = match arrange(bed, &sizes, &jobs) {
            Ok(plates) => (plates, None),
            Err(e) if matches!(jobs.as_slice(), [Job::Label { .. }]) => (vec![], Some(e)),
            Err(e) => return Err(e),
        };
        Ok(Self {
            placement_error,
            jobs,
            bed,
            meshes,
            splits,
            plates,
        })
    }
    pub fn label_face(&self) -> Result<Arc<Geometry>, String> {
        let Some(Job::Label { label, .. }) = self.jobs.first() else {
            return Err("Select a label.".into());
        };
        if !label.flush() {
            return Ok(self.meshes[0].clone());
        }
        let Geometry::Solid(m) = self.meshes[0].as_ref() else {
            return Err("Expected a solid label.".into());
        };
        let mut m = m.clone();
        label.flip(&mut m);
        Ok(Arc::new(Geometry::Solid(m)))
    }
    pub fn count(&self) -> usize {
        self.plates.len()
    }
    pub fn plate(&self, index: usize) -> Result<Arc<Geometry>, String> {
        let mut result = Mesh::default();
        for part in &self.plates.get(index).ok_or("Select a plate.")?.parts {
            let Geometry::Solid(mesh) = self.meshes[part.index].as_ref() else {
                return Err("Expected solid part.".into());
            };
            if result.triangles.len() + mesh.triangles.len() > 4_000_000
                || result.vertices.len() + mesh.vertices.len() > 4_000_000
            {
                return Err("Too many triangles for a single plate.".into());
            }
            let bounds = mesh.bounds().ok_or("Empty part mesh.")?;
            let mut m = mesh.clone();
            m.surfaces = None;
            for v in &mut m.vertices {
                let [x, y, z] = *v;
                let (x, y) = if part.rotate {
                    (bounds.max[1] - y, x - bounds.min[0])
                } else {
                    (x - bounds.min[0], y - bounds.min[1])
                };
                *v = [part.rect.x + x, part.rect.y + y, z - bounds.min[2]];
            }
            result.append(&m);
        }
        Ok(Arc::new(Geometry::Solid(result)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{self, History, Project};
    #[test]
    fn blank_labels_need_no_purge_space() {
        let jobs = [
            Job::Label {
                label: Box::default(),
                copies: 1,
            },
            Job::Bin {
                bin: Bin::default(),
                copies: 1,
            },
        ];
        assert!(arrange(Bed::new(None), &[[36., 11., 1.2], [200., 200., 20.]], &jobs).is_ok());
    }

    #[test]
    fn gridclick_queue_is_atomic_and_keeps_original_segments() {
        let mut h = History::default();
        let original = h.project().clone();
        let segments = original
            .baseplate
            .plan(crate::baseplate::bed(None))
            .unwrap();
        assert!(segments.len() > 1);
        h.queue_baseplate(None, false).unwrap();
        assert_eq!(h.project().printer.as_ref().unwrap().preset, "h3c");
        assert_eq!(h.project().jobs.len(), segments.len());
        h.undo();
        assert_eq!(h.project(), &original);
        h.redo();
        let id = segments[0].id;
        h.queue_baseplate(Some(id), false).unwrap();
        assert_eq!(h.project().jobs[0].copies(), 2);
        h.queue_baseplate(Some(id), true).unwrap();
        assert_eq!(h.project().jobs.len(), segments.len() + 1);
        let mut changed = original.baseplate;
        changed.size = [84., 84.];
        h.set_baseplate(changed).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("plates.mwb");
        project::save(&path, h.project()).unwrap();
        let mut p = project::open(&path).unwrap();
        assert_eq!(&p, h.project());
        let Job::GridClick { gridclick: g, .. } = &mut p.jobs[0] else {
            panic!()
        };
        assert_eq!(g.plate, original.baseplate);
        g.segment = usize::MAX;
        assert!(validate(&p.jobs).is_err());
        let mut printer = p.printer.unwrap();
        printer.layer = 0.3;
        assert!(
            Batch::build(
                &mut Engine::default(),
                h.project().jobs.clone(),
                Bed::new(Some(&printer)),
                &|| false
            )
            .err()
            .unwrap()
            .contains("0.2 mm")
        );
        let mut full = h.project().jobs[0].clone();
        *full.copies_mut() = 576;
        h.set_jobs(vec![full]).unwrap();
        let before = h.project().clone();
        assert!(h.queue_baseplate(None, false).is_err());
        assert_eq!(h.project(), &before);
    }

    #[test]
    fn reject_short_printer_before_queueing_all_bodies() {
        let mut h = History::default();
        let mut printer = crate::baseplate::default_printer();
        printer.height = 3.;
        h.set_printer(Some(printer)).unwrap();
        assert!(h.queue_baseplate(None, false).is_err());
        assert!(h.project().jobs.is_empty());
    }
    #[test]
    fn reject_changed_peel_layer_before_zip_export() {
        let mut h = History::default();
        h.queue_baseplate(Some(1), true).unwrap();
        let mut printer = crate::baseplate::default_printer();
        printer.layer = 0.3;
        h.set_printer(Some(printer)).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("parts.zip");
        assert!(export::parts(h.project(), &path, None).is_err());
        assert!(!path.exists());
    }
    #[test]
    fn gridclick_reserves_purge_space_on_every_plate() {
        let mut h = History::default();
        h.queue_baseplate(None, false).unwrap();
        let bed = Bed::new(h.project().printer.as_ref());
        let jobs = &h.project().jobs;
        assert!(arrange(bed, &vec![[285., 285., 4.]; jobs.len()], jobs).is_err());
        let batch = Batch::build(&mut Engine::default(), jobs.clone(), bed, &|| false).unwrap();
        assert!(batch.count() > 1);
        for i in 0..batch.count() {
            let plate = batch.plate(i).unwrap();
            let Geometry::Solid(mesh) = plate.as_ref() else {
                panic!()
            };
            let b = mesh.bounds().unwrap();
            assert!(b.max[1] <= 285.001 && b.max[0] <= 325.001);
            assert_eq!(b.min[2], 0.);
        }
    }

    #[test]
    fn reproduce_dashboard_plates_after_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Batch.mwb");
        let jobs = vec![
            Job::Bin {
                bin: Bin::default(),
                copies: 5,
            },
            Job::Bin {
                bin: Bin::web_preset(),
                copies: 3,
            },
        ];
        let mut h = History::default();
        h.set_jobs(jobs.clone()).unwrap();
        h.edit(
            h.revision(),
            Bin {
                width: 4,
                ..Bin::default()
            },
        )
        .unwrap();
        assert_eq!(h.project().jobs, jobs);
        h.set_printer(Some(crate::printer::MODELS[1].clone()))
            .unwrap();
        project::save(&path, h.project()).unwrap();
        let restored = project::open(&path).unwrap();
        assert_eq!(h.project(), &restored);
        let build = |p: &Project| {
            Batch::build(
                &mut Engine::default(),
                p.jobs.clone(),
                Bed::new(p.printer.as_ref()),
                &|| false,
            )
            .unwrap()
        };
        let original = build(h.project());
        let batch = build(&restored);
        assert_eq!(batch.count(), 2);
        // pack.js uses the transformed origin for rotated parts.
        let expected = [
            vec![
                (5., 5., false),
                (92.5, 5., false),
                (130.5, 134.5, true),
                (221.5, 5., true),
                (134.5, 134.5, false),
            ],
            vec![(5., 5., false), (92.5, 5., false), (221.5, 5., true)],
        ];
        for (i, items) in expected.iter().enumerate() {
            assert_eq!(batch.plates[i].parts, original.plates[i].parts);
            assert_eq!(items.len(), batch.plates[i].parts.len());
            let plate = batch.plate(i).unwrap();
            let Geometry::Solid(m) = plate.as_ref() else {
                panic!()
            };
            let mut offset = 0;
            for (part, &(x, y, rotate)) in batch.plates[i].parts.iter().zip(items) {
                let r = part.rect;
                assert_eq!(part.rotate, rotate);
                assert!(
                    (r.x + if rotate { r.w } else { 0. } - x).abs() < 0.001
                        && (r.y - y).abs() < 0.001
                );
                let Geometry::Solid(src) = batch.meshes[part.index].as_ref() else {
                    panic!()
                };
                let end = offset + src.vertices.len();
                let b = scad_engine::Bounds::of(m.vertices[offset..end].iter().copied()).unwrap();
                for (got, want) in b.min.into_iter().zip([r.x, r.y, 0.]) {
                    assert!((got - want).abs() < 0.001);
                }
                assert!((b.size()[0] - r.w).abs() < 0.001 && (b.size()[1] - r.d).abs() < 0.001);
                offset = end;
            }
            assert_eq!(offset, m.vertices.len());
        }
    }
    #[test]
    fn enforce_margins_height_and_copy_limits() {
        let mut j = Job::Bin {
            bin: Bin::default(),
            copies: 576,
        };
        assert!(validate(std::slice::from_ref(&j)).is_ok());
        assert!(validate(&[j.clone(), j.clone()]).is_err());
        *j.copies_mut() = 0;
        assert!(validate(std::slice::from_ref(&j)).is_err());
        *j.copies_mut() = 1;
        let b = Bed::new(Some(
            crate::printer::MODELS
                .iter()
                .find(|p| p.preset == "x2d")
                .unwrap(),
        ));
        assert_eq!(b.left, 25.5);
        assert!(arrange(b, &[[230., 230., 30.]], std::slice::from_ref(&j)).is_err());
        assert!(arrange(b, &[[10., 10., 257.]], std::slice::from_ref(&j)).is_err());
        assert!(
            arrange(b, &[[230., 200., 30.]], std::slice::from_ref(&j)).unwrap()[0].parts[0].rotate
        );
    }
}
