//! Only an explicit request for an immutable public GitHub file may reach the network.
use customizer_runtime::{Document, Overrides, dependencies};
use eframe::egui;
use std::{
    collections::{BTreeMap, VecDeque},
    io::Read,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

type Files = BTreeMap<String, Vec<u8>>;
pub type Opened = (Document, Overrides);
const LIMIT: usize = 50 * 1024 * 1024;

pub(super) fn parts(url: &str) -> Result<(String, &str), String> {
    let invalid = "Paste a GitHub file link with a full 40-character commit ID. Press Y on GitHub to create a permanent link.";
    let mut it = url
        .strip_prefix("https://github.com/")
        .ok_or(invalid)?
        .splitn(5, '/');
    let owner = it.next().ok_or(invalid)?;
    let repo = it.next().ok_or(invalid)?;
    let kind = it.next().ok_or(invalid)?;
    let revision = it.next().ok_or(invalid)?;
    let entry = it.next().ok_or(invalid)?;
    if url.len() > 2048
        || kind != "blob"
        || revision.len() != 40
        || !revision.bytes().all(|b| b.is_ascii_hexdigit())
        || [owner, repo].iter().any(|s| {
            s.is_empty()
                || s.starts_with('.')
                || !s
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
        })
        || entry.contains(['?', '#', '%', '\\'])
        || !entry.to_ascii_lowercase().ends_with(".scad")
    {
        return Err(invalid.into());
    }
    dependencies(entry, &[])?;
    Ok((
        format!("https://raw.githubusercontent.com/{owner}/{repo}/{revision}"),
        entry,
    ))
}

fn acquire(
    entry: &str,
    mut fetch: impl FnMut(&str, usize) -> Result<Vec<u8>, String>,
) -> Result<Files, String> {
    let mut pending = VecDeque::from([(entry.to_string(), 0)]);
    let mut files = Files::new();
    let mut remaining = LIMIT;
    while let Some((path, depth)) = pending.pop_front() {
        if files.contains_key(&path) {
            continue;
        }
        if files.len() >= 500 || depth > 32 {
            return Err("Model exceeds 500 files or 32 dependency levels.".into());
        }
        let data = fetch(&path, remaining).map_err(|e| format!("{path} · {e}"))?;
        remaining = remaining
            .checked_sub(data.len())
            .ok_or("Model exceeds 50 MiB.")?;
        for child in dependencies(&path, &data)? {
            if !files.contains_key(&child) && !pending.iter().any(|(p, _)| p == &child) {
                if pending.len() + files.len() >= 500 {
                    return Err("Too many dependencies.".into());
                }
                pending.push_back((child, depth + 1));
            }
        }
        files.insert(path, data);
    }
    Ok(files)
}

fn download(url: &str, saved: Option<&str>, stop: &AtomicBool) -> Result<Opened, String> {
    let (base, entry) = parts(url)?;
    let start = Instant::now();
    let agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .new_agent();
    let files = acquire(entry, |path, remaining| {
        if stop.load(Ordering::Acquire) || start.elapsed() > Duration::from_secs(75) {
            return Err("Download stopped.".into());
        }
        let mut encoded = String::new();
        for c in path.bytes() {
            if c.is_ascii_alphanumeric() || b"/-._~".contains(&c) {
                encoded.push(c as char);
            } else {
                use std::fmt::Write;
                write!(encoded, "%{c:02X}").unwrap();
            }
        }
        let mut response = agent.get(format!("{base}/{encoded}")).call().map_err(|e| {
            format!("Could not download this revision. Open a local copy instead. {e}")
        })?;
        if response.status().as_u16() != 200 {
            return Err("Expected a direct file response.".into());
        }
        let mut data = Vec::new();
        response
            .body_mut()
            .as_reader()
            .take(remaining as u64 + 1)
            .read_to_end(&mut data)
            .map_err(|e| e.to_string())?;
        Ok(data)
    })?;
    if stop.load(Ordering::Acquire) {
        return Err("Download cancelled.".into());
    }
    if let Some(saved) = saved {
        let opened = Document::reopen_files(files, saved)?;
        if opened.0.entry() != entry {
            return Err("Entry does not match the source link.".into());
        }
        Ok(opened)
    } else {
        Ok((Document::from_files(entry, files)?, Overrides::new()))
    }
}

pub struct Download {
    pub url: String,
    stop: Arc<AtomicBool>,
    pub result: mpsc::Receiver<Result<Opened, String>>,
}
impl Download {
    pub fn start(ctx: &egui::Context, url: String, saved: Option<String>) -> Result<Self, String> {
        parts(&url)?;
        let (tx, result) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let task = Self {
            url: url.clone(),
            stop: stop.clone(),
            result,
        };
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("customizer-download".into())
            .spawn(move || {
                let _ = tx.send(download(&url, saved.as_deref(), &stop));
                ctx.request_repaint();
            })
            .map_err(|e| e.to_string())?;
        Ok(task)
    }
}
impl Drop for Download {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const URL: &str = "https://github.com/MakerWorkbox/makerworkbox-scad/blob/779ee74e78acd800900d58c4691e2430d297b1ec/app/examples/files/parts-box.scad";
    #[test]
    fn only_immutable_links() {
        assert!(parts(URL).is_ok());
        for bad in [
            URL.replace("github.com", "localhost"),
            URL.replace("github.com", "token@github.com"),
            URL.replace("779ee74e78acd800900d58c4691e2430d297b1ec", "main"),
            URL.replace("app/", "../"),
            URL.replace("app/", "%2e%2e/"),
            URL.replace("app/", "?x="),
        ] {
            assert!(parts(&bad).is_err());
        }
    }
    #[test]
    fn nested_downloads_once() {
        let mut seen = Vec::new();
        let files = acquire("main.scad", |p, _| {
            seen.push(p.to_owned());
            Ok(match p {
                "main.scad" => b"include <lib/a.scad> use <lib/a.scad>".to_vec(),
                "lib/a.scad" => b"include <b.scad>".to_vec(),
                "lib/b.scad" => b"cube(1);".to_vec(),
                _ => panic!(),
            })
        })
        .unwrap();
        assert_eq!(seen, ["main.scad", "lib/a.scad", "lib/b.scad"]);
        assert_eq!(files.len(), 3);
    }
    #[test]
    #[ignore = "explicit public GitHub acquisition"]
    fn pinned_parts_box() {
        let stop = AtomicBool::new(false);
        let (d, mut v) = download(URL, None, &stop).unwrap();
        v.insert("width".into(), customizer_runtime::Literal::Number(72.));
        let saved = d.save(&v).unwrap();
        d.render(&v, true, &|| false).unwrap();
        let (again, values) = download(URL, Some(&saved), &stop).unwrap();
        assert_eq!(d.lock(), again.lock());
        assert_eq!(values, v);
        let rendered = again.render(&values, false, &|| false).unwrap();
        let bytes = customizer_runtime::export(&rendered, scad_engine::Format::ThreeMf).unwrap();
        assert!(bytes.starts_with(b"PK"));
        println!(
            "{} controls, {} bytes",
            again.parameters().len(),
            bytes.len()
        );
    }
}
