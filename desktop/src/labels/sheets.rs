//! Editable UTF-8 spreadsheet columns with an optional settings cell for
//! geometry and typography that have no simple spreadsheet equivalent.
use super::{Defaults, Label, Size};
use crate::{
    bin::Bin,
    layout::{Layout, Section, Tile},
    project,
};
use std::{collections::HashMap, io::Read, path::Path};
const LABELS: &[&str] = &[
    "name",
    "text",
    "text2",
    "quantity",
    "target",
    "width_u",
    "surface",
    "color",
    "hardware",
    "width_mm",
    "height_mm",
    "settings",
];
const BINS: &[&str] = &[
    "name",
    "width",
    "depth",
    "height_u",
    "height_mm",
    "columns",
    "rows",
    "x",
    "y",
    "section",
    "quantity",
    "settings",
];
const LIMIT: usize = 16 * 1024 * 1024;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn escape(s: &str) -> String {
    if s.trim_start().starts_with(['=', '+', '-', '@', '\'']) {
        format!("'{s}")
    } else {
        s.into()
    }
}
struct Row<'a>(HashMap<&'a str, &'a str>);
impl Row<'_> {
    fn get(&self, key: &str) -> &str {
        self.0.get(key).copied().unwrap_or("")
    }
    fn text(&self, key: &str) -> String {
        let s = self.get(key);
        s.strip_prefix('\'')
            .filter(|v| escape(v) == s)
            .unwrap_or(s)
            .into()
    }
    fn number<T: std::str::FromStr>(&self, key: &str, default: T) -> Result<T, String> {
        match self.get(key).trim() {
            "" => Ok(default),
            s => s.parse().map_err(|_| format!("Check the {key} value.")),
        }
    }
}
fn read(
    path: &Path,
    columns: &[&str],
    mut add: impl FnMut(Row<'_>) -> Result<(), String>,
) -> Result<(), String> {
    let mut bytes = vec![];
    std::fs::File::open(path)
        .map_err(err)?
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(err)?;
    if bytes.len() > LIMIT {
        return Err("Use a CSV file smaller than 16 MB.".into());
    }
    let mut reader = csv::Reader::from_reader(bytes.as_slice());
    let mut keys = Vec::new();
    for field in reader.headers().map_err(err)? {
        let key = field.trim().to_ascii_lowercase().replace(' ', "_");
        if !columns.contains(&key.as_str()) || keys.contains(&key) {
            return Err(format!(
                "Unknown or repeated column “{field}”. Export a CSV for the column names."
            ));
        }
        keys.push(key);
    }
    let mut count = 0;
    for result in reader.records() {
        let record = result.map_err(err)?;
        if record.iter().all(|v| v.trim().is_empty()) {
            continue;
        }
        let row = Row(keys.iter().map(String::as_str).zip(record.iter()).collect());
        add(row)
            .map_err(|e| format!("CSV row {}. {e}", record.position().unwrap().record() + 1))?;
        count += 1;
    }
    if count == 0 {
        return Err("Add at least one data row below the column names.".into());
    }
    Ok(())
}
fn write(
    path: &Path,
    headers: &[&str],
    rows: impl Iterator<Item = Result<Vec<String>, String>>,
) -> Result<(), String> {
    let mut w = csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .from_writer(vec![0xef, 0xbb, 0xbf]);
    w.write_record(headers).map_err(err)?;
    for values in rows {
        let cells = values?;
        if cells.iter().any(|s| s.encode_utf16().count() > 32767) {
            return Err(
                "These settings exceed the spreadsheet cell limit. Save the project instead."
                    .into(),
            );
        }
        w.write_record(cells).map_err(err)?;
    }
    let data = w.into_inner().map_err(err)?;
    if data.len() > LIMIT {
        return Err("This CSV exceeds 16 MB. Save the project instead.".into());
    }
    project::write(path, &data)
}
pub(crate) fn labels(path: &Path, defaults: &Defaults) -> Result<Vec<Label>, String> {
    let mut result = vec![];
    read(path, LABELS, |r| {
        let mut l = match r.get("settings") {
            "" => defaults.blank(),
            s => serde_json::from_str::<Label>(s).map_err(err)?,
        };
        l.id = uuid::Uuid::new_v4().to_string();
        if r.0.contains_key("name") {
            l.name = r.text("name");
        }
        if r.0.contains_key("text") {
            l.text1.text = r.text("text");
        }
        if r.0.contains_key("text2") {
            l.text2.text = r.text("text2");
        }
        l.qty = r.number("quantity", l.qty)?;
        l.width_u = r.number("width_u", l.width_u)?;
        if !r.get("target").is_empty() {
            l.target = r.get("target").to_ascii_lowercase();
        }
        if l.target == "case" {
            let size = l.nameplate.get_or_insert(Size {
                width: 60.,
                height: 12.,
            });
            size.width = r.number("width_mm", size.width)?;
            size.height = r.number("height_mm", size.height)?;
        }
        if !r.get("color").is_empty() {
            l.text_color = r.get("color").into();
        }
        if !r.get("hardware").is_empty() {
            l.hardware = r.get("hardware").to_ascii_lowercase();
        }
        l.surface = match r.get("surface").trim().to_ascii_lowercase().as_str() {
            "" => l.surface,
            "multicolor" | "multicolor (flush)" | "flush" => "flush".into(),
            "raised" | "emboss" => "emboss".into(),
            "recessed" | "deboss" => "deboss".into(),
            _ => return Err("Use multicolor, raised or recessed.".into()),
        };
        if !l.marked() && l.name.is_empty() && r.get("settings").is_empty() {
            return Err("Enter label text, a name or a symbol.".into());
        }
        l.validate()?;
        result.push(l);
        Ok(())
    })?;
    Ok(result)
}
pub(crate) fn save_labels(path: &Path, labels: &[Label]) -> Result<(), String> {
    write(
        path,
        LABELS,
        labels.iter().map(|l| {
            let [w, h, _] = l.size();
            let mm = |v: f64| {
                if l.target == "case" {
                    v.to_string()
                } else {
                    String::new()
                }
            };
            Ok(vec![
                escape(&l.name),
                escape(&l.text1.text),
                escape(&l.text2.text),
                l.qty.to_string(),
                l.target.clone(),
                l.width_u.to_string(),
                match l.surface.as_str() {
                    "flush" => "multicolor",
                    "emboss" => "raised",
                    _ => "recessed",
                }
                .into(),
                l.text_color.clone(),
                l.hardware.clone(),
                mm(w),
                mm(h),
                serde_json::to_string(l).map_err(err)?,
            ])
        }),
    )
}
fn half(n: f64) -> Result<u8, String> {
    if !(0.5..=25.).contains(&n) || (n * 2.).fract() != 0. {
        return Err("Use whole or half cells from 0.5 to 25.".into());
    }
    Ok((n * 2.) as u8)
}
pub(crate) fn bins(path: &Path, base: &Layout) -> Result<Layout, String> {
    let mut plan = base.clone();
    plan.tiles.clear();
    read(path, BINS, |r| {
        let mut b = match r.get("settings") {
            "" => plan.case.map_or_else(Bin::default, |c| c.bin()),
            s => serde_json::from_str::<Bin>(s).map_err(err)?,
        };
        let [w, d] = [r.number("width", 0.)?, r.number("depth", 0.)?];
        b.set_half_units([half(w)?, half(d)?]);
        b.columns = r.number("columns", b.columns)?;
        b.rows = r.number("rows", b.rows)?;
        if let Some(h) = &mut b.hf {
            if !r.get("height_u").is_empty() {
                return Err("Use height_mm for HF bins.".into());
            }
            h.height = r.number("height_mm", h.height)?;
        } else {
            if !r.get("height_mm").is_empty() {
                return Err("Use height_u for Gridfinity bins.".into());
            }
            b.height = r.number("height_u", b.height)?;
        }
        let mut tile = Tile::new(0, 0, b.validate()?);
        tile.name = r.text("name");
        let qty = r.number("quantity", 1usize)?;
        if qty == 0 || qty > 576 - plan.tiles.len() {
            return Err("Check the bin quantity.".into());
        }
        if r.get("x").is_empty() && r.get("y").is_empty() {
            if !r.get("section").is_empty() {
                return Err("Specify x and y for a section.".into());
            }
            for _ in 0..qty {
                plan.add(tile.clone())?;
            }
        } else {
            if qty != 1 {
                return Err("Leave x, y and section blank to place multiple copies.".into());
            }
            tile.section = match r.get("section").to_ascii_lowercase().as_str() {
                "" | "main" => Section::Main,
                "left" => Section::Left,
                "right" => Section::Right,
                _ => return Err("Use Main, Left or Right.".into()),
            };
            tile.set_start([half(r.number("x", 0.)?)? - 1, half(r.number("y", 0.)?)? - 1]);
            plan.tiles.push(tile);
        }
        plan.validate()
    })?;
    Ok(plan)
}
pub(crate) fn save_bins(path: &Path, p: &Layout) -> Result<(), String> {
    write(
        path,
        BINS,
        p.tiles.iter().map(|t| {
            let [x, y] = t.start().map(|n| ((f64::from(n) + 1.) / 2.).to_string());
            let b = &t.bin;
            let [w, d] = b.units().map(|v| v.to_string());
            let (u, mm) = b.hf.map_or_else(
                || (b.height.to_string(), String::new()),
                |h| (String::new(), h.height.to_string()),
            );
            Ok(vec![
                escape(&t.name),
                w,
                d,
                u,
                mm,
                b.columns.to_string(),
                b.rows.to_string(),
                x,
                y,
                format!("{:?}", t.section),
                "1".into(),
                serde_json::to_string(b).map_err(err)?,
            ])
        }),
    )
}
pub(crate) fn menu<T>(
    ui: &mut eframe::egui::Ui,
    kind: &str,
    load: impl FnOnce(&Path) -> Result<T, String>,
    save: impl FnOnce(&Path) -> Result<(), String>,
) -> Option<Result<Option<T>, String>> {
    let dialog = || rfd::FileDialog::new().add_filter("CSV", &["csv"]);
    if ui
        .button(format!("Import {kind} CSV…"))
        .on_hover_text(if kind == "labels" {
            "Append rows to the label library."
        } else {
            "Load bins into the active layout."
        })
        .clicked()
    {
        ui.close();
        return Some(load(&dialog().pick_file()?).map(Some));
    }
    if ui
        .button(format!("Export {kind} CSV…"))
        .on_hover_text("Export an editable spreadsheet with column headings.")
        .clicked()
    {
        ui.close();
        return Some(
            save(&dialog().set_file_name(format!("{kind}.csv")).save_file()?).map(|()| None),
        );
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn example_sheets() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
        assert_eq!(
            labels(&dir.join("labels.csv"), &Defaults::default())
                .unwrap()
                .len(),
            3
        );
        assert_eq!(
            bins(&dir.join("bins.csv"), &Layout::default())
                .unwrap()
                .tiles
                .len(),
            4
        );
    }
    #[test]
    fn preserve_label_drafts() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("labels.csv");
        let mut custom = Label::sample();
        custom.nameplate = Some(Size {
            width: 75.,
            height: 14.,
        });
        save_labels(&file, &[custom.clone(), Label::default()]).unwrap();
        let rows = labels(&file, &Defaults::default()).unwrap();
        assert_eq!(rows[0].nameplate, custom.nameplate);
        assert!(!rows[1].marked());
    }
    #[test]
    fn editable_labels() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("labels.csv");
        let mut l = Label::sample();
        l.text1.text = "=A1, “M3”".into();
        save_labels(&file, &[l.clone()]).unwrap();
        assert!(std::fs::read_to_string(&file).unwrap().contains("'=A1"));
        let mut copy = labels(&file, &Defaults::default()).unwrap().remove(0);
        assert_ne!(copy.id, l.id);
        copy.id = l.id.clone();
        assert_eq!(copy, l);
        std::fs::write(&file, "Text,Quantity,Surface\nM4,3,multicolor\n").unwrap();
        let rows = labels(&file, &Defaults::default()).unwrap();
        assert_eq!(rows[0].qty, 3);
        assert!(rows[0].flush());
    }
    #[test]
    fn editable_bins() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("bins.csv");
        for plan in [Layout::example(), Layout::hf_example()] {
            save_bins(&file, &plan).unwrap();
            assert_eq!(bins(&file, &plan).unwrap(), plan);
        }
        let plan = Layout::default();
        std::fs::write(&file, "Name,Width,Depth,Quantity\nM4,1.5,1,3\n").unwrap();
        let placed = bins(&file, &plan).unwrap();
        assert_eq!(placed.tiles.len(), 3);
        save_bins(&file, &placed).unwrap();
        assert_eq!(bins(&file, &plan).unwrap(), placed);
        std::fs::write(&file, "width,depth,x,y\n1,1,1,1\n1,1,1,1\n").unwrap();
        assert!(bins(&file, &plan).unwrap_err().contains("row 3"));
    }
}
