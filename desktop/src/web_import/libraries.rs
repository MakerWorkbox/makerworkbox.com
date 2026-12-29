use super::{PRESETS, Project, Value, item_name, parse, skipped};
use crate::{cuts, labels, printer::Printer};
use std::collections::HashSet;

// Commit each row only after its own validation succeeds. A bad row
// must not reserve its ID or displace a later valid plan of the same type.
fn rows(
    data: &Value,
    kind: &str,
    notes: &mut Vec<String>,
    mut add: impl FnMut(&Value, &str, &mut Vec<String>) -> Result<(), String>,
) -> Result<(), String> {
    let mut ids = HashSet::new();
    for (i, row) in data
        .as_array()
        .ok_or("Expected a web library.")?
        .iter()
        .enumerate()
    {
        let name = item_name(row, i);
        let result = match row["id"].as_str() {
            Some(id) if !id.is_empty() && !ids.contains(id) => add(row, &name, notes).map(|_| {
                ids.insert(id);
            }),
            _ => Err("Each entry needs a unique ID.".into()),
        };
        if let Err(error) = result {
            skipped(notes, &format!("{kind} {name}"), &error)
        }
    }
    Ok(())
}

pub(super) fn read(
    key: &str,
    mut data: Value,
    p: &mut Project,
    notes: &mut Vec<String>,
) -> Result<(), String> {
    match key {
        "makerworkbox.labels.v1" => {
            let labels = if data.is_array() {
                data
            } else {
                if let Some(defaults) = data.get_mut("defaults") {
                    match parse::<labels::Defaults>(defaults.take()).and_then(|d| {
                        d.validate()?;
                        Ok(d)
                    }) {
                        Ok(d) => p.label_defaults = d,
                        Err(error) => skipped(notes, "label defaults", &error),
                    }
                }
                data.get_mut("labels").ok_or("Missing web labels.")?.take()
            };
            rows(&labels, "label", notes, |label, _, _| {
                if !["text1", "text2", "fastener"]
                    .iter()
                    .all(|k| label[k].is_object())
                    || label.get("overrides").is_some_and(|v| {
                        !v.as_array().is_some_and(|a| {
                            a.iter().all(|k| {
                                matches!(
                                    k.as_str(),
                                    Some(
                                        "target"
                                            | "font"
                                            | "surface"
                                            | "text_color"
                                            | "backward_compatible"
                                    )
                                )
                            })
                        })
                    })
                {
                    return Err("Invalid web label.".into());
                }
                let label: labels::Label = parse(label.clone())?;
                label.validate()?;
                p.labels.push(label);
                Ok(())
            })?;
            notes.push(format!(
                "Includes {} labels from the browser library.",
                p.labels.len()
            ));
        }
        "cutcraft.projects.v1" => {
            rows(&data, "cut plan", notes, |row, name, notes| {
                let job: cuts::Job = parse(row["project"].clone())?;
                job.check_agent_limits()?;
                job.validate()?;
                if [&p.cuts, &p.other_cuts]
                    .into_iter()
                    .flatten()
                    .any(|d| d.job.linear() == job.linear())
                {
                    return Err("One project holds one panel and one linear plan.".into());
                }
                let design = cuts::Design { job, choice: 0 };
                design.validate()?;
                notes.push(format!("Includes the browser cut plan {name}."));
                if p.cuts.is_none() {
                    p.cuts = Some(design)
                } else {
                    p.other_cuts = Some(design)
                }
                Ok(())
            })?;
        }
        "makerworkbox.labels.v1.plate" => {
            if !["plate_x", "plate_y", "gap"].iter().all(|k| {
                data[k]
                    .as_f64()
                    .is_some_and(|n| (0.0..=2000.).contains(&n) && (n > 0. || *k == "gap"))
            }) {
                return Err("Invalid web label plate.".into());
            }
            notes.push("Label plate settings stay in the backup.".into());
        }
        "makerworkbox.printers.v1" => {
            let mut inactive = false;
            rows(&data["profiles"], "printer", notes, |profile, _, notes| {
                let mut settings = profile.clone();
                let obj = settings.as_object_mut().ok_or("Invalid web printer.")?;
                obj.remove("id");
                obj.entry("height").or_insert(180.into());
                obj.entry("ams").or_insert(false.into());
                obj.entry("preset").or_insert("".into());
                obj.entry("slicer").or_insert("".into());
                let printer: Printer = parse(settings)?;
                printer.validate()?;
                if profile["id"] == data["active"] {
                    notes.push(format!("Includes the active printer, {}.", printer.name));
                    p.printer = Some(printer);
                } else {
                    inactive = true;
                }
                Ok(())
            })?;
            if !data["active"].is_null() && data["active"] != "" && p.printer.is_none() {
                return Err("Unknown active printer.".into());
            }
            if inactive {
                notes.push("Inactive printer profiles stay in the backup.".into())
            }
        }
        "cutcraft.blades.v1" => {
            if data.as_array().is_some_and(|a| a.len() > 100) {
                return Err("Too many saw profiles.".into());
            }
            rows(&data, "saw profile", notes, |v, _, _| {
                if !v["name"]
                    .as_str()
                    .is_some_and(|s| !s.trim().is_empty() && s.encode_utf16().count() <= 100)
                    || !v["kerf"].as_f64().is_some_and(|n| n > 0. && n <= 50.)
                {
                    return Err("Invalid saw profile.".into());
                }
                Ok(())
            })?;
            if data.as_array().is_some_and(|a| !a.is_empty()) {
                notes.push("Saw profiles stay in the backup. Cut plans keep their kerf.".into())
            }
        }
        PRESETS => {
            let presets = data.as_array().ok_or("Invalid web presets.")?;
            if presets.len() > 200 {
                return Err("Too many web presets.".into());
            }
            for (i, v) in presets.iter().enumerate() {
                if !(v["name"]
                    .as_str()
                    .is_some_and(|s| s.encode_utf16().count() <= 60)
                    && v["query"].as_str().is_some_and(|s| {
                        s.encode_utf16().count() <= 5000 && (s.is_empty() || s.starts_with('?'))
                    })
                    && matches!(
                        v["tool"].as_str(),
                        Some(
                            "/bins/"
                                | "/bins/index.html"
                                | "/bins/storehouse.html"
                                | "/bins/storehouse"
                                | "/bins/cases/"
                                | "/bins/cases/index.html"
                                | "/gridclick/"
                                | "/gridclick/index.html"
                        )
                    ))
                {
                    skipped(
                        notes,
                        &format!("preset {}", item_name(v, i)),
                        "Invalid web preset.",
                    );
                }
            }
            if !presets.is_empty() {
                notes.push("Saved generator presets stay in the backup.".into())
            }
        }
        _ => return Err("Unknown web library.".into()),
    }
    Ok(())
}
