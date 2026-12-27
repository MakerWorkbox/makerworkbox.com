//! Assemble the same virtual file set as apps/sbc/package.mjs, without extracting paths.
use super::*;
use std::{
    io::{Cursor, Write},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
        mpsc,
    },
    time::Duration,
};

const BUILDER: &str = "SBC_Case_Builder";
const FRAMEWORK: &str = "SBC_Model_Framework";
const SOURCES: [(&str, &str); 2] = [
    (BUILDER, "f2d30c4cf1445dd433df64a7e227613c10fc5a6a"),
    (FRAMEWORK, "64d1d48bb469f93eed2c2c59d5366614d7167796"),
];

#[derive(Default)]
struct Progress {
    bytes: AtomicUsize,
    stop: AtomicBool,
}
impl Progress {
    fn check(&self) -> Result<(), String> {
        if self.stop.load(Relaxed) {
            Err("Download canceled.".into())
        } else {
            Ok(())
        }
    }
}
pub(super) struct Download {
    progress: Arc<Progress>,
    result: mpsc::Receiver<Result<MemoryFiles, String>>,
}
impl Download {
    pub fn start() -> Result<Self, String> {
        let path = cache_path().ok_or("The local data folder is unavailable.")?;
        let progress = Arc::new(Progress::default());
        let worker = progress.clone();
        let (tx, result) = mpsc::channel();
        std::thread::Builder::new()
            .name("sbc-download".into())
            .spawn(move || {
                let _ = tx.send(install(&path, &worker));
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { progress, result })
    }
    pub fn mib(&self) -> f64 {
        self.progress.bytes.load(Relaxed) as f64 / 1048576.
    }
    pub fn poll(&self) -> Option<Result<MemoryFiles, String>> {
        match self.result.try_recv() {
            Ok(r) => Some(r),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Err("Download interrupted. Try again.".into())),
        }
    }
}
impl Drop for Download {
    fn drop(&mut self) {
        self.progress.stop.store(true, Relaxed);
    }
}

fn install(path: &Path, progress: &Progress) -> Result<MemoryFiles, String> {
    let agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .new_agent();
    let mut files = BTreeMap::new();
    let mut sources =
        "SBC Case Builder and SBC Model Framework by Edward A. Kisiel. GPL v3 or later.".to_owned();
    for (repo, rev) in SOURCES {
        progress.check()?;
        sources.push_str(&format!("\nhttps://github.com/hominoids/{repo}/tree/{rev}"));
        let mut response = agent
            .get(format!(
                "https://codeload.github.com/hominoids/{repo}/zip/{rev}"
            ))
            .call()
            .map_err(|e| format!("Couldn't download {repo} from GitHub. {e}"))?;
        if response.status().as_u16() != 200 {
            return Err("GitHub didn't return the requested archive.".into());
        }
        let mut reader = response.body_mut().as_reader();
        let mut bytes = Vec::new();
        let mut buf = [0; 32768];
        loop {
            progress.check()?;
            let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            if bytes.len() + n > 48 * 1024 * 1024 {
                return Err("GitHub archive exceeds 48 MiB.".into());
            }
            bytes.extend_from_slice(&buf[..n]);
            progress.bytes.fetch_add(n, Relaxed);
        }
        collect(&mut files, repo, rev, bytes)?;
    }
    let dxf = files
        .get("SBC_Model_Framework/lib/heatsinks/rpi5_oem.dxf")
        .ok_or("Missing heatsink profile.")?
        .clone();
    files.insert(
        "SBC_Model_Framework/lib/lib/heatsinks/rpi5_oem.dxf".into(),
        dxf,
    );
    files.insert("SOURCES.txt".into(), sources.into_bytes());
    publish(path, files, progress)
}

fn collect(
    files: &mut BTreeMap<String, Vec<u8>>,
    repo: &str,
    rev: &str,
    bytes: Vec<u8>,
) -> Result<(), String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let root = format!("{repo}-{rev}/");
    let mut left = 8 * 1024 * 1024 - files.values().map(Vec::len).sum::<usize>();
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let raw = entry.name().map_err(|e| e.to_string())?;
        let name = raw
            .strip_prefix(&root)
            .ok_or("Unexpected GitHub revision.")?;
        let lower = name.to_ascii_lowercase();
        if !lower.ends_with(".scad")
            && !lower.ends_with(".cfg")
            && !lower.ends_with(".dxf")
            && lower.rsplit('/').next() != Some("license")
        {
            continue;
        }
        let key = if repo == FRAMEWORK {
            format!("{repo}/{name}")
        } else {
            name.to_string()
        };
        let mut data = Vec::new();
        entry
            .take(left as u64 + 1)
            .read_to_end(&mut data)
            .map_err(|e| e.to_string())?;
        left = left
            .checked_sub(data.len())
            .ok_or("Board library exceeds 8 MiB.")?;
        if files.len() >= 92 || files.insert(key, data).is_some() {
            return Err("Unexpected board library entries.".into());
        }
    }
    Ok(())
}

fn publish(
    path: &Path,
    files: BTreeMap<String, Vec<u8>>,
    progress: &Progress,
) -> Result<MemoryFiles, String> {
    progress.check()?;
    let dir = path.parent().ok_or("Invalid library folder.")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipWriter::new(&mut tmp);
    for (name, bytes) in files {
        zip.start_file(
            name,
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored),
        )
        .map_err(|e| e.to_string())?;
        zip.write_all(&bytes).map_err(|e| e.to_string())?;
    }
    zip.finish().map_err(|e| e.to_string())?;
    let verified = library(tmp.path())?;
    progress.check()?;
    tmp.persist(path)
        .map_err(|e| format!("Couldn't save the library for offline use. {e}"))?;
    Ok(verified)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_or_canceled_download_preserves_cache() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("boards.zip");
        std::fs::write(&path, b"existing").unwrap();
        let progress = Progress::default();
        let files = (0..94).map(|i| (i.to_string(), vec![1])).collect();
        assert!(publish(&path, files, &progress).is_err());
        progress.stop.store(true, Relaxed);
        assert!(install(&path, &progress).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"existing");
    }
    #[test]
    #[ignore = "downloads the pinned GitHub sources"]
    fn github_offline_render() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("boards.zip");
        install(&path, &Progress::default()).unwrap();
        let files = first_verified([dir.path().join("obsolete.zip"), path])
            .unwrap()
            .unwrap();
        let g = Design::default()
            .render(&mut Engine::default(), &files, &|| false)
            .unwrap();
        assert!(matches!(g.as_ref(),Geometry::Solid(m) if !m.triangles.is_empty()));
    }
}
