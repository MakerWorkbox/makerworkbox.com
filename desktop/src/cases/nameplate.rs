use super::*;
use crate::labels::{Defaults, Label};

#[derive(Debug, Clone, Copy)]
pub(super) struct Holder {
    size: [f64; 2],
    y: f64,
    z: f64,
}

impl Holder {
    pub(super) fn parse(values: &str) -> Option<Self> {
        let mut fields = values
            .split(", ")
            .map(|v| v.parse::<f64>().ok().filter(|n| n.is_finite()));
        let mut next = || fields.next().flatten();
        Some(Self {
            size: [next()?, next()?],
            y: next()?,
            z: next()?,
        })
    }
    pub(super) fn check(self, label: &Label) -> Result<(), String> {
        label.validate()?;
        let [w, h, _] = label.size();
        if !label.is_case()
            || (self.size[0] - w).abs() > 0.0001
            || (self.size[1] - h).abs() > 0.0001
        {
            return Err(format!(
                "The holder needs a {} × {} mm nameplate. Choose Design in Labels from this case.",
                self.size[0], self.size[1]
            ));
        }
        Ok(())
    }
    pub(super) fn mount(self, mesh: &mut scad_engine::Mesh) {
        // Same quarter turn and centered origin as _box_label_placement(label=true).
        for v in &mut mesh.vertices {
            let [x, y, z] = *v;
            *v = [
                x - self.size[0] / 2.,
                self.y - z,
                self.z + y - self.size[1] / 2.,
            ];
        }
        mesh.surfaces = None;
    }
}
impl Design {
    fn holder(&self) -> Result<Holder, String> {
        if !self.label() {
            return Err("Enable the slide-in holder on a case at least three cells wide.".into());
        }
        self.generate(&mut Engine::default(), None, 0, true, &|| false)?
            .2
            .ok_or_else(|| "Could not measure the nameplate holder.".into())
    }
    pub(crate) fn inserted(&self) -> Option<&Label> {
        self.insert.as_deref()
    }
    pub(crate) fn verify_insert(&self) -> Result<(), String> {
        if let Some(label) = self.inserted() {
            self.holder()?.check(label)?;
        }
        Ok(())
    }
    pub(crate) fn draft(&self, defaults: &Defaults, ams: bool) -> Result<Label, String> {
        if let Some(label) = self.inserted() {
            return Ok(label.clone());
        }
        defaults.nameplate(self.holder()?.size, self.text.trim(), self.size, ams)
    }
    pub(crate) fn apply(&mut self, mut label: Label) -> Result<(), String> {
        self.holder()?.check(&label)?;
        label.qty = 1;
        self.insert = Some(Box::new(label));
        Ok(())
    }
    pub(crate) fn detach_changed(&mut self, old: &Self) -> bool {
        if self.insert.is_some()
            && (self.base != old.base
                || self.width != old.width
                || self.bottom != old.bottom
                || self.handle != old.handle
                || self.label != old.label
                || self.latch != old.latch
                || self.screw != old.screw
                || self.depth != old.depth
                || self.lid != old.lid
                || self.grip != old.grip
                || self.stack != old.stack
                || self.corners != old.corners)
        {
            self.insert = None;
            true
        } else {
            false
        }
    }
    pub(super) fn artwork(
        &self,
        engine: &mut Engine,
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Result<scad_engine::Mesh, String> {
        let label = self.inserted().ok_or("Choose a nameplate.")?;
        let mut parts = label.render(engine, cancel)?.into_iter();
        let mut mesh = parts.next().ok_or("Empty nameplate.")?;
        for part in parts {
            mesh.append(&part);
        }
        Ok(mesh)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_holder_and_icon() {
        let mut d = Design::default();
        let h = d.holder().unwrap();
        assert_eq!(h.size, [168.2, 12.3]);
        let label = d.draft(&Defaults::default(), true).unwrap().with_symbol();
        assert_eq!(label.size(), [168.2, 12.3, 2.]);
        d.apply(label).unwrap();
        let mut e = Engine::default();
        for part in [Part::Label, Part::Closed, Part::Open] {
            let g = d.render(&mut e, part, 120, true, &|| false).unwrap();
            let Geometry::Solid(m) = g.as_ref() else {
                panic!()
            };
            let b = m.bounds().unwrap();
            if part == Part::Label {
                let size = b.size();
                for (v, w) in size.into_iter().zip([168.2, 12.3, 2.]) {
                    assert!((v - w).abs() < 0.001);
                }
                assert!(m.colors.contains(&scad_engine::Color(0x333333ff)));
            } else {
                let plate = d.artwork(&mut e, &|| false).unwrap();
                let mounted = &m.vertices[m.vertices.len() - plate.vertices.len()..];
                for (v, p) in mounted.iter().zip(plate.vertices.iter()) {
                    assert!((v[1] - h.y + p[2]).abs() < 1e-6);
                    assert!((v[2] - h.z - p[1] + 6.15).abs() < 1e-6);
                }
            }
        }
    }
}
#[cfg(test)]
mod lifecycle {
    use super::*;
    use crate::{
        project::{self, History},
        queue::{Batch, Bed, Job},
    };
    use scad_engine::Format;
    use std::io::{Cursor, Read};
    #[test]
    fn applied_insert_survives_edits_save_and_queue() {
        let mut h = History::default();
        let index = h.design_nameplate(true).unwrap();
        let original = h.project().labels[index].clone();
        let mut json = serde_json::to_value(&original).unwrap();
        json["surface"] = json!("emboss");
        let raised: Label = serde_json::from_value(json).unwrap();
        h.apply_nameplate(raised.clone()).unwrap();
        let second = h.design_nameplate(false).unwrap();
        assert_ne!(index, second);
        assert!(!h.project().labels[second].flush());
        assert!(h.project().labels[index].flush());
        h.apply_nameplate(original.clone()).unwrap();
        h.undo();
        assert_eq!(
            h.project().rugged.as_ref().unwrap().inserted(),
            Some(&raised)
        );
        h.redo();
        let mut printer = crate::baseplate::default_printer();
        printer.depth = 280.;
        printer.width = 300.;
        printer.preset.clear();
        h.set_printer(Some(printer)).unwrap();
        h.queue_case().unwrap();
        let p = h.project();
        let jobs = &p.jobs;
        assert_eq!(
            jobs.iter()
                .filter(|j| matches!(j,Job::Label{label,..} if label.is_case()))
                .count(),
            1
        );
        assert!(!jobs.iter().any(|j| matches!(
            j,
            Job::Case {
                part: Part::Label,
                ..
            }
        )));
        let batch = Batch::build(
            &mut Engine::default(),
            jobs.clone(),
            Bed::new(p.printer.as_ref()),
            &|| false,
        )
        .unwrap();
        assert!(batch.count() >= 3);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("case.mwb");
        project::save(&file, p).unwrap();
        assert_eq!(&project::open(&file).unwrap(), p);
        let mut raw: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(raw["version"], 14);
        raw["rugged"]["insert"]["nameplate"]["width"] = json!(30.);
        std::fs::write(&file, raw.to_string()).unwrap();
        assert!(project::open(&file).is_err());
        let mut resized = p.rugged.clone().unwrap();
        resized.base = "thick".into();
        assert!(resized.detach_changed(p.rugged.as_ref().unwrap()));
        resized.width = 5;
        h.set_rugged(resized, None).unwrap();
        assert!(h.apply_nameplate(original).is_err());
        assert!(h.project().rugged.as_ref().unwrap().inserted().is_none());
        assert!(h.project().labels[index].is_case());
        h.undo();
        assert!(h.project().rugged.as_ref().unwrap().inserted().is_some());
    }
    #[test]
    fn kit_and_single_exports_keep_nameplate_materials() {
        let mut d = Design::default();
        let printer = crate::baseplate::default_printer();
        let mut engine = Engine::default();
        for ams in [true, false] {
            d.insert = None;
            let label = d.draft(&Defaults::default(), ams).unwrap().with_symbol();
            assert_eq!(label.flush(), ams);
            d.apply(label).unwrap();
            let g = d
                .render(&mut engine, Part::Label, 0, true, &|| false)
                .unwrap();
            assert_eq!(
                d.encode(Part::Label, &g, Format::StlBinary, &printer)
                    .is_err(),
                ams
            );
            let single = d
                .encode(Part::Label, &g, Format::ThreeMf, &printer)
                .unwrap();
            let mut kit = zip::ZipArchive::new(Cursor::new(d.kit(&printer).unwrap())).unwrap();
            let mut data = vec![];
            kit.by_name("label.3mf")
                .unwrap()
                .read_to_end(&mut data)
                .unwrap();
            let xml = |buf| {
                let mut z = zip::ZipArchive::new(Cursor::new(buf)).unwrap();
                let mut model = String::new();
                z.by_name("3D/3dmodel.model")
                    .unwrap()
                    .read_to_string(&mut model)
                    .unwrap();
                model
            };
            let model = xml(data);
            assert_eq!(model, xml(single));
            assert_eq!(model.matches("<mesh>").count(), if ams { 2 } else { 1 });
            assert!(model.contains("Tool kit"));
        }
    }
}
