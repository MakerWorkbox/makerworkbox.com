//! One locked slot per document. A crash releases its lock but leaves the last complete snapshot.
use super::*;
use std::{
    fs::File,
    thread::JoinHandle,
    time::{Duration, Instant},
};

struct Slot {
    path: PathBuf,
    lock: File,
    worker: Option<JoinHandle<Result<(), String>>>,
}
impl Slot {
    fn claim(path: PathBuf) -> Result<Self, String> {
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path.with_extension("lock"))
            .map_err(|e| e.to_string())?;
        lock.try_lock()
            .map_err(|_| "Another window is using this recovery copy.")?;
        Ok(Self {
            path,
            lock,
            worker: None,
        })
    }
    fn finish(&mut self) -> Result<(), String> {
        if let Some(worker) = self.worker.take() {
            worker
                .join()
                .map_err(|_| "Couldn’t finish the recovery copy.")??;
        }
        Ok(())
    }
    fn discard(mut self) {
        let _ = self.finish();
        let _ = fs::remove_file(&self.path);
        drop(self.lock);
        let _ = fs::remove_file(self.path.with_extension("lock"));
    }
}
#[derive(Default)]
pub(super) struct Recovery {
    slot: Option<Slot>,
    seen: Option<u64>,
    due: Option<Instant>,
    available: Vec<PathBuf>,
}
impl Recovery {
    pub fn scan(root: &Path) -> Self {
        let mut available = Vec::new();
        if let Ok(entries) = fs::read_dir(root.join("recovery")) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().is_some_and(|e| e == "mwb")
                    && entry.file_type().is_ok_and(|t| t.is_file())
                    && Slot::claim(path.clone()).is_ok()
                {
                    available.push(path);
                }
            }
        }
        available.sort_by_cached_key(|p| {
            std::cmp::Reverse(fs::metadata(p).and_then(|m| m.modified()).ok())
        });
        Self {
            available,
            ..Default::default()
        }
    }
    pub fn menu(&self, ui: &mut Ui) -> Option<Action> {
        if self.available.is_empty() {
            return None;
        }
        let mut action = None;
        ui.menu_button(format!("Recover ({})", self.available.len()), |ui| {
            ui.weak("Open an unsaved copy");
            for path in &self.available {
                if ui.button(title(path)).clicked() {
                    action = Some(Action::Recover(path.clone()));
                    ui.close();
                }
            }
        });
        action
    }
    pub fn restore(&mut self, path: PathBuf) -> Result<Project, String> {
        let slot = Slot::claim(path)?;
        let p = project::open(&slot.path)?;
        self.clear();
        self.available.retain(|a| a != &slot.path);
        self.slot = Some(slot);
        Ok(p)
    }
    pub fn clear(&mut self) {
        if let Some(s) = self.slot.take() {
            s.discard();
        }
        self.seen = None;
        self.due = None;
    }
    pub fn retry(&mut self, ctx: &Context) {
        let delay = Duration::from_secs(60);
        self.due = Some(Instant::now() + delay);
        ctx.request_repaint_after(delay);
    }
    pub fn tick(
        &mut self,
        ctx: &Context,
        root: &Path,
        name: &str,
        history: &project::History,
    ) -> Result<(), String> {
        if !history.dirty() {
            self.clear();
            return Ok(());
        }
        let now = Instant::now();
        if self.seen != Some(history.revision()) {
            self.seen = Some(history.revision());
            self.due.get_or_insert(now + Duration::from_secs(4));
        }
        if let Some(s) = &mut self.slot
            && let Some(worker) = &s.worker
        {
            if !worker.is_finished() {
                ctx.request_repaint_after(Duration::from_millis(300));
                return Ok(());
            }
            s.finish()?;
        }
        let Some(due) = self.due else {
            return Ok(());
        };
        if now < due {
            ctx.request_repaint_after(due - now);
            return Ok(());
        }
        self.due = None;
        if self.slot.is_none() {
            let folder = root.join("recovery");
            fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
            let name: String = name
                .chars()
                .take(40)
                .map(|c| {
                    if c.is_alphanumeric() || c == '-' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            self.slot = Some(Slot::claim(
                folder.join(format!("{name}-{}.mwb", uuid::Uuid::new_v4())),
            )?);
        }
        let slot = self.slot.as_mut().unwrap();
        let p = history.project().clone();
        let path = slot.path.clone();
        slot.worker = Some(std::thread::spawn(move || project::save(&path, &p)));
        ctx.request_repaint_after(Duration::from_millis(300));
        Ok(())
    }
}
#[test]
fn restart_recovers_offline_without_exposing_live_sessions() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let mut recovery = Recovery::scan(dir);
    let mut history = project::History::default();
    let mut b = history.bin();
    b.width = 5;
    history.edit(0, b).unwrap();
    recovery.due = Some(Instant::now());
    recovery
        .tick(&Context::default(), dir, "Drawer", &history)
        .unwrap();
    recovery.slot.as_mut().unwrap().finish().unwrap();
    assert!(Recovery::scan(dir).available.is_empty());
    drop(recovery);
    let mut next = Recovery::scan(dir);
    assert_eq!(next.available.len(), 1);
    let copy = next.restore(next.available[0].clone()).unwrap();
    assert_eq!(&copy, history.project());
    assert!(Recovery::scan(dir).available.is_empty());
    next.clear();
    assert!(Recovery::scan(dir).available.is_empty());
}
