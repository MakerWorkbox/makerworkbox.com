use super::*;
use std::sync::Arc;

// The active drawer uses the original project fields. Only inactive drawers
// need snapshots, shared across undo entries until the next edit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Drawer {
    layout: Layout,
    baseplate: Baseplate,
    rugged: Option<crate::cases::Design>,
    interior: Option<Layout>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cabinet {
    pub active: String,
    stored: Vec<(String, Arc<Drawer>)>,
}
impl Default for Cabinet {
    fn default() -> Self {
        Self {
            active: "Drawer 1".into(),
            stored: Vec::new(),
        }
    }
}
impl Cabinet {
    pub(super) fn standard(&self) -> bool {
        self == &Self::default()
    }
    /// The project version that covers every stored drawer and the open designs.
    pub(super) fn version(&self, open: u32) -> u32 {
        let mut bins = self
            .stored
            .iter()
            .flat_map(|(_, d)| d.layout.tiles.iter().map(|t| &t.bin));
        let stored = if bins.clone().any(|b| b.hf.is_some_and(Hf::needs_v23)) {
            23
        } else if bins.any(|b| b.shape.is_some()) {
            22
        } else if self.stored.iter().any(|(_, d)| d.layout.needs_v21()) {
            21
        } else if self.standard() {
            0
        } else {
            20
        };
        open.max(stored)
    }
    pub fn others(&self) -> impl Iterator<Item = (&str, usize)> {
        self.stored.iter().map(|(n, d)| {
            (
                n.as_str(),
                d.layout.tiles.len() + d.interior.as_ref().map_or(0, |p| p.tiles.len()),
            )
        })
    }
    fn check_names(&self) -> Result<(), String> {
        let mut names = std::collections::HashSet::new();
        for n in self.stored.iter().map(|(key, _)| key).chain([&self.active]) {
            if n.trim().is_empty()
                || n.trim() != n
                || n.chars().count() > 80
                || n.chars().any(char::is_control)
            {
                return Err("Enter a drawer name of 1 to 80 characters.".into());
            }
            if !names.insert(n.to_lowercase()) {
                return Err("Choose a different drawer name.".into());
            }
        }
        Ok(())
    }
    pub(super) fn validate(&self) -> Result<(), String> {
        self.check_names()?;
        for (_, d) in &self.stored {
            d.layout.validate()?;
            d.baseplate.validate()?;
            if let Some(c) = &d.rugged {
                c.validate()?;
                c.verify_insert()?;
            }
            if let Some(p) = &d.interior {
                require_case(p, d.rugged.is_some())?;
            }
        }
        Ok(())
    }
}
#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    New,
    Duplicate,
    Rename,
    Delete,
    Switch,
}
impl History {
    pub fn drawer(&mut self, action: Action, name: &str) -> Result<(), String> {
        let mut p = self.current.clone();
        let c = &mut p.cabinet;
        let mut target = name.trim().to_owned();
        if action == Action::Delete {
            target = c
                .stored
                .first()
                .map(|(key, _)| key)
                .ok_or("Keep at least one drawer.")?
                .clone();
        }
        if action != Action::Rename {
            let incoming = if matches!(action, Action::Switch | Action::Delete) {
                let i = c
                    .stored
                    .iter()
                    .position(|(name, _)| name == &target)
                    .ok_or("Drawer not found.")?;
                Some(c.stored.remove(i).1)
            } else {
                None
            };
            if action != Action::Delete {
                c.stored.push((
                    c.active.clone(),
                    Arc::new(Drawer {
                        layout: p.layout.clone(),
                        baseplate: p.baseplate,
                        rugged: p.rugged.clone(),
                        interior: p.interior.clone(),
                    }),
                ));
                c.stored.sort_by(|a, b| a.0.cmp(&b.0));
            }
            if let Some(d) = incoming {
                p.layout = d.layout.clone();
                p.baseplate = d.baseplate;
                p.rugged = d.rugged.clone();
                p.interior = d.interior.clone();
            } else if action == Action::New {
                p.layout = Layout::default();
                p.baseplate = Baseplate::default();
                p.rugged = None;
                p.interior = None;
            }
        }
        c.active = target;
        c.check_names()?;
        self.commit(p);
        Ok(())
    }
}
#[test]
fn cabinet_round_trip() {
    let mut h = History::default();
    let mut plan = Layout::default();
    plan.add(crate::layout::Tile::new(0, 0, Bin::default()))
        .unwrap();
    h.set_layout(plan.clone()).unwrap();
    h.drawer(Action::Rename, "Hardware").unwrap();
    h.drawer(Action::Duplicate, "Tools").unwrap();
    assert_eq!(h.project().layout, plan);
    h.set_layout(Layout::default()).unwrap();
    assert!(h.drawer(Action::New, "hardware").is_err());
    h.drawer(Action::New, "Bottom").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("cabinet.mwb");
    save(&file, h.project()).unwrap();
    let p = open(&file).unwrap();
    assert_eq!(&p, h.project());
    let json = std::fs::read_to_string(&file).unwrap();
    let duplicate = json.replace("\"Tools\"", "\"Hardware\"");
    assert_ne!(json, duplicate);
    std::fs::write(&file, duplicate).unwrap();
    assert!(open(&file).is_err());
    h.load(p);
    h.drawer(Action::Switch, "Hardware").unwrap();
    assert_eq!(h.project().layout, plan);
    h.drawer(Action::Delete, "").unwrap();
    h.undo();
    assert_eq!(h.project().layout, plan);
    h.drawer(Action::Switch, "Tools").unwrap();
    assert!(h.project().layout.tiles.is_empty());
}
