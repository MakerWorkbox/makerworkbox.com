//! Local and in-memory SCAD documents. Source acquisition and UI state belong to the host.

mod local;
mod parameters;
mod source;

pub use scad_engine::syntax::customizer::{Literal, Parameter, Widget};
use scad_engine::{
    Engine, FileSource, Format, Geometry, Job, MemoryFiles, MessageKind, Options, Outcome,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use source::Source;
pub use source::dependencies;
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, OnceLock},
};

pub type Overrides = BTreeMap<String, Literal>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolutionLock {
    pub files: BTreeMap<String, String>,
    pub engine: String,
    pub schema: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Design {
    version: u32,
    entry: String,
    lock: ResolutionLock,
    overrides: BTreeMap<String, Value>,
    defaults: BTreeMap<String, Value>,
}

#[derive(Clone, Debug)]
pub struct Document {
    entry: String,
    lock: ResolutionLock,
    parameters: Vec<Parameter>,
    files: MemoryFiles,
}

fn digest(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut digest = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        write!(&mut digest, "{byte:02x}").expect("String accepts formatted output");
    }
    digest
}

impl Document {
    pub fn open(root: &Path, entry: &str) -> Result<Self, String> {
        Self::open_with_buffers(root, entry, BTreeMap::new())
    }

    /// Resolve reachable dependencies against the open editor tabs first, then the project folder.
    pub fn open_with_buffers(
        root: &Path,
        entry: &str,
        buffers: BTreeMap<String, &[u8]>,
    ) -> Result<Self, String> {
        let root = root
            .canonicalize()
            .map_err(|e| format!("Reconnect the source folder: {e}"))?;
        source::load(Source::Local(&root, buffers), entry)
    }

    pub fn from_files(entry: &str, files: BTreeMap<String, Vec<u8>>) -> Result<Self, String> {
        source::load(Source::Snapshot(files), entry)
    }

    pub fn entry(&self) -> &str {
        &self.entry
    }

    pub fn lock(&self) -> &ResolutionLock {
        &self.lock
    }

    pub fn parameters(&self) -> &[Parameter] {
        &self.parameters
    }

    pub fn validate(&self, values: &Overrides) -> Result<(), String> {
        parameters::validate(&self.parameters, values)
    }

    fn defaults(&self) -> BTreeMap<String, Value> {
        self.parameters
            .iter()
            .map(|p| (p.name.clone(), parameters::typed(&p.default)))
            .collect()
    }

    pub fn save(&self, values: &Overrides) -> Result<String, String> {
        self.validate(values)?;
        serde_json::to_string_pretty(&Design {
            version: 1,
            entry: self.entry.clone(),
            lock: self.lock.clone(),
            defaults: self.defaults(),
            overrides: values
                .iter()
                .map(|(name, value)| (name.clone(), parameters::typed(value)))
                .collect(),
        })
        .map_err(|e| e.to_string())
    }

    pub fn reopen(root: &Path, json: &str) -> Result<(Self, Overrides), String> {
        Self::restore(json, |entry| Self::open(root, entry))
    }

    pub fn reopen_files(
        files: BTreeMap<String, Vec<u8>>,
        json: &str,
    ) -> Result<(Self, Overrides), String> {
        Self::restore(json, |entry| Self::from_files(entry, files))
    }

    fn restore(
        json: &str,
        load: impl FnOnce(&str) -> Result<Self, String>,
    ) -> Result<(Self, Overrides), String> {
        let design: Design =
            serde_json::from_str(json).map_err(|e| format!("Invalid SCAD design: {e}"))?;
        if design.version != 1 {
            return Err(format!(
                "Unsupported SCAD design version {}",
                design.version
            ));
        }
        let doc = load(&design.entry)?;
        if let Some(path) = design
            .lock
            .files
            .keys()
            .chain(doc.lock.files.keys())
            .find(|p| design.lock.files.get(*p) != doc.lock.files.get(*p))
        {
            return Err(format!(
                "Source changed: {path}. Reconnect the saved revision."
            ));
        }
        if doc.lock != design.lock || doc.defaults() != design.defaults {
            return Err("Engine or parameter schema changed. Reconnect the saved revision.".into());
        }
        let mut values = Overrides::new();
        for (name, value) in design.overrides {
            values.insert(name, parameters::decode(value)?);
        }
        doc.validate(&values)?;
        Ok((doc, values))
    }

