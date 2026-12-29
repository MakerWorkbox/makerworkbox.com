pub mod cabinet;
use crate::{
    baseplate::Baseplate,
    bin::Bin,
    layout::Layout,
    printer::Printer,
    queue::{self, Job},
};
use cabinet::Cabinet;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::Path,
};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileData {
    #[serde(default, skip_serializing_if = "Cabinet::standard")]
    cabinet: Cabinet,
    #[serde(skip_serializing_if = "Option::is_none")]
    accessory: Option<crate::labels::accessory::Design>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rugged: Option<crate::cases::Design>,
    #[serde(skip_serializing_if = "Option::is_none")]
    interior: Option<Layout>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sbc: Option<crate::sbc::Design>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bin_label: Option<crate::labels::Label>,
    #[serde(skip_serializing_if = "Option::is_none")]
    slot_labels: Option<SlotLabels>,
    #[serde(skip_serializing_if = "Option::is_none")]
    other_bin: Option<BinDraft>,
    version: u32,
    bin: Bin,
    #[serde(skip_serializing_if = "Option::is_none")]
    printer: Option<Printer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    jobs: Vec<Job>,
    #[serde(skip_serializing_if = "Option::is_none")]
    layout: Option<Layout>,
    #[serde(skip_serializing_if = "Option::is_none")]
    baseplate: Option<Baseplate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cuts: Option<crate::cuts::Design>,
    #[serde(skip_serializing_if = "Option::is_none")]
    other_cuts: Option<crate::cuts::Design>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    labels: Vec<crate::labels::Label>,
    #[serde(default, skip_serializing_if = "crate::labels::Defaults::standard")]
    label_defaults: crate::labels::Defaults,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BinDraft {
    bin: Bin,
    label: Option<crate::labels::Label>,
    #[serde(skip_serializing_if = "Option::is_none")]
    slots: Option<SlotLabels>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SlotLabels {
    pub individual: bool,
    pub paused: Option<crate::labels::Label>,
    pub designs: Vec<crate::labels::Label>,
}
fn check_slots(
    slots: Option<&SlotLabels>,
    base: Option<&crate::labels::Label>,
) -> Result<(), String> {
    if let Some(slots) = slots {
        if base.is_some() == slots.paused.is_some() || !(1..=100).contains(&slots.designs.len()) {
            return Err("Invalid bin label slots.".into());
        }
        if let Some(label) = &slots.paused {
            check_bin_label(label)?;
        }
        for label in &slots.designs {
            check_bin_label(label)?;
        }
    }
    Ok(())
}
impl BinDraft {
    fn validate(&self, active: &Bin) -> Result<(), String> {
        self.bin.validate()?;
        if self.bin.hf.is_some() == active.hf.is_some() {
            return Err("Expected one Gridfinity bin and one HF bin.".into());
        }
        check_slots(self.slots.as_ref(), self.label.as_ref())?;
        if let Some(label) = &self.label {
            check_bin_label(label)?;
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Project {
    pub cabinet: Cabinet,
    pub interior: Option<Layout>,
    pub rugged: Option<crate::cases::Design>,
    pub accessory: Option<crate::labels::accessory::Design>,
    pub bin: Bin,
    pub other_bin: Option<BinDraft>,
    pub sbc: Option<crate::sbc::Design>,
    pub bin_label: Option<crate::labels::Label>,
    pub slot_labels: Option<SlotLabels>,
    pub printer: Option<Printer>,
    pub jobs: Vec<Job>,
    pub layout: Layout,
    pub baseplate: Baseplate,
    pub cuts: Option<crate::cuts::Design>,
    pub other_cuts: Option<crate::cuts::Design>,
    pub label_defaults: crate::labels::Defaults,
    pub labels: Vec<crate::labels::Label>,
}

fn validate_cuts(
    first: Option<&crate::cuts::Design>,
    other: Option<&crate::cuts::Design>,
) -> Result<(), String> {
    if let Some(d) = first {
        d.validate()?;
    }
    if let Some(d) = other {
        if first.is_none_or(|a| a.job.linear() == d.job.linear()) {
            return Err("A combined cut project needs one linear and one panel plan.".into());
        }
        d.validate()?;
    }
    Ok(())
}
fn check_bin_label(label: &crate::labels::Label) -> Result<(), String> {
    if label.is_case() || label.qty != 1 {
        return Err("Choose a single snap label for the bin.".into());
    }
    label.validate()
}

fn require_case(plan: &Layout, has_case: bool) -> Result<(), String> {
    if !has_case {
        return Err("Case interior requires a case.".into());
    }
    crate::cases::interior::validate(plan)
}

fn plate_needs_v15(plate: Option<Baseplate>, jobs: &[Job]) -> bool {
    plate.is_some_and(|p| p.half_edges.contains(&true))
        || jobs.iter().any(|job| {
            matches!(job, Job::GridClick { gridclick, .. } if gridclick.plate.half_edges.contains(&true))
        })
}

const MAX_FILE: usize = 66 * 1024 * 1024;
fn bin_version(
    slots: Option<&SlotLabels>,
    bin: &Bin,
    other: &Option<BinDraft>,
    jobs: &[Job],
    layout: Option<&Layout>,
    interior: Option<&Layout>,
) -> u32 {
    let mut bins = std::iter::once(bin)
        .chain(other.iter().map(|d| &d.bin))
        .chain(jobs.iter().filter_map(|j| {
            if let Job::Bin { bin, .. } = j {
                Some(bin)
            } else {
                None
            }
        }))
        .chain(
            layout
                .into_iter()
                .chain(interior)
                .flat_map(|p| p.tiles.iter().map(|t| &t.bin)),
        );
    if bins.clone().any(|b| b.shape.is_some()) {
        return 22;
    }
    if layout.is_some_and(Layout::needs_v21) || bins.clone().any(|b| b.hf.is_some() && b.half[1]) {
        return 21;
    }
    if slots.is_some() || other.as_ref().is_some_and(|d| d.slots.is_some()) {
        return 19;
    }
    if bins.any(Bin::needs_v18) {
        return 18;
    }
    if bin.needs_v17()
        || other.as_ref().is_some_and(|d| d.bin.needs_v17())
        || jobs.iter().any(|j| j.bin().is_some_and(|b| b.needs_v17()))
        || layout.into_iter().chain(interior).any(Layout::needs_v17)
    {
        17
    } else {
        0
    }
}
pub fn open(path: &Path) -> Result<Project, String> {
    let mut data = Vec::new();
    File::open(path)
        .and_then(|f| f.take((MAX_FILE + 1) as u64).read_to_end(&mut data))
        .map_err(|e| e.to_string())?;
    if data.len() > MAX_FILE {
        return Err("This file is too large for a Maker Workbox project.".into());
    }
    let project: FileData =
        serde_json::from_slice(&data).map_err(|e| format!("Invalid Maker Workbox project. {e}"))?;
    let hf = project.layout.as_ref().is_some_and(|p| p.case.is_some())
        || project.bin.hf.is_some()
        || project
            .jobs
            .iter()
            .any(|j| j.bin().is_some_and(|b| b.hf.is_some()));
    let snapshots = project.jobs.iter().any(|j| matches!(j, Job::Scad { .. }));
    let grids = project
        .jobs
        .iter()
        .any(|j| matches!(j, Job::GridClick { .. }));
    validate_cuts(project.cuts.as_ref(), project.other_cuts.as_ref())?;
    crate::labels::validate(&project.labels)?;
    project.label_defaults.validate()?;
    if let Some(accessory) = project.accessory {
        accessory.validate()?;
    }
    if let Some(case) = &project.rugged {
        case.validate()?;
        case.verify_insert()?;
    }
    let fitted = project
        .rugged
        .as_ref()
        .is_some_and(|d| d.inserted().is_some());
    let linked = project
        .cuts
        .iter()
        .chain(&project.other_cuts)
        .any(|d| d.job.has_links());
    check_slots(project.slot_labels.as_ref(), project.bin_label.as_ref())?;
    let required_bin_version = bin_version(
        project.slot_labels.as_ref(),
        &project.bin,
        &project.other_bin,
        &project.jobs,
        project.layout.as_ref(),
        project.interior.as_ref(),
    );
    project.cabinet.validate()?;
    let required_bin_version = if project.cabinet.has_shapes() || required_bin_version == 22 {
        22
    } else if project.cabinet.needs_v21() {
        21
    } else if project.cabinet.standard() {
        required_bin_version
    } else {
        required_bin_version.max(20)
    };
    let advanced = required_bin_version != 0;
    if advanced
        || linked
        || project.other_cuts.is_some()
        || project.sbc.is_some()
        || project.bin_label.is_some()
        || project.other_bin.is_some()
        || project.layout.as_ref().is_some_and(Layout::needs_v15)
        || project.interior.as_ref().is_some_and(Layout::needs_v15)
        || plate_needs_v15(project.baseplate, &project.jobs)
    {
        if let Some(d) = &project.sbc {
            d.validate()?;
        }
        if let Some(label) = &project.bin_label {
            check_bin_label(label)?;
        }
        if let Some(other) = &project.other_bin {
            other.validate(&project.bin)?;
        }
        if advanced && project.version != required_bin_version {
            return Err(format!(
                "These settings require a version {required_bin_version} project."
            ));
        }
        if !advanced && linked && project.version != 16 {
            return Err("Linked stock requires a version 16 project.".into());
        }
        if !advanced && !linked && project.version != 15 {
            return Err("These project features require version 15 files.".into());
        }
        if let Some(plan) = &project.interior {
            require_case(plan, project.rugged.is_some())?;
        }
    } else if fitted {
        if project.version != 14 {
            return Err("Fitted nameplates require version 14 files.".into());
        }
        if let Some(plan) = &project.interior {
            crate::cases::interior::validate(plan)?;
        }
    } else if let Some(plan) = &project.interior {
        crate::cases::interior::validate(plan)?;
        if project.rugged.is_none() || project.version != 13 {
            return Err("Case interiors require a version 13 project with a case.".into());
        }
    } else if project.rugged.is_some() || project.jobs.iter().any(|j| matches!(j, Job::Case { .. }))
    {
        if project.version != 12 {
            return Err("Cases require version 12 files.".into());
        }
    } else if project.accessory.is_some() {
        if project.version != 11 {
            return Err("Label accessories require Maker Workbox version 11 files.".into());
        }
    } else if !project.label_defaults.standard()
        || !project.labels.is_empty()
        || project.jobs.iter().any(|j| matches!(j, Job::Label { .. }))
    {
        if project.version != 10 {
            return Err("Labels require Maker Workbox version 10 files.".into());
        }
    } else if project.cuts.is_some() {
        if project.version != 9 {
            return Err("Cut projects require Maker Workbox version 9 files.".into());
        }
    } else if grids != (project.version == 8)
        || (!grids && snapshots != (project.version == 7))
        || (!grids
            && !snapshots
            && (project.baseplate.is_some() != (project.version == 6)
                || (project.version != 6 && hf != (project.version == 5))
                || !matches!(
                    (
                        project.version,
                        project.printer.is_some(),
                        project.jobs.is_empty(),
                        project.layout.is_some()
                    ),
                    (1, false, true, false)
                        | (2, true, true, false)
                        | (3, _, false, false)
                        | (4, _, _, true)
                        | (5..=6, _, _, _)
                )))
    {
        return Err("Unsupported Maker Workbox project version.".into());
    }
    if let Some(p) = &project.printer {
        p.validate()?;
    }
    queue::validate(&project.jobs)?;
    let layout = project.layout.unwrap_or_default().into_current()?;
    let baseplate = project.baseplate.unwrap_or_default();
    baseplate.validate()?;
    Ok(Project {
        cabinet: project.cabinet,
        interior: project.interior.clone(),
        rugged: project.rugged.clone(),
        accessory: project.accessory,
        cuts: project.cuts,
        other_cuts: project.other_cuts,
        labels: project.labels,
        label_defaults: project.label_defaults,
        baseplate,
        layout,
        jobs: project.jobs,
        bin: project.bin.validate()?,
        sbc: project.sbc,
        bin_label: project.bin_label,
        slot_labels: project.slot_labels,
        other_bin: project.other_bin,
        printer: project.printer,
    })
}

pub fn save(path: &Path, project: &Project) -> Result<(), String> {
    write(path, &encode(project)?)
}

pub fn save_checked(path: &Path, project: &Project, before: Stamp) -> Result<Stamp, String> {
    let data = encode(project)?;
    write_with(path, before, |f| {
        f.write_all(&data).map_err(|e| e.to_string())
    })?;
    let after = stamp(path)?;
    let mut readback = Vec::new();
    File::open(path)
        .and_then(|f| f.take(data.len() as u64 + 1).read_to_end(&mut readback))
        .map_err(|e| e.to_string())?;
    if data != readback || stamp(path)? != after {
        return Err("The file changed while saving. Save a copy instead.".into());
    }
    Ok(after)
}

pub(crate) fn encode(project: &Project) -> Result<Vec<u8>, String> {
    if let Some(accessory) = project.accessory {
        accessory.validate()?;
    }
    if let Some(p) = &project.printer {
        p.validate()?;
    }
    queue::validate(&project.jobs)?;
    validate_cuts(project.cuts.as_ref(), project.other_cuts.as_ref())?;
    crate::labels::validate(&project.labels)?;
    project.label_defaults.validate()?;
    project.layout.validate()?;
    project.baseplate.validate()?;
    if let Some(d) = &project.rugged {
        d.validate()?;
        d.verify_insert()?;
    }
    check_slots(project.slot_labels.as_ref(), project.bin_label.as_ref())?;
    let required_bin_version = bin_version(
        project.slot_labels.as_ref(),
        &project.bin,
        &project.other_bin,
        &project.jobs,
        Some(&project.layout),
        project.interior.as_ref(),
    );
    project.cabinet.validate()?;
    let required_bin_version = if project.cabinet.has_shapes() || required_bin_version == 22 {
        22
    } else if project.cabinet.needs_v21() {
        21
    } else if project.cabinet.standard() {
        required_bin_version
    } else {
        required_bin_version.max(20)
    };
    let advanced = required_bin_version != 0;
    let has_plate = project.baseplate != Baseplate::default();
    let has_layout = project.layout != Layout::default();
    let data = serde_json::to_vec_pretty(&FileData {
        cabinet: project.cabinet.clone(),
        interior: project.interior.clone(),
        rugged: project.rugged.clone(),
        accessory: project.accessory,
        layout: has_layout.then(|| project.layout.clone()),
        jobs: project.jobs.clone(),
        baseplate: has_plate.then_some(project.baseplate),
        cuts: project.cuts.clone(),
        other_cuts: project.other_cuts.clone(),
        labels: project.labels.clone(),
        label_defaults: project.label_defaults.clone(),
        other_bin: project.other_bin.clone(),
        version: if advanced
            || project
                .cuts
                .iter()
                .chain(&project.other_cuts)
                .any(|d| d.job.has_links())
            || project.other_cuts.is_some()
            || project.sbc.is_some()
            || project.bin_label.is_some()
            || project.other_bin.is_some()
            || project.layout.needs_v15()
            || project.interior.as_ref().is_some_and(Layout::needs_v15)
            || plate_needs_v15(Some(project.baseplate), &project.jobs)
        {
            if let Some(d) = &project.sbc {
                d.validate()?;
            }
            if let Some(label) = &project.bin_label {
                check_bin_label(label)?;
            }
            if let Some(other) = &project.other_bin {
                other.validate(&project.bin)?;
            }
            if let Some(plan) = &project.interior {
                require_case(plan, project.rugged.is_some())?;
            }
            if advanced {
                required_bin_version
            } else if project
                .cuts
                .iter()
                .chain(&project.other_cuts)
                .any(|d| d.job.has_links())
            {
                16
            } else {
                15
            }
        } else if project
            .rugged
            .as_ref()
            .is_some_and(|d| d.inserted().is_some())
        {
            if let Some(plan) = &project.interior {
                crate::cases::interior::validate(plan)?;
            }
            14
        } else if let Some(plan) = &project.interior {
            crate::cases::interior::validate(plan)?;
            if project.rugged.is_none() {
                return Err("Case interior requires a case.".into());
            }
            13
        } else if project.rugged.is_some()
            || project.jobs.iter().any(|j| matches!(j, Job::Case { .. }))
        {
            12
        } else if project.accessory.is_some() {
            11
        } else if !project.label_defaults.standard()
            || !project.labels.is_empty()
            || project.jobs.iter().any(|j| matches!(j, Job::Label { .. }))
        {
            10
        } else if project.cuts.is_some() {
            9
        } else if project
            .jobs
            .iter()
            .any(|j| matches!(j, Job::GridClick { .. }))
        {
            8
        } else if project.jobs.iter().any(|j| matches!(j, Job::Scad { .. })) {
            7
        } else if has_plate {
            6
        } else if project.layout.case.is_some()
            || project.bin.hf.is_some()
            || project
                .jobs
                .iter()
                .any(|j| j.bin().is_some_and(|b| b.hf.is_some()))
        {
            5
        } else if has_layout {
            4
        } else if !project.jobs.is_empty() {
            3
        } else if project.printer.is_some() {
            2
        } else {
            1
        },
        bin: project.bin.validate()?,
        sbc: project.sbc.clone(),
        bin_label: project.bin_label.clone(),
        slot_labels: project.slot_labels.clone(),
        printer: project.printer.clone(),
    })
    .map_err(|e| e.to_string())?;
    if data.len() > MAX_FILE {
        return Err("Split the queue before saving this project.".into());
    }
    Ok(data)
}

pub fn write(path: &Path, data: &[u8]) -> Result<(), String> {
    write_with(path, stamp(path)?, |f| {
        f.write_all(data).map_err(|e| e.to_string())
    })
}

pub fn write_with(
    path: &Path,
    before: Stamp,
    write: impl FnOnce(&mut File) -> Result<(), String>,
) -> Result<(), String> {
    let mut staged = tempfile::NamedTempFile::new_in(path.parent().ok_or("Select a file.")?)
        .map_err(|e| e.to_string())?;
    write(staged.as_file_mut())?;
    staged.as_file().sync_all().map_err(|e| e.to_string())?;
    publish(staged, path, before)
}

pub type Stamp = Option<(std::time::SystemTime, u64)>;

pub fn stamp(path: &Path) -> Result<Stamp, String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() && !meta.permissions().readonly() => Ok(Some((
            meta.modified().map_err(|e| e.to_string())?,
            meta.len(),
        ))),
        Ok(_) => Err("Select a writable file.".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

fn publish(staged: tempfile::NamedTempFile, path: &Path, before: Stamp) -> Result<(), String> {
    if before.is_none() {
        staged.persist_noclobber(path).map_err(|e| e.to_string())?;
    } else {
        if stamp(path)? != before {
            return Err("The file changed during save. Save a copy instead.".into());
        }
        staged.persist(path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[derive(Default)]
pub struct History {
    current: Project,
    saved: Project,
    unsaved_copy: bool,
    undo: Vec<Project>,
    redo: Vec<Project>,
    revision: u64,
}

impl History {
    pub fn bin(&self) -> Bin {
        self.current.bin.clone()
    }
    pub fn bin_for_case(&self, case: Option<crate::hf::Case>) -> Bin {
        [
            Some(self.bin()),
            self.current.other_bin.as_ref().map(|b| b.bin.clone()),
        ]
        .into_iter()
        .flatten()
        .find(|b| b.hf.map(|h| h.case) == case)
        .unwrap_or_else(|| case.map_or_else(Bin::default, crate::hf::Case::bin))
    }
    pub fn choose_bin_system(&mut self, hf: bool) -> Result<(), String> {
        if self.bin().hf.is_some() == hf {
            return Ok(());
        }
        let next = self
            .current
            .other_bin
            .as_ref()
            .map(|other| other.bin.clone())
            .unwrap_or_else(|| {
                if hf {
                    crate::hf::Case::Medium.bin()
                } else {
                    Bin::default()
                }
            });
        self.edit(self.revision, next)
    }
    pub fn project(&self) -> &Project {
        &self.current
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn dirty(&self) -> bool {
        self.unsaved_copy || self.current != self.saved
    }
    pub fn mark_saved(&mut self) {
        self.unsaved_copy = false;
        self.saved = self.current.clone();
    }
    pub fn require_save(&mut self) {
        self.unsaved_copy = true;
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn load(&mut self, bin: Project) {
        *self = Self {
            current: bin.clone(),
            saved: bin,
            revision: self.revision + 1,
            ..Default::default()
        };
    }
    pub fn edit(&mut self, expected: u64, next: Bin) -> Result<(), String> {
        if expected != self.revision {
            return Err("The bin changed. Refresh before editing.".into());
        }
        let mut project = self.current.clone();
        project.bin = next.validate()?;
        if next.hf.is_some() != self.bin().hf.is_some() {
            let old = BinDraft {
                bin: self.bin(),
                label: project.bin_label.take(),
                slots: project.slot_labels.take(),
            };
            if let Some(other) = project.other_bin.replace(old) {
                project.bin_label = other.label;
                project.slot_labels = other.slots;
            }
        }
        self.commit(project);
        Ok(())
    }
    pub fn set_printer(&mut self, printer: Option<Printer>) -> Result<(), String> {
        if let Some(p) = &printer {
            p.validate()?;
        }
        self.commit(Project {
            printer,
            ..self.current.clone()
        });
        Ok(())
    }
    pub fn set_jobs(&mut self, jobs: Vec<Job>) -> Result<(), String> {
        queue::validate(&jobs)?;
        self.commit(Project {
            jobs,
            ..self.current.clone()
        });
        Ok(())
    }
    pub fn set_interior(&mut self, plan: Layout) -> Result<(), String> {
        crate::cases::interior::validate(&plan)?;
        let mut next = self.current.clone();
        next.rugged.get_or_insert_with(Default::default);
        next.interior = Some(plan);
        self.commit(next);
        Ok(())
    }
    pub fn build_case(&mut self) -> Result<(), String> {
        let (case, plan) = self
            .current
            .rugged
            .clone()
            .unwrap_or_default()
            .around(&self.current.layout)?;
        self.commit(Project {
            rugged: Some(case),
            interior: Some(plan),
            ..self.current.clone()
        });
        Ok(())
    }
    pub(crate) fn set_sbc(&mut self, d: crate::sbc::Design) -> Result<(), String> {
        d.validate()?;
        self.commit(Project {
            sbc: Some(d),
            ..self.current.clone()
        });
        Ok(())
    }
    pub(crate) fn set_bin_label(
        &mut self,
        label: Option<crate::labels::Label>,
    ) -> Result<(), String> {
        if let Some(l) = &label {
            check_bin_label(l)?;
        }
        let mut slot_labels = self.current.slot_labels.clone();
        if let Some(slots) = &mut slot_labels {
            slots.paused = if label.is_none() {
                self.current
                    .bin_label
                    .clone()
                    .or_else(|| slots.paused.clone())
            } else {
                None
            };
        }
        self.commit(Project {
            slot_labels,
            bin_label: label,
            ..self.current.clone()
        });
        Ok(())
    }

    pub(crate) fn set_slots(&mut self, slots: SlotLabels) -> Result<(), String> {
        check_slots(Some(&slots), self.current.bin_label.as_ref())?;
        self.commit(Project {
            slot_labels: Some(slots),
            ..self.current.clone()
        });
        Ok(())
    }

    pub(crate) fn queue_bin(&mut self) -> Result<(), String> {
        let mut jobs = self.current.jobs.clone();
        let bin = self.bin();
        Job::add(
            &mut jobs,
            Job::Bin {
                bin: bin.clone(),
                copies: 1,
            },
        );
        if bin.finish.label == crate::bin::Label::Snap && self.current.bin_label.is_some() {
            for (i, label) in crate::labels::Label::bin_designs(&self.current)?
                .into_iter()
                .enumerate()
            {
                if !label.marked() {
                    return Err(format!(
                        "Add text or a symbol to label {} before queueing.",
                        i + 1
                    ));
                }
                Job::add(
                    &mut jobs,
                    Job::Label {
                        label: Box::new(label),
                        copies: 1,
                    },
                );
            }
        }
        self.set_jobs(jobs)
    }

    pub fn queue_case(&mut self) -> Result<(), String> {
        self.queue_kit(false)
    }
    pub fn queue_kit(&mut self, contents: bool) -> Result<(), String> {
        let mut next = self.current.clone();
        let case = next.rugged.get_or_insert_with(Default::default);
        case.verify_insert()?;
        for j in case.queue_parts() {
            Job::add(&mut next.jobs, j);
        }
        next.printer
            .get_or_insert_with(crate::baseplate::default_printer);
        if contents {
            crate::cases::interior::add_contents(&mut next)?;
        }
        queue::validate(&next.jobs)?;
        self.commit(next);
        Ok(())
    }
    pub fn queue_baseplate(&mut self, selected: Option<usize>, peel: bool) -> Result<(), String> {
        let mut next = self.current.clone();
        let printer = next
            .printer
            .get_or_insert_with(crate::baseplate::default_printer);
        printer.validate()?;
        if !peel && printer.height < 4. {
            return Err("GridClick bodies need at least 4 mm of build height.".into());
        }
        let bed = crate::baseplate::bed(Some(printer));
        let mut parts = next.baseplate.plan(bed)?;
        parts.retain(|s| selected.is_none_or(|id| s.id == id));
        if parts.is_empty() || parts.len() > 576 {
            return Err("Select a segment or queue up to 576 parts.".into());
        }
        for part in parts {
            let gridclick = queue::GridPart {
                plate: next.baseplate,
                bed,
                segment: part.id,
                peel: peel.then_some(printer.layer),
            };
            Job::add(
                &mut next.jobs,
                Job::GridClick {
                    gridclick,
                    copies: 1,
                },
            );
        }
        queue::validate(&next.jobs)?;
        self.commit(next);
        Ok(())
    }
    pub fn baseplate_from_layout(&mut self) -> Result<(), String> {
        let layout = &self.current.layout;
        if layout.case.is_some() {
            return Err("Select a Gridfinity drawer to copy its size.".into());
        }
        layout.check_plate_borders()?;
        let plate = Baseplate {
            size: [layout.width, layout.depth],
            alignment: layout.alignment,
            half_edges: layout.half_edges,
            ..self.current.baseplate
        };
        plate.plan(crate::baseplate::bed(self.current.printer.as_ref()))?;
        self.set_baseplate(plate)
    }

    pub fn layout_from_baseplate(&mut self) -> Result<(), String> {
        let mut layout = self.current.layout.clone();
        if layout.case.is_some() {
            return Err("Select a Gridfinity drawer to use a baseplate.".into());
        }
        let plate = self.current.baseplate;
        [layout.width, layout.depth] = plate.size;
        layout.alignment = plate.alignment;
        layout.half_edges = plate.half_edges;
        layout.validate()?;
        layout.check_plate_borders()?;
        self.set_layout(layout)
    }

    pub fn set_baseplate(&mut self, baseplate: Baseplate) -> Result<(), String> {
        baseplate.validate()?;
        self.commit(Project {
            baseplate,
            ..self.current.clone()
        });
        Ok(())
    }
    pub(crate) fn design_nameplate(&mut self, symbol: bool) -> Result<usize, String> {
        let mut next = self.current.clone();
        let d = next.rugged.get_or_insert_with(Default::default);
        let printer = next
            .printer
            .get_or_insert_with(crate::baseplate::default_printer);
        let mut label = d.draft(&next.label_defaults, printer.ams)?;
        if symbol {
            label = label.with_symbol();
        }
        if let Some(index) = next.labels.iter().position(|l| l == &label) {
            return Ok(index);
        }
        if next.labels.iter().any(|l| l.id == label.id) {
            label.id = uuid::Uuid::new_v4().to_string();
        }
        let index = next.labels.len();
        next.labels.push(label);
        crate::labels::validate(&next.labels)?;
        self.commit(next);
        Ok(index)
    }
    pub(crate) fn apply_nameplate(&mut self, label: crate::labels::Label) -> Result<(), String> {
        let mut d = self
            .current
            .rugged
            .clone()
            .ok_or("Open the matching case first.")?;
        d.apply(label)?;
        self.set_rugged(d, None)
    }
    pub fn set_rugged(
        &mut self,
        design: crate::cases::Design,
        drag_revision: Option<u64>,
    ) -> Result<(), String> {
        design.validate()?;
        if drag_revision == Some(self.revision)
            && self.current.rugged.is_some()
            && !self.undo.is_empty()
        {
            self.current.rugged = Some(design);
            self.revision += 1;
        } else {
            self.commit(Project {
                rugged: Some(design),
                ..self.current.clone()
            });
        }
        Ok(())
    }
    pub fn set_accessory(
        &mut self,
        design: crate::labels::accessory::Design,
        drag_revision: Option<u64>,
    ) -> Result<(), String> {
        design.validate()?;
        if drag_revision == Some(self.revision)
            && self.current.accessory.is_some()
            && !self.undo.is_empty()
        {
            self.current.accessory = Some(design);
            self.revision += 1;
        } else {
            self.commit(Project {
                accessory: Some(design),
                ..self.current.clone()
            });
        }
        Ok(())
    }
    pub fn set_labels(
        &mut self,
        labels: Vec<crate::labels::Label>,
        label_defaults: crate::labels::Defaults,
    ) -> Result<(), String> {
        crate::labels::validate(&labels)?;
        label_defaults.validate()?;
        self.commit(Project {
            labels,
            label_defaults,
            ..self.current.clone()
        });
        Ok(())
    }
    pub fn remove_cuts(&mut self, linear: bool) {
        let mut next = self.current.clone();
        if next.cuts.as_ref().is_some_and(|d| d.job.linear() == linear) {
            next.cuts = next.other_cuts.take();
        } else if next
            .other_cuts
            .as_ref()
            .is_some_and(|d| d.job.linear() == linear)
        {
            next.other_cuts = None;
        } else {
            return;
        }
        self.commit(next);
    }
    pub fn set_cuts(&mut self, cuts: crate::cuts::Design) -> Result<(), String> {
        cuts.validate()?;
        self.commit(Project {
            other_cuts: self
                .current
                .cuts
                .iter()
                .chain(&self.current.other_cuts)
                .find(|d| d.job.linear() != cuts.job.linear())
                .cloned(),
            cuts: Some(cuts),
            ..self.current.clone()
        });
        Ok(())
    }
    pub fn set_layout(&mut self, layout: Layout) -> Result<(), String> {
        layout.validate()?;
        self.commit(Project {
            layout,
            ..self.current.clone()
        });
        Ok(())
    }
    fn commit(&mut self, next: Project) {
        if next != self.current {
            self.undo.push(self.current.clone());
            self.redo.clear();
            self.current = next;
            self.revision += 1;
        }
    }
    pub fn undo(&mut self) {
        if let Some(previous) = self.undo.pop() {
            self.redo.push(self.current.clone());
            self.current = previous;
            self.revision += 1;
        }
    }
    pub fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(self.current.clone());
            self.current = next;
            self.revision += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn home_resumes_bin_systems_within_one_project() {
        let mut h = History::default();
        h.edit(h.revision(), Bin::web_preset()).unwrap();
        let revision = h.revision();
        h.choose_bin_system(false).unwrap();
        assert_eq!(revision, h.revision());
        h.choose_bin_system(true).unwrap();
        let large = crate::hf::Case::Large.bin();
        h.edit(h.revision(), large.clone()).unwrap();
        h.choose_bin_system(false).unwrap();
        assert_eq!(h.bin(), Bin::web_preset());
        h.choose_bin_system(true).unwrap();
        assert_eq!(h.bin(), large);
        h.undo();
        assert_eq!(h.bin(), Bin::web_preset());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("both.mwb");
        save(&path, h.project()).unwrap();
        h.load(open(&path).unwrap());
        assert_eq!(h.bin_for_case(Some(crate::hf::Case::Large)), large);
        assert_eq!(h.bin_for_case(None), Bin::web_preset());
        h.choose_bin_system(true).unwrap();
        assert_eq!(h.bin(), large);
        h.choose_bin_system(false).unwrap();
        assert_eq!(h.bin(), Bin::web_preset());
        h.load(Project::default());
        h.choose_bin_system(true).unwrap();
        assert_eq!(h.bin(), crate::hf::Case::Medium.bin());
    }
    #[test]
    fn sync_drawer_and_plate_preserves_bins_and_settings() {
        let mut h = History::default();
        let layout = Layout::example();
        h.set_layout(layout.clone()).unwrap();
        h.layout_from_baseplate().unwrap();
        let synced = &h.project().layout;
        assert_eq!(synced.regions()[0].origin, [14.75, 28.5]);
        assert_eq!(synced.tiles, layout.tiles);
        assert_eq!(synced.height, layout.height);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("aligned.mwb");
        save(&path, h.project()).unwrap();
        assert_eq!(&open(&path).unwrap(), h.project());
        h.undo();
        assert_eq!(h.project().layout, layout);

        let plate = Baseplate {
            radius: 3.,
            joints: false,
            ..Default::default()
        };
        h.set_baseplate(plate).unwrap();
        let edges = Layout {
            width: 130.,
            depth: 110.,
            half_edges: [true, true, false, true],
            alignment: [0.5, 0.],
            ..Default::default()
        };
        h.set_layout(edges.clone()).unwrap();
        h.baseplate_from_layout().unwrap();
        assert_eq!(
            h.project().baseplate,
            Baseplate {
                size: [130., 110.],
                half_edges: edges.half_edges,
                ..plate
            }
        );
        h.set_layout(Layout::default()).unwrap();
        h.layout_from_baseplate().unwrap();
        assert_eq!(h.project().layout, edges);
        assert_eq!(h.project().layout.regions()[0].origin, [23., 26.]);
        h.queue_baseplate(None, false).unwrap();
        h.set_layout(Layout::default()).unwrap();
        h.set_baseplate(Baseplate::default()).unwrap();
        save(&path, h.project()).unwrap();
        let file: FileData = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(file.version, 15);
        assert_eq!(&open(&path).unwrap(), h.project());
    }

    #[test]
    fn sync_rejects_clipped_bins_oversize_grids_and_hf_without_changes() {
        let mut h = History::default();
        h.set_layout(Layout::example()).unwrap();
        for size in [[84., 84.], [1050., 420.]] {
            h.set_baseplate(Baseplate {
                size,
                ..Default::default()
            })
            .unwrap();
            let revision = h.revision();
            assert!(h.layout_from_baseplate().is_err());
            assert_eq!(h.revision(), revision);
            assert_eq!(h.project().layout, Layout::example());
        }
        h.set_layout(Layout::hf_example()).unwrap();
        let revision = h.revision();
        assert!(h.baseplate_from_layout().is_err());
        assert!(h.layout_from_baseplate().is_err());
        assert_eq!(h.revision(), revision);
    }

    #[test]
    fn half_cell_layout_round_trip() {
        let mut p = Project::default();
        p.layout.half_edges = [true, false, false, true];
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("edges.mwb");
        save(&path, &p).unwrap();
        let file: FileData = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(file.version, 15);
        assert_eq!(open(&path).unwrap(), p);
    }
    #[test]
    fn keep_concurrent_writes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bin.mwb");
        for existing in [false, true] {
            if existing {
                fs::write(&path, b"old").unwrap();
            }
            let before = stamp(&path).unwrap();
            let staged = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
            fs::write(&path, b"new contents").unwrap();
            assert!(publish(staged, &path, before).is_err());
            assert_eq!(fs::read(&path).unwrap(), b"new contents");
        }
    }
    #[test]
    fn reject_stale_commands_after_undo() {
        let mut h = History::default();
        let next = Bin {
            width: 3,
            ..h.bin()
        };
        h.edit(0, next.clone()).unwrap();
        assert!(h.dirty());
        h.undo();
        assert!(!h.dirty());
        assert!(h.edit(0, next.clone()).is_err());
        h.redo();
        assert_eq!(h.bin(), next);
        h.mark_saved();
        assert!(!h.dirty());
        h.load(Project::default());
        assert!(!h.can_undo() && !h.can_redo());
    }

    #[test]
    fn round_trip_and_reject_newer_version() {
        let dir = std::env::temp_dir().join(format!("workbox-bin-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("Tray ①.mwb");
        let bin = Bin {
            depth: 5,
            ..Default::default()
        };
        let original = Project {
            bin: bin.clone(),
            ..Default::default()
        };
        save(&path, &original).unwrap();
        assert_eq!(open(&path), Ok(original.clone()));
        assert!(
            save(
                &path,
                &Project {
                    bin: Bin {
                        depth: 0,
                        ..bin.clone()
                    },
                    ..Default::default()
                }
            )
            .is_err()
        );
        assert_eq!(open(&path), Ok(original.clone()));
        let mut history = History::default();
        history.load(original.clone());
        let mut p = crate::printer::MODELS[0].clone();
        p.name = "Atelier ①".into();
        history.set_printer(Some(p.clone())).unwrap();
        assert!(history.dirty());
        save(&path, history.project()).unwrap();
        assert_eq!(&open(&path).unwrap(), history.project());
        history.undo();
        assert_eq!(history.project(), &original);
        history.redo();
        assert_eq!(history.project().printer, Some(p.clone()));
        p.width = 0.;
        assert!(history.set_printer(Some(p.clone())).is_err());
        for (version, printer) in [(3, None), (2, None), (2, Some(p))] {
            let bytes = serde_json::to_vec(&FileData {
                cabinet: Cabinet::default(),
                version,
                sbc: None,
                bin_label: None,
                slot_labels: None,
                other_bin: None,
                interior: None,
                rugged: None,
                accessory: None,
                cuts: None,
                other_cuts: None,
                labels: vec![],
                label_defaults: Default::default(),
                baseplate: None,
                layout: None,
                jobs: vec![],
                bin: bin.clone(),
                printer,
            })
            .unwrap();
            write(&path, &bytes).unwrap();
            assert!(open(&path).is_err());
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
