//! Guided desktop controls for the referenced SBC Case Builder library.
//! The user's source archive stays outside the application and project.
use scad_engine::{Engine, Geometry, MemoryFiles, MessageKind};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};
mod download;
mod ui;
pub use ui::Workbench;

const BOARDS: [(&str, &str, f64, f64, f64); 5] = [
    ("rpi4b", "Raspberry Pi 4 B", 91., 62., 18.),
    ("rpi5", "Raspberry Pi 5", 91., 62., 18.),
    ("rpizero2w", "Raspberry Pi Zero 2 W", 71., 36., 16.),
    ("nodemcu-32s", "NodeMCU ESP-32S", 54.26, 31.4, 5.),
    ("rak19007", "RAK WisBlock RAK19007", 66., 36., 9.),
];
const PARTS: [(&str, &str); 4] = [
    ("platter", "Both halves · print layout"),
    ("bottom", "Base only"),
    ("top", "Lid only"),
    ("assembly", "Open assembly · preview only"),
];
const SIDES: [&str; 5] = [
    "None · height only",
    "Front (+Y)",
    "Rear (−Y)",
    "Left (−X)",
    "Right (+X)",
];

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Design {
    board: usize,
    part: usize,
    layers: Vec<Layer>,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Layer {
    label: String,
    rise: f64,
    side: usize,
    across: f64,
    up: f64,
    width: f64,
    height: f64,
}
impl Default for Layer {
    fn default() -> Self {
        Self {
            label: String::new(),
            rise: 10.,
            side: 0,
            across: 20.,
            up: 12.,
            width: 16.,
            height: 8.,
        }
    }
}

const LIBRARY_HASH: &str = "177dda470b1bc70bef4038c5eda15647e935cb51257ce3069b9948ebcc4402b7";
fn cache_path() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| {
        d.join("MakerWorkbox")
            .join("sbc")
            .join(format!("{LIBRARY_HASH}.zip"))
    })
}
pub(crate) fn local_library() -> Option<Result<MemoryFiles, String>> {
    let mut paths = Vec::new();
    if let Some(p) = std::env::var_os("MWB_SBC_ARCHIVE") {
        paths.push(PathBuf::from(p));
    }
    paths.extend(cache_path().filter(|p| p.is_file()));
    if cfg!(debug_assertions) {
        for path in ["target/boards.zip", "../dist/bins/enclosures/boards.zip"] {
            let p = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
            if p.is_file() {
                paths.push(p);
            }
        }
    }
    paths.extend(
        dirs::data_local_dir()
            .map(|d| d.join("MakerWorkbox").join("boards.zip"))
            .filter(|p| p.is_file()),
    );
    first_verified(paths)
}

// An obsolete override must not mask a verified offline download.
fn first_verified(paths: impl IntoIterator<Item = PathBuf>) -> Option<Result<MemoryFiles, String>> {
    let mut failure = None;
    for path in paths {
        match library(&path) {
            Ok(files) => return Some(Ok(files)),
            Err(e) => {
                failure.get_or_insert(e);
            }
        }
    }
    failure.map(Err)
}

