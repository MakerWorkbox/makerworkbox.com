//! Saw profiles use the Cut Optimizer v1 exchange format, including on disk.
use super::*;
use crate::project;
use std::{
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
};
use uuid::Uuid;
#[cfg(test)]
mod tests;
mod ui;
const LIMIT: usize = 200_000;
const KIND: &str = "cutcraft-tool-library";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Blade {
    id: String,
    name: String,
    kerf: f64,
}
impl Blade {
    fn apply(&self, s: &mut Settings) {
        s.blade_profile_id = Some(self.id.clone());
        s.kerf = self.kerf;
    }
    fn matches(&self, s: &Settings) -> bool {
        s.blade_profile_id.as_ref() == Some(&self.id) && self.kerf == s.kerf
    }
}

#[derive(Deserialize)]
struct Exchange {
    version: u8,
    #[serde(rename = "type")]
    kind: String,
    profiles: Vec<Blade>,
}
fn validate(mut profiles: Vec<Blade>) -> Result<Vec<Blade>, String> {
    if profiles.len() > 100 {
        return Err("A library can contain up to 100 profiles.".into());
    }
    let mut ids = HashSet::new();
    for b in &mut profiles {
        if b.id.is_empty() || !ids.insert(b.id.clone()) {
            return Err("Give each profile a unique ID.".into());
        }
        if b.name.trim().is_empty() || b.name.encode_utf16().count() > 100 {
            return Err("Enter a blade name up to 100 characters long.".into());
        }
        b.name = b.name.trim().to_owned();
        if !(b.kerf > 0. && b.kerf <= 50.) {
            return Err("Enter a kerf greater than 0 and at most 50 mm.".into());
        }
    }
    Ok(profiles)
}
fn read(path: &Path) -> Result<Vec<Blade>, String> {
    let mut data = vec![];
    File::open(path)
        .and_then(|f| f.take((LIMIT + 1) as u64).read_to_end(&mut data))
        .map_err(|e| e.to_string())?;
    if data.len() > LIMIT {
        return Err("Choose a profile file up to 200 KB.".into());
    }
    let file: Exchange =
        serde_json::from_slice(&data).map_err(|e| format!("Invalid blade library. {e}"))?;
    if file.version != 1 || file.kind != KIND {
        return Err("Choose a version 1 Cut Optimizer tool library.".into());
    }
    validate(file.profiles)
}
fn encode(profiles: &[Blade]) -> Result<Vec<u8>, String> {
    let data =
        serde_json::to_vec(&serde_json::json!({"version":1,"type":KIND,"profiles":profiles}))
            .map_err(|e| e.to_string())?;
    if data.len() > LIMIT {
        return Err("The combined library exceeds 200 KB.".into());
    }
    Ok(data)
}
#[derive(Default)]
struct Draft {
    editing: Option<String>,
    name: String,
    width: String,
    error: Option<String>,
}
pub struct Blades {
    path: Option<PathBuf>,
    profiles: Vec<Blade>,
    draft: Option<Draft>,
    load_error: Option<String>,
}
impl Blades {
    pub fn local() -> Self {
        Self::load(dirs::config_dir().map(|dir| dir.join("MakerWorkbox/Desktop/cuts/blades.json")))
    }
    fn load(path: Option<PathBuf>) -> Self {
        let mut b = Self {
            path,
            profiles: vec![],
            draft: None,
            load_error: None,
        };
        if let Err(e) = b.reload() {
            b.load_error = Some(e);
        }
        b
    }
    fn reload(&mut self) -> Result<(), String> {
        let path = self
            .path
            .as_ref()
            .ok_or("No configuration folder is available.")?;
        self.profiles = if path.try_exists().map_err(|e| e.to_string())? {
            read(path)?
        } else {
            vec![]
        };
        self.load_error = None;
        Ok(())
    }
    fn commit(&mut self, profiles: Vec<Blade>) -> Result<(), String> {
        if let Some(e) = &self.load_error {
            return Err(e.clone());
        }
        let profiles = validate(profiles)?;
        let data = encode(&profiles)?;
        let path = self.path.as_ref().ok_or("No profile path.")?;
        std::fs::create_dir_all(path.parent().ok_or("No profile folder.")?)
            .map_err(|e| e.to_string())?;
        let stamp = project::stamp(path)?;
        let saved = if stamp.is_some() { read(path)? } else { vec![] };
        if saved != self.profiles {
            return Err(
                "The blade library changed in another window. Reload profiles and try again."
                    .into(),
            );
        }
        project::write_with(path, stamp, |f| {
            f.write_all(&data).map_err(|e| e.to_string())
        })?;
        self.profiles = profiles;
        Ok(())
    }
    fn import(&mut self, path: &Path) -> Result<(), String> {
        let mut next = self.profiles.clone();
        for mut b in read(path)? {
            // Compare against the pre-import library. Two matching blades in the
            // same file may each be referenced by their own project ID.
            if self
                .profiles
                .iter()
                .any(|p| p.name == b.name && p.kerf == b.kerf)
            {
                continue;
            }
            if next.iter().any(|p| p.id == b.id) {
                b.id = Uuid::new_v4().to_string();
            }
            next.push(b);
        }
        self.commit(next)
    }
    fn save(&mut self, d: &Draft, job: &Job) -> Result<(), String> {
        let mut next = self.profiles.clone();
        let kerf = if let Some(b) = next
            .iter()
            .find(|b| Some(&b.id) == d.editing.as_ref() && job.dim(b.kerf) == d.width)
        {
            b.kerf
        } else if d.editing.is_none() && d.width == job.dim(job.settings.kerf) {
            job.settings.kerf
        } else {
            parse_dimension(&d.width, job.scale())?
        };
        if let Some(id) = &d.editing {
            let b = next
                .iter_mut()
                .find(|b| &b.id == id)
                .ok_or("Select a profile to edit.")?;
            b.name = d.name.clone();
            b.kerf = kerf;
        } else {
            next.push(Blade {
                id: Uuid::new_v4().to_string(),
                name: d.name.clone(),
                kerf,
            });
        }
        self.commit(next)
    }
}