    /// Run against the pinned bytes only. The host should dispatch this on a worker
    /// and discard stale results. The engine polls cancellation during evaluation and meshing.
    pub fn render(
        &self,
        values: &Overrides,
        preview: bool,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<Outcome, String> {
        self.validate(values)?;
        let overrides: Vec<_> = values
            .iter()
            .map(|(name, value)| (name.clone(), parameters::literal(value)))
            .collect();
        let files = CheckedFiles {
            files: &self.files,
            missing: OnceLock::new(),
        };
        // Browser workers enforce the deadline from the host and terminate stalled jobs.
        #[cfg(not(target_arch = "wasm32"))]
        let started = std::time::Instant::now();
        #[cfg(not(target_arch = "wasm32"))]
        let expired = || started.elapsed() >= std::time::Duration::from_secs(90);
        #[cfg(target_arch = "wasm32")]
        let expired = || false;
        let stop = || cancelled() || expired() || files.missing.get().is_some();
        if stop() {
            return Err("Render cancelled".into());
        }
        let mut engine = Engine::default();
        for path in self.lock.files.keys().filter(|path| source::is_font(path)) {
            let data = self
                .files
                .read(path)
                .ok_or_else(|| format!("Missing font {path}"))?;
            if engine.fonts_mut().add(data.to_vec()) == 0 {
                return Err(format!("Invalid font {path}"));
            }
        }
        let outcome = engine.render(&Job {
            path: &self.entry,
            files: &files,
            overrides: &overrides,
            options: Options {
                preview,
                ..Options::default()
            },
            cancelled: &stop,
        });
        if let Some(path) = files.missing.get() {
            return Err(format!("{} needs an unpinned file: {path}", self.entry));
        }
        if expired() {
            return Err("Render exceeded 90 seconds".into());
        }
        if cancelled() {
            return Err("Render cancelled".into());
        }
        geometry(&outcome)?;
        Ok(outcome)
    }
}

// A missing import is normally only a warning and can leave a printable partial solid.
struct CheckedFiles<'a> {
    files: &'a MemoryFiles,
    missing: OnceLock<String>,
}

impl FileSource for CheckedFiles<'_> {
    fn read(&self, path: &str) -> Option<Arc<[u8]>> {
        let bytes = self.files.read(path);
        if bytes.is_none() {
            self.missing.get_or_init(|| path.into());
        }
        bytes
    }
}

fn geometry(outcome: &Outcome) -> Result<&Geometry, String> {
    for message in &outcome.messages {
        if message.kind == MessageKind::Error
            || (message.kind == MessageKind::Warning
                && ["Can't open import", "Can't import", "Can't read"]
                    .iter()
                    .any(|prefix| message.text.starts_with(prefix)))
        {
            return Err(message.render(&outcome.program));
        }
    }
    if outcome.aborted || outcome.rendered.cancelled {
        return Err("Render stopped before completion".into());
    }
    outcome
        .rendered
        .geometry
        .as_deref()
        .filter(|g| !g.is_empty())
        .ok_or_else(|| "The model produced no geometry".into())
}

/// Export the host's current final render in a format appropriate for its dimension.
pub fn export(outcome: &Outcome, format: Format) -> Result<Vec<u8>, String> {
    match geometry(outcome)? {
        Geometry::Flat(shape) => scad_engine::write_shape(shape, format),
        Geometry::Solid(mesh) => scad_engine::write_mesh(mesh, format),
    }
    .ok_or_else(|| "Choose a format that matches the model dimension".into())
}