fn library(path: &Path) -> Result<MemoryFiles, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    if file.metadata().map_err(|e| e.to_string())?.len() > 8 * 1024 * 1024 {
        return Err("Choose a boards.zip under 8 MiB.".into());
    }
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    if zip.len() != 94 {
        return Err("Choose the supported SBC Case Builder archive.".into());
    }
    let mut files = BTreeMap::new();
    let mut left = 8 * 1024 * 1024;
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let key = entry.name().map_err(|e| e.to_string())?.to_string();
        let mut data = Vec::new();
        entry
            .take(left + 1)
            .read_to_end(&mut data)
            .map_err(|e| e.to_string())?;
        left = left
            .checked_sub(data.len() as u64)
            .ok_or("The board library exceeds 8 MiB.")?;
        if files.insert(key, data).is_some() {
            return Err("Duplicate board library entry.".into());
        }
    }
    // Hash the file set independently of ZIP timestamps, compression, and order.
    let mut digest = Sha256::new();
    let mut result = MemoryFiles::default();
    for (name, bytes) in files {
        digest.update(name.as_bytes());
        digest.update([0]);
        digest.update(Sha256::digest(&bytes));
        result.insert(&name, bytes);
    }
    let hash = digest
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    if hash != LIBRARY_HASH {
        return Err("The board library differs from the supported revision. Check boards.zip and its source versions.".into());
    }
    Ok(result)
}
impl Design {
    pub fn validate(&self) -> Result<(), String> {
        self.program().map(drop)
    }
    fn program(&self) -> Result<String, String> {
        let &(id, _, w, d, h) = BOARDS.get(self.board).ok_or("Select a board.")?;
        let part = PARTS.get(self.part).ok_or("Select a part.")?.0;
        if self.layers.len() > 8 {
            return Err("Use up to eight layers.".into());
        }
        let mut extra = 0.;
        let mut ports = Vec::new();
        for (i, l) in self.layers.iter().enumerate() {
            if l.side >= SIDES.len()
                || l.label.chars().count() > 48
                || l.label.chars().any(char::is_control)
                || ![l.rise, l.across, l.up, l.width, l.height]
                    .iter()
                    .all(|v| (0.0..=100.).contains(v))
            {
                return Err(format!("Check layer {}.", i + 1));
            }
            extra += l.rise;
            if l.side == 0 {
                continue;
            }
            let limit = if l.side <= 2 { w } else { d };
            if l.width < 1.
                || l.height < 1.
                || l.across - l.width / 2. < 4.
                || l.across + l.width / 2. > limit - 4.
                || l.up - l.height / 2. < 1.
                || l.up + l.height / 2. > h + extra - 3.
            {
                return Err(format!(
                    "Layer {} needs 4 mm at the corners, 1 mm above the seam and 3 mm below the top.",
                    i + 1
                ));
            }
            ports.push([(l.side - 1) as f64, l.across, l.up, l.width, l.height]);
        }
        if extra > 300. {
            return Err("Keep total added height at or below 300 mm.".into());
        }
        Ok(format!(
            "include <sbc_case_builder.scad>\nsbc_model={id:?};\ncase_offset_tz={extra};\noutput_part={part:?};\nopenings={ports:?};\n{}",
            include_str!("sbc/enclosure.scad")
        ))
    }
    pub fn render(
        &self,
        engine: &mut Engine,
        library: &MemoryFiles,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<Arc<Geometry>, String> {
        let mut files = library.clone();
        files.insert("enclosure.scad", self.program()?.into_bytes());
        let result = engine.render(&scad_engine::Job {
            path: "enclosure.scad",
            files: &files,
            overrides: &[],
            options: Default::default(),
            cancelled,
        });
        if let Some(line) = result
            .log()
            .find(|l| matches!(l.kind, MessageKind::Warning | MessageKind::Error))
        {
            return Err(line.text);
        }
        if result.aborted || result.has_errors() {
            return Err("SBC case generation stopped.".into());
        }
        let g = result.rendered.geometry.ok_or("No enclosure geometry.")?;
        let Geometry::Solid(m) = g.as_ref() else {
            return Err("Expected a solid enclosure.".into());
        };
        if m.triangles.is_empty() || self.part != 3 && !m.is_closed() {
            return Err("Check the openings. The enclosure has an open surface.".into());
        }
        Ok(g)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn enclosure_project_round_trip() {
        use crate::project::{History, open, save};
        let mut history = History::default();
        let design = Design {
            board: 1,
            part: 2,
            layers: vec![Layer {
                side: 1,
                ..Default::default()
            }],
        };
        history.set_sbc(design.clone()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("board.mwb");
        save(&path, history.project()).unwrap();
        assert_eq!(open(&path).unwrap().sbc, Some(design));
        history.undo();
        assert!(history.project().sbc.is_none());
    }
    #[test]
    fn openings_follow_board_and_layer_limits() {
        let mut d = Design::default();
        d.layers.push(Layer {
            side: 1,
            ..Default::default()
        });
        d.validate().unwrap();
        d.layers[0].across = 4.;
        assert!(d.validate().is_err());
        d.layers[0].side = 0;
        d.validate().unwrap();
        d.layers = vec![Layer::default(); 9];
        assert!(d.validate().is_err());
    }
    #[test]
    #[ignore = "requires the pinned local boards.zip"]
    fn render_board_catalog() {
        let files = local_library().unwrap().unwrap();
        let mut engine = Engine::default();
        for board in 0..BOARDS.len() {
            let volume = |part, engine: &mut Engine| {
                let d = Design {
                    board,
                    part,
                    ..Default::default()
                };
                let g = d
                    .render(engine, &files, &|| false)
                    .unwrap_or_else(|e| panic!("{board}/{part}: {e}"));
                let Geometry::Solid(m) = g.as_ref() else {
                    panic!()
                };
                m.volume()
            };
            let plate = volume(0, &mut engine);
            assert!((plate - volume(1, &mut engine) - volume(2, &mut engine)).abs() < 0.001);
            assert!(volume(3, &mut engine) > plate);
        }
    }
}