pub(super) fn parse_dimension(text: &str, scale: f64) -> Result<f64, String> {
    let text = text.trim().to_ascii_lowercase();
    let (n, factor) = [
        ("mm", 1.),
        ("cm", 10.),
        ("m", 1000.),
        ("inches", 25.4),
        ("inch", 25.4),
        ("in", 25.4),
        ("″", 25.4),
        ("\"", 25.4),
    ]
    .iter()
    .find_map(|(suffix, f)| text.strip_suffix(suffix).map(|v| (v.trim(), *f)))
    .unwrap_or((&text, scale));
    let invalid = "Enter a decimal or fraction such as 1.6 mm or 1/16 in.";
    let integer = |n: &str| n.parse::<u64>().map(|n| n as f64).map_err(|_| invalid);
    let value = if let Some((left, right)) = n.split_once('/') {
        let pieces: Vec<_> = left.split_whitespace().collect();
        let (whole, num) = match pieces.as_slice() {
            [num] => (0., integer(num)?),
            [whole, num] => (integer(whole)?, integer(num)?),
            _ => return Err(invalid.into()),
        };
        let den = integer(right.trim())?;
        if den == 0. {
            return Err("The denominator cannot be zero.".into());
        }
        whole + num / den
    } else {
        if !n
            .trim_start_matches('+')
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.')
        {
            return Err(invalid.into());
        }
        n.parse::<f64>().map_err(|_| invalid)?
    };
    let mm = value * factor;
    if !(0.0..=1e6).contains(&mm) {
        return Err("Enter a dimension between 0 and 1,000,000 mm.".into());
    }
    Ok(mm)
}
