use super::*;
use crate::{
    bin::Label,
    layout::{Layout, Tile},
    project::Project,
    queue::Job as PrintJob,
};

pub(crate) fn validate(plan: &Layout) -> Result<(), String> {
    plan.validate()?;
    let [w, d] = plan.grid();
    if plan.case.is_some()
        || plan.half_edges.contains(&true)
        || w > 12
        || d > 12
        || plan.width != 42. * f64::from(w)
        || plan.depth != 42. * f64::from(d)
    {
        return Err("Use a Gridfinity interior with up to 12 × 12 whole cells.".into());
    }
    Ok(())
}
impl Design {
    pub(crate) fn blank_plan(&self) -> Layout {
        Layout {
            width: 42. * f64::from(self.width),
            depth: 42. * f64::from(self.depth),
            height: self.bottom.min(20),
            ..Default::default()
        }
    }
    pub(crate) fn fit_plan(&self, plan: &Layout) -> Result<Layout, String> {
        let mut resized = self.blank_plan();
        resized.height = plan.height.min(resized.height);
        resized.tiles.clone_from(&plan.tiles);
        self.check_plan(&resized)?;
        Ok(resized)
    }
    pub(crate) fn around(&self, plan: &Layout) -> Result<(Self, Layout), String> {
        plan.validate()?;
        if plan.case.is_some() {
            return Err("Select a Gridfinity layout first.".into());
        }
        if plan.half_edges.contains(&true) {
            return Err("Turn off half cells before building a whole-cell case.".into());
        }
        let [width, depth] = plan.grid();
        if width > 12 || depth > 12 {
            return Err("Cases fit up to 12 × 12 cells. Fit the grid to the bins first.".into());
        }
        let bottom = plan
            .tiles
            .iter()
            .map(|t| t.bin.height)
            .max()
            .unwrap_or(0)
            .max(plan.height);
        let mut d = Self {
            width,
            depth,
            bottom,
            ..self.clone()
        };
        d.detach_changed(self);
        d.validate()?;
        let fitted = d.fit_plan(plan)?;
        Ok((d, fitted))
    }
    pub(crate) fn check_plan(&self, plan: &Layout) -> Result<(), String> {
        validate(plan)?;
        if plan.grid() != [self.width, self.depth] {
            return Err("Size changed. Fit the interior to this case in Layout.".into());
        }
        if let Some((index, t)) = plan
            .tiles
            .iter()
            .enumerate()
            .find(|(_, t)| t.bin.height > self.bottom)
        {
            return Err(format!(
                "Bin {} is {} U tall. Reduce it to {} U in Layout or raise the base.",
                index + 1,
                t.bin.height,
                self.bottom
            ));
        }
        Ok(())
    }
    pub(crate) fn fixture_plan(&self) -> Layout {
        let mut p = self.blank_plan();
        for (x, y, w, d, name) in [
            (0, 0, 3, 3, "Drivers"),
            (3, 0, 3, 3, "Pliers"),
            (0, 3, 2, 2, "M3"),
            (2, 3, 2, 2, "M4"),
            (4, 3, 2, 2, "M5"),
        ] {
            let mut b = p.new_bin(w, d);
            if d == 2 {
                b.finish.label = Label::Snap;
            }
            p.tiles.push(Tile {
                name: name.into(),
                ..Tile::new(x, y, b)
            });
        }
        p
    }
    pub(crate) fn bin_origin_z(&self) -> f64 {
        3. - if self.stack { 3.4 } else { 0. } + if self.base == "minimal" { 0. } else { 2.4 }
    }
    pub(crate) fn with_bins(
        &self,
        case: Arc<Geometry>,
        bins: &Geometry,
        part: Part,
    ) -> Result<Arc<Geometry>, String> {
        if !part.assembly() {
            return Err("Show the assembly to preview bins.".into());
        }
        let (Geometry::Solid(body), Geometry::Solid(contents)) = (case.as_ref(), bins) else {
            return Err("Expected a solid assembly.".into());
        };
        if contents.triangles.len() + body.triangles.len() > 4_000_000 {
            return Err("Too many triangles to preview the filled case.".into());
        }
        let mut scene = body.clone();
        let mut insert = contents.clone();
        // Layout already centers X and reverses grid Y, matching the web viewer.
        let z = self.bin_origin_z()
            + if part == Part::Exploded {
                f64::from(self.bottom) * 3.5
            } else {
                0.
            };
        for v in &mut insert.vertices {
            v[2] += z;
        }
        scene.append(&insert);
        Ok(Arc::new(Geometry::Solid(scene)))
    }
}
#[derive(Default)]
pub(crate) struct Cache(Option<(Layout, Arc<Geometry>)>);
impl Cache {
    pub(crate) fn bins(
        &mut self,
        plan: Layout,
        engine: &mut Engine,
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Result<Arc<Geometry>, String> {
        if let Some((previous, mesh)) = &self.0
            && previous == &plan
        {
            return Ok(mesh.clone());
        }
        self.0 = None;
        let mesh = plan.render(engine, cancel)?;
        self.0 = Some((plan, mesh.clone()));
        Ok(mesh)
    }
}
pub(crate) fn add_contents(next: &mut Project) -> Result<(), String> {
    let plan = next
        .interior
        .as_ref()
        .ok_or("Design a case interior first.")?;
    next.rugged
        .as_ref()
        .ok_or("Open a case first.")?
        .check_plan(plan)?;
    if plan.tiles.is_empty() {
        return Err("Add bins to the case interior first.".into());
    }
    next.jobs = plan.jobs(&next.jobs)?;
    for t in &plan.tiles {
        if t.bin.finish.label == Label::Snap && !t.name.trim().is_empty() {
            let label = next.label_defaults.bin_label(
                t.name.trim(),
                t.bin.finish.units,
                next.printer.as_ref().is_some_and(|p| p.ams),
            )?;
            PrintJob::add(
                &mut next.jobs,
                PrintJob::Label {
                    label: Box::new(label),
                    copies: t.bin.finish.slots(t.bin.columns, t.bin.rows).into(),
                },
            );
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        layout_ui::Planner,
        project::{self, History},
    };
    #[test]
    fn drawer_copy_resizes_case_without_overwriting_the_drawer() {
        let mut h = History::default();
        let mut drawer = Layout::example();
        drawer.tiles[0].bin.height = 6;
        h.set_layout(drawer.clone()).unwrap();
        h.build_case().unwrap();
        let p = h.project();
        assert_eq!(p.layout, drawer);
        let d = p.rugged.as_ref().unwrap();
        assert_eq!((d.width, d.depth, d.bottom), (10, 7, 6));
        let plan = p.interior.as_ref().unwrap();
        assert_eq!(plan.tiles, drawer.tiles);
        assert_eq!((plan.width, plan.depth), (420., 294.));
        d.check_plan(plan).unwrap();
        h.undo();
        assert!(h.project().interior.is_none());
        h.redo();
        assert!(h.project().interior.is_some());
        assert!(Design::default().around(&Layout::hf_example()).is_err());
        assert!(
            Design::default()
                .around(&Layout {
                    width: 546.,
                    ..Layout::default()
                })
                .is_err()
        );
    }
    #[test]
    fn filled_kit_is_atomic_and_preserves_the_link() {
        let d = Design::default();
        let mut h = History::default();
        h.set_interior(d.fixture_plan()).unwrap();
        let mut printer = crate::baseplate::default_printer();
        printer.ams = false;
        h.set_printer(Some(printer)).unwrap();
        let before = h.project().clone();
        h.queue_kit(true).unwrap();
        let p = h.project();
        assert_eq!(p.jobs.iter().map(PrintJob::copies).sum::<u16>(), 13);
        let names: Vec<_> = p
            .jobs
            .iter()
            .filter_map(|j| match j {
                PrintJob::Label { label, .. } => {
                    assert!(!label.flush());
                    Some(label.title())
                }
                _ => None,
            })
            .collect();
        assert_eq!(names, ["M3", "M4", "M5"]);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("filled.mwb");
        project::save(&path, p).unwrap();
        assert_eq!(&project::open(&path).unwrap(), p);
        let mut file: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(file["version"], 13);
        file["version"] = json!(12);
        std::fs::write(&path, file.to_string()).unwrap();
        assert!(project::open(&path).is_err());
        h.undo();
        assert_eq!(h.project(), &before);
        for changed in [
            Design {
                width: 5,
                ..d.clone()
            },
            Design {
                bottom: 3,
                ..d.clone()
            },
        ] {
            h.set_rugged(changed, None).unwrap();
            let old = h.project().clone();
            assert!(Planner::interior().jobs(&old).is_err());
            assert!(h.queue_kit(true).is_err());
            assert_eq!(h.project(), &old);
        }
        h.queue_case().unwrap();
        assert_eq!(
            h.project().jobs.iter().map(PrintJob::copies).sum::<u16>(),
            5
        );
    }
    #[test]
    fn placement_matches_web_with_stack_thick_base_and_explosion() {
        let mut engine = Engine::default();
        let mut d = Design::default();
        let mut plan = d.blank_plan();
        plan.tiles.push(Tile::new(1, 2, plan.new_bin(2, 1)));
        let mut cache = Cache::default();
        let bins = cache.bins(plan.clone(), &mut engine, &|| false).unwrap();
        assert!(Arc::ptr_eq(
            &bins,
            &cache.bins(plan, &mut engine, &|| false).unwrap()
        ));
        let empty = Arc::new(Geometry::Solid(scad_engine::Mesh::default()));
        for (stack, base, part, z) in [
            (false, "minimal", Part::Open, 3.),
            (true, "minimal", Part::Closed, -0.4),
            (false, "thick", Part::Exploded, 19.4),
        ] {
            d.stack = stack;
            d.base = base.into();
            let g = d.with_bins(empty.clone(), &bins, part).unwrap();
            let Geometry::Solid(m) = g.as_ref() else {
                panic!()
            };
            let b = m.bounds().unwrap();
            for (v, want) in b.min.into_iter().zip([-83.75, -20.75, z]) {
                assert!((v - want).abs() < 0.01, "{v} vs {want}");
            }
        }
        assert!(d.with_bins(empty, &bins, Part::Base).is_err());
    }
}
