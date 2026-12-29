//! Read the dashboard's localStorage backup, one portable project or a share fragment.
//! Never follow a URL or use a browser queue ID as a path.
use crate::{layout::Layout, project::Project};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;
use std::collections::BTreeMap;

pub mod dialog;
mod libraries;
mod models;
#[cfg(test)]
mod tests;

type Import = (Project, Vec<String>);
const MAX: usize = 16 * 1024 * 1024;
const PROJECTS: &str = "makerworkbox.projects.v1";
const LAYOUT: &str = "makerworkbox.layout.v1";
const PRESETS: &str = "makerworkbox.presets.v1";
const KEYS: [&str; 9] = [
    PROJECTS,
    LAYOUT,
    PRESETS,
    "makerworkbox.theme",
    "makerworkbox.printers.v1",
    "makerworkbox.labels.v1",
    "makerworkbox.labels.v1.plate",
    "cutcraft.projects.v1",
    "cutcraft.blades.v1",
];

fn parse<T: DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|e| format!("Invalid web project. {e}"))
}
fn json(text: &str) -> Result<Value, String> {
    serde_json::from_str(text).map_err(|e| format!("Invalid web project. {e}"))
}
fn decode(text: &str) -> Result<String, String> {
    let mut bytes = text.bytes();
    let mut out = Vec::with_capacity(text.len());
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let mut digit = || {
                bytes
                    .next()
                    .and_then(|b| (b as char).to_digit(16))
                    .ok_or("Invalid link encoding.")
            };
            out.push((16 * digit()? + digit()?) as u8);
        } else {
            out.push(b);
        }
    }
    String::from_utf8(out).map_err(|_| "Invalid link encoding.".into())
}

#[derive(Deserialize)]
struct WebProject {
    name: String,
    date: f64,
    favorite: bool,
    tools: BTreeMap<String, String>,
    layout: Value,
}

fn caption(s: &str, limit: usize) -> String {
    let mut chars = s.chars().filter(|&c| {
        !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
    });
    let mut out = chars.by_ref().take(limit).collect::<String>();
    if chars.next().is_some() {
        out.push('…')
    }
    out
}

fn item_name(row: &Value, index: usize) -> String {
    [
        &row["project"]["name"],
        &row["name"],
        &row["text1"]["text"],
        &row["id"],
    ]
    .into_iter()
    .filter_map(Value::as_str)
    .find(|s| !s.trim().is_empty())
    .map(|s| format!("“{}”", caption(s, 80)))
    .unwrap_or_else(|| format!("#{}", index + 1))
}

fn skipped(notes: &mut Vec<String>, what: &str, error: &str) {
    // A malformed library can have many thousands of entries.
    if notes.len() < 80 {
        notes.push(format!("Skipped {what}. {}", caption(error, 180)))
    } else if notes.len() == 80 {
        notes.push("Additional skipped entries are hidden.".into())
    }
}

struct Entry {
    name: String,
    layout: Layout,
    bin: crate::bin::Bin,
    other_bin: Option<crate::project::BinDraft>,
    baseplate: crate::baseplate::Baseplate,
    notes: Vec<String>,
}
impl Entry {
    fn read(p: WebProject) -> Result<Self, String> {
        if p.name.trim().is_empty()
            || p.name.encode_utf16().count() > 80
            || p.name.chars().any(char::is_control)
            || !p.date.is_finite()
            || p.tools.iter().any(|(key, v)| {
                !matches!(
                    key.as_str(),
                    "#bins" | "#storehouse" | "#gridclick" | "#cases" | "#enclosures"
                ) || v.encode_utf16().count() > 5000
            })
        {
            return Err("Check the web project name and tool settings.".into());
        }
        let mut notes = vec![];
        if p.favorite {
            notes.push("The web favorite stays in your browser.".into());
        }
        let mut project = Project {
            layout: models::layout(p.layout, &mut notes)?,
            ..Default::default()
        };
        models::apply(&p.tools, &mut project, &mut notes)?;
        Ok(Self {
            name: p.name,
            layout: project.layout,
            bin: project.bin,
            other_bin: project.other_bin,
            baseplate: project.baseplate,
            notes,
        })
    }
}

#[derive(Default)]
struct Backup {
    entries: Vec<Entry>,
    shared: Project,
    notes: Vec<String>,
}
impl Backup {
    fn read_key(&mut self, key: &str, value: &Value) -> Result<(), String> {
        let raw = value.as_str().ok_or("Invalid backup entry.")?;
        match key {
            PROJECTS => {
                let rows = json(raw)?;
                for (i, row) in rows
                    .as_array()
                    .ok_or("Expected a project list.")?
                    .iter()
                    .enumerate()
                {
                    match parse(row.clone()).and_then(Entry::read) {
                        Ok(entry) => self.entries.push(entry),
                        Err(error) => skipped(
                            &mut self.notes,
                            &format!("project {}", item_name(row, i)),
                            &error,
                        ),
                    }
                }
            }
            LAYOUT => self.entries.push(Entry::read(WebProject {
                name: "Current web layout".into(),
                layout: json(raw)?,
                date: 0.,
                favorite: false,
                tools: Default::default(),
            })?),
            "makerworkbox.theme" => {
                if !matches!(raw, "dark" | "light" | "system") {
                    return Err("Invalid browser theme.".into());
                }
                self.notes
                    .push("The web theme stays in your browser.".into());
            }
            _ => libraries::read(key, json(raw)?, &mut self.shared, &mut self.notes)?,
        }
        Ok(())
    }

