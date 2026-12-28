use super::*;
use crate::labels::{CASE_FACE, case_asset};
use scad_engine::FileSource;
use std::path::{Path, PathBuf};

const WINDOW: &str = r#"Panel_X = 42 * Width - 14;
Panel_Y = 42 * Length - 14;
Seat_Z = ceil((Gridfinity_Stackable ? 6.6 : 0.6) / Layer_MM - 1e-8) * Layer_MM;
Resume_Z = Seat_Z + ceil((Sheet_MM + 0.1) / Layer_MM - 1e-8) * Layer_MM;
assert(!Gridfinity_Stackable || Top_Height >= 2, "Clear stacking requires at least 2 U.");
assert(Layer_MM >= 0.1 && Layer_MM <= 0.32, "Layer height must be 0.1–0.32 mm.");
assert(Sheet_MM >= 1 && Sheet_MM <= 3, "Use a 1–3 mm sheet.");
echo("Panel (mm)", Panel_X, Panel_Y, "Pause after layer", round(Resume_Z / Layer_MM));
"#;
impl Design {
    fn editable(&self, part: Part) -> Result<MemoryFiles, String> {
        self.validate_part(part)?;
        if part == Part::Label && self.insert.is_some() {
            return Err("Edit this fitted nameplate in Labels.".into());
        }
        let (mut files, mut library) = self.sources(&mut Engine::default(), Some(part), 0, true)?;
        let defs = self.parameters(part);
        let clear_lid = self.window && part == Part::Lid;
        let mut entry = format!(
            "// Rugged case · {}\n// Independent copy from Cases\n\n",
            part.title()
        );
        let first = match part {
            Part::Label => "Nameplate",
            Part::Lid if clear_lid => "Acrylic",
            Part::Handle | Part::Clip | Part::Latch => "Hardware",
            _ => "Dimensions",
        };
        let mut groups = [
            ("Dimensions", "Width Length Bottom_Height Top_Height"),
            (
                "Gridfinity",
                "Gridfinity_Base_Style Gridfinity_Stackable Hold_Bins",
            ),
            (
                "Hardware",
                "Latch_Type Latch_Width Rib_Width Stacking_Latches Third_Hinge Handle",
            ),
            (
                "Shell",
                "Lip_Seal_Type Reinforced_Corners Top_Grip Hinge_End_Stops",
            ),
            ("Nameplate", "Label Label_Text Label_Text_Size"),
            ("Acrylic", "Sheet_MM Play Layer_MM Crossbars"),
            ("Hidden", "Part $fa $fs"),
        ];
        groups.sort_by_key(|(name, _)| *name != first);
        for (group, keys) in groups {
            if group == "Acrylic" && !clear_lid {
                continue;
            }
            entry.push_str(&format!("/* [{group}] */\n"));
            for key in keys.split_whitespace() {
                let value = if key == "Sheet_MM" {
                    json!(self.sheet)
                } else {
                    defs[key].clone()
                };
                let hint = match key {
                    "Width" | "Length" => " // [1:1:12]",
                    "Sheet_MM" => " // [1:0.0001:3]",
                    "Play" => " // [0.1:0.01:0.6]",
                    "Label_Text_Size" => " // [3:0.1:20]",
                    "Top_Height" if clear_lid && self.stack => " // [2:1:10]",
                    "Top_Height" => " // [1:1:10]",
                    "Bottom_Height" => " // [3:1:30]",
                    "Gridfinity_Base_Style" => " // [minimal, thick, enabled, enabled_full]",
                    "Latch_Type" => " // [clip, draw]",
                    "Lip_Seal_Type" => " // [none, wedge, square, filament-1.75mm]",
                    "Layer_MM" => " // [0.1:0.01:0.32]",
                    _ => "",
                };
                entry.push_str(&format!("{key} = {value};{hint}\n"));
            }
            entry.push('\n');
        }
        if clear_lid {
            entry.push_str(WINDOW);
            if let Some(start) = library.find("    echo(\"WINDOW\",")
                && let Some(end) = library[start..].find(");")
            {
                library.replace_range(start..start + end + 2, "");
            }
        }
        if part == Part::Label {
            files.insert("condensed.ttf", case_asset(CASE_FACE)?);
            files.insert(
                "font-license.txt",
                case_asset("licenses/roboto-condensed.txt")?,
            );
            entry.push_str("use <condensed.ttf>\n");
        }
        entry.push_str("include <rugged-box-gridfinity.scad>\nmain();\n");
        // Keep a single definition of each writable control.
        let strip = |s: &str| {
            s.lines()
                .filter(|line| {
                    *line != "main();"
                        && !line
                            .split_once(" = ")
                            .is_some_and(|(name, _)| defs.get(name).is_some())
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        let lib = "rugged-box-library.scad";
        files.insert(
            lib,
            strip(std::str::from_utf8(&files.read(lib).unwrap()).unwrap()).into_bytes(),
        );
        files.insert("rugged-box-gridfinity.scad", strip(&library).into_bytes());
        files.insert("main.scad", entry.into_bytes());
        files.insert("LICENSE", source!("LICENSE").as_bytes());
        files.insert(
            "gridfinity-rebuilt-openscad/LICENSE",
            source!("gridfinity-rebuilt-openscad/LICENSE").as_bytes(),
        );
        files.insert(
            "README.md",
            format!(
                "# Rugged case · {}\n\nOpen main.scad. Changes stay in this project.\n\n{CREDIT}\n",
                part.title()
            )
            .into_bytes(),
        );
        Ok(files)
    }

    pub(crate) fn scad_copy(&self, parent: &Path, part: Part) -> Result<PathBuf, String> {
        let files = self.editable(part)?;
        let root = tempfile::Builder::new()
            .prefix(&format!(
                "case-{}x{}-{}-",
                self.width,
                self.depth,
                part.key()
            ))
            .tempdir_in(parent)
            .map_err(|e| e.to_string())?;
        for name in files.paths() {
            let path = root.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap())
                .and_then(|_| std::fs::write(path, files.read(name).unwrap()))
                .map_err(|e| e.to_string())?;
        }
        Ok(root.keep())
    }
}
#[test]
fn editable_parts_match_the_print_mesh() {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Engine::default();
    engine.fonts_mut().add(case_asset(CASE_FACE).unwrap());
    for (part, window) in [
        (Part::Label, false),
        (Part::Base, true),
        (Part::Lid, false),
        (Part::Lid, true),
        (Part::Latch, false),
    ] {
        let d = Design::fixture(window);
        let root = d.scad_copy(dir.path(), part).unwrap();
        let path = root.join("main.scad");
        let files = scad_engine::DiskFiles::new().restricted_to(&root).unwrap();
        let out = engine.render(&Job {
            path: path.to_str().unwrap(),
            files: &files,
            overrides: &[],
            options: Default::default(),
            cancelled: &|| false,
        });
        let logs = out.log().map(|l| l.text).collect::<Vec<_>>().join("\n");
        assert!(!out.has_errors(), "{logs}");
        assert!(!logs.contains("MOUNT") && !logs.contains("FEATURES") && !logs.contains("WINDOW"));
        if window && part == Part::Lid {
            assert!(
                logs.contains("238, 196") && logs.contains("layer\", 12"),
                "{logs}"
            );
        } else {
            assert!(!logs.contains("Pause after layer"));
        }
        let expected = d.render(&mut engine, part, 0, true, &|| false).unwrap();
        let (Geometry::Solid(actual), Geometry::Solid(expected)) =
            (out.rendered.geometry.as_deref().unwrap(), expected.as_ref())
        else {
            panic!()
        };
        assert_eq!(
            actual.triangles.len(),
            expected.triangles.len(),
            "{part:?} {logs}"
        );
        assert!(
            (actual.volume() - expected.volume()).abs() < 0.001,
            "{part:?} {logs}"
        );
    }
}
#[test]
fn edited_lid_recomputes_the_cut_and_pause() {
    let d = Design::fixture(true);
    let mut files = d.editable(Part::Lid).unwrap();
    let source = String::from_utf8(files.read("main.scad").unwrap().to_vec()).unwrap();
    assert!(source.contains("Width = 6; // [1:1:12]"));
    assert!(source.contains("Length = 5; // [1:1:12]"));
    assert!(source.contains("Bottom_Height = 4; // [3:1:30]"));
    let edited = source
        .replace("Width = 6;", "Width = 5;")
        .replace("Sheet_MM = 1.5875;", "Sheet_MM = 2.0;");
    files.insert("main.scad", edited.into_bytes());
    let out = Engine::default().render(&Job {
        path: "main.scad",
        files: &files,
        overrides: &[],
        options: Default::default(),
        cancelled: &|| false,
    });
    let logs = out.log().map(|l| l.text).collect::<Vec<_>>().join("\n");
    assert!(
        !out.has_errors() && logs.contains("196, 196") && logs.contains("layer\", 14"),
        "{logs}"
    );
    let Geometry::Solid(m) = out.rendered.geometry.as_deref().unwrap() else {
        panic!()
    };
    assert!((m.bounds().unwrap().size()[0] - 227.).abs() < 0.01);
    assert!(d.editable(Part::Open).is_err());
}