    fn read(input: &str) -> Result<Self, String> {
        if input.len() > MAX {
            return Err("Choose a web project or backup up to 16 MB.".into());
        }
        let input = input.trim();
        let mut result = Self::default();
        if !input.starts_with('{') {
            let (url, fragment) = input
                .split_once("#design=")
                .ok_or("Paste a Maker Workbox design link.")?;
            if !url.is_empty() && !(url.starts_with("https://") || url.starts_with("http://")) {
                return Err("Paste a Maker Workbox design link.".into());
            }
            result
                .entries
                .push(Entry::read(parse(json(&decode(fragment)?)?)?)?);
            return Ok(result);
        }
        let mut root = json(input)?;
        match root["format"].as_str() {
            Some("makerworkbox/project/1") => {
                result
                    .entries
                    .push(Entry::read(parse(root["project"].take())?)?);
                return Ok(result);
            }
            Some("makerworkbox/1") => {}
            _ => return Err("Choose a Maker Workbox web project or version 1 backup.".into()),
        }
        let data = root["data"].as_object().ok_or("Missing web backup data.")?;
        if data.keys().any(|k| !KEYS.contains(&k.as_str())) {
            return Err("Unknown web backup entry.".into());
        }
        let mut invalid_project = false;
        for key in KEYS {
            let Some(value) = data.get(key) else {
                if key == PRESETS {
                    continue;
                }
                return Err(format!("Missing backup entry {key}."));
            };
            if value.is_null() {
                continue;
            }
            let before = result.notes.len();
            if let Err(error) = result.read_key(key, value) {
                let title = match key {
                    PROJECTS => "saved projects",
                    LAYOUT => "current web layout",
                    PRESETS => "generator presets",
                    "makerworkbox.labels.v1" => "label library",
                    "makerworkbox.labels.v1.plate" => "label plate",
                    "makerworkbox.printers.v1" => "printer profiles",
                    "cutcraft.projects.v1" => "cut plans",
                    "cutcraft.blades.v1" => "saw profiles",
                    _ => "browser theme",
                };
                skipped(&mut result.notes, title, &error);
            }
            if matches!(key, PROJECTS | LAYOUT)
                && result.notes.len() > before
                && result.entries.is_empty()
            {
                invalid_project = true;
            }
        }
        if result.entries.is_empty() {
            if invalid_project || (result.shared.labels.is_empty() && result.shared.cuts.is_none())
            {
                return Err(result
                    .notes
                    .iter()
                    .find(|n| n.starts_with("Skipped "))
                    .cloned()
                    .unwrap_or_else(|| {
                        "This backup has no saved project, layout, labels or cut plans.".into()
                    }));
            }
            result.entries.push(Entry {
                name: "Web libraries".into(),
                layout: Layout::default(),
                bin: Default::default(),
                other_bin: None,
                baseplate: Default::default(),
                notes: vec!["No saved layout. The planner starts with an empty drawer.".into()],
            });
        }
        Ok(result)
    }
}

pub fn names(input: &str) -> Result<Vec<String>, String> {
    Ok(Backup::read(input)?
        .entries
        .into_iter()
        .map(|e| e.name)
        .collect())
}

pub fn import_at(input: &str, index: usize) -> Result<Import, String> {
    let Backup {
        entries,
        mut shared,
        mut notes,
    } = Backup::read(input)?;
    let count = entries.len();
    let entry = entries
        .into_iter()
        .nth(index)
        .ok_or("Choose a project from the backup.")?;
    shared.layout = entry.layout;
    notes.insert(
        0,
        format!(
            "{} · {} × {} {} · {} bins including their names.",
            entry.name,
            shared.layout.width,
            shared.layout.depth,
            if shared.layout.case.is_some() {
                "cells"
            } else {
                "mm"
            },
            shared.layout.tiles.len()
        ),
    );
    notes.extend(entry.notes);
    shared.bin = entry.bin;
    shared.other_bin = entry.other_bin;
    shared.baseplate = entry.baseplate;
    if count > 1 {
        notes.push("Other projects and layouts stay in the backup.".into())
    }
    notes.push("Print queues and browser history stay in your browser.".into());
    Ok((shared, notes))
}
