use super::{Batch, Bed, Job};
use crate::project::{self, Project};
use scad_engine::{Engine, Format, Geometry, write_mesh};
use std::{
    io::{self, BufWriter, Write},
    path::Path,
};
use zip::{ZipWriter, write::SimpleFileOptions};

const TYPES: &str = r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/><Default Extension="config" ContentType="application/octet-stream"/></Types>"#;
const RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel" Target="/3D/3dmodel.model" Id="rel0"/></Relationships>"#;

fn colors(jobs: &[Job]) -> Vec<String> {
    let mut list = vec![if jobs.iter().any(|j| matches!(j, Job::Label { .. })) {
        "#FFFFFF".to_owned()
    } else {
        "#409885".to_owned()
    }];
    for j in jobs {
        if let Job::Label { label, .. } = j
            && label.flush()
            && label.marked()
        {
            let color = label.text_color.to_ascii_uppercase();
            if !list[1..].contains(&color) {
                list.push(color);
            }
        }
    }
    list
}
fn settings(p: &Project) -> serde_json::Value {
    let printer = p.printer.as_ref();
    let Bed {
        width: w,
        depth: d,
        height,
        ..
    } = Bed::new(printer);
    let nozzle = printer.map_or(0.4, |p| p.nozzle);
    let layer = printer.map_or(0.2, |p| p.layer).to_string();
    let colors = colors(&p.jobs);
    let n = colors.len();
    serde_json::json!({
        "printer_technology":"FFF","printer_model":"Custom",
        "printer_settings_id":format!("Maker Workbox {nozzle} nozzle"),"print_settings_id":"Standard",
        "nozzle_diameter":[nozzle.to_string()],"printable_area":["0x0",format!("{w}x0"),format!("{w}x{d}"),format!("0x{d}")],
        "printable_height":height.to_string(),"layer_height":layer,"initial_layer_print_height":layer,
        "filament_type":vec!["PLA";n],"filament_colour":colors,"filament_settings_id":vec!["Generic PLA";n],
        "filament_diameter":vec!["1.75";n],"filament_is_support":vec!["0";n]
    })
}

/// Keep geometry and material resources intact while embedding the same printer
/// profile that the plate exporter writes for a single-material job.
pub(crate) fn encode_mesh(
    mesh: &scad_engine::Mesh,
    format: Format,
    printer: Option<&crate::printer::Printer>,
) -> Result<Vec<u8>, String> {
    let data = write_mesh(mesh, format).ok_or("Could not encode the mesh.")?;
    if !matches!(format, Format::ThreeMf) {
        return Ok(data);
    }
    with_profile(data, printer)
}
pub(crate) fn with_profile(
    data: Vec<u8>,
    printer: Option<&crate::printer::Printer>,
) -> Result<Vec<u8>, String> {
    let profile = settings(&Project {
        printer: printer.cloned(),
        ..Default::default()
    });
    let encode = || -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let mut input = zip::ZipArchive::new(io::Cursor::new(data))?;
        let mut output = ZipWriter::new(io::Cursor::new(Vec::new()));
        for i in 0..input.len() {
            let entry = input.by_index(i)?;
            if !matches!(
                entry.name()?.as_ref(),
                "[Content_Types].xml" | "Metadata/project_settings.config"
            ) {
                output.raw_copy_file(entry)?;
            }
        }
        let options = SimpleFileOptions::default();
        output.start_file("[Content_Types].xml", options)?;
        output.write_all(TYPES.as_bytes())?;
        output.start_file("Metadata/project_settings.config", options)?;
        serde_json::to_writer(&mut output, &profile)?;
        Ok(output.finish()?.into_inner())
    };
    encode().map_err(|e| e.to_string())
}

#[test]
fn direct_3mf_uses_the_queue_profile() {
    let mut printer = crate::baseplate::default_printer();
    printer.nozzle = 0.6;
    printer.layer = 0.28;
    let mesh = scad_engine::Mesh {
        vertices: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
        triangles: vec![[0, 1, 2]],
        colors: vec![scad_engine::Color::NONE],
        ..Default::default()
    };
    let bytes = encode_mesh(&mesh, Format::ThreeMf, Some(&printer)).unwrap();
    let mut archive = zip::ZipArchive::new(io::Cursor::new(bytes)).unwrap();
    let settings: serde_json::Value =
        serde_json::from_reader(archive.by_name("Metadata/project_settings.config").unwrap())
            .unwrap();
    assert_eq!(settings["nozzle_diameter"][0], "0.6");
    assert_eq!(settings["layer_height"], "0.28");
    assert_eq!(settings["printable_area"][2], "330x320");
    assert!(archive.by_name("3D/3dmodel.model").is_ok());
    assert_eq!(
        Bed::new(None),
        Bed::new(Some(&crate::baseplate::default_printer()))
    );
}

fn mesh_object(
    out: &mut impl Write,
    id: usize,
    name: &str,
    slot: usize,
    vertices: &[[f64; 3]],
    triangles: &[[u32; 3]],
    base: u32,
) -> io::Result<()> {
    write!(
        out,
        r#"<object id="{id}" type="model" name="{name}" pid="1" pindex="{slot}"><mesh><vertices>"#
    )?;
    for [x, y, z] in vertices {
        writeln!(out, r#"<vertex x="{x}" y="{y}" z="{z}"/>"#)?;
    }
    out.write_all(b"</vertices><triangles>")?;
    for tri in triangles {
        let [a, b, c] = tri.map(|i| i - base);
        writeln!(out, r#"<triangle v1="{a}" v2="{b}" v3="{c}"/>"#)?;
    }
    out.write_all(b"</triangles></mesh></object>")
}
impl Batch {
    pub(crate) fn export_page(&self, p: &Project, page: usize, path: &Path) -> Result<(), String> {
        if !self.matches(&p.jobs, Bed::new(p.printer.as_ref())) {
            return Err("Wait for the updated queue.".into());
        }
        let source = self.plates.get(page).ok_or("Select a plate.")?;
        let mut selected = Self {
            jobs: vec![],
            meshes: vec![],
            splits: vec![],
            plates: vec![],
            bed: self.bed,
            placement_error: None,
        };
        let mut map = std::collections::HashMap::new();
        let mut plate = super::Plate::default();
        for part in &source.parts {
            let i = part.index;
            let index = *map.entry(i).or_insert_with(|| {
                let mut job = self.jobs[i].clone();
                *job.copies_mut() = 0;
                selected.jobs.push(job);
                selected.meshes.push(self.meshes[i].clone());
                selected.splits.push(self.splits[i]);
                selected.jobs.len() - 1
            });
            *selected.jobs[index].copies_mut() += 1;
            plate.parts.push(super::Part {
                index,
                rotate: part.rotate,
                rect: part.rect,
            });
        }
        selected.plates.push(plate);
        let single = Project {
            jobs: selected.jobs.clone(),
            printer: p.printer.clone(),
            ..Default::default()
        };
        selected.export(&single, path, project::stamp(path)?)
    }
    pub(crate) fn lid_project(
        d: &crate::cases::Design,
        m: scad_engine::Mesh,
        printer: &crate::printer::Printer,
    ) -> Result<Vec<u8>, String> {
        let p = Project {
            jobs: vec![Job::Case {
                case: Box::new(d.clone()),
                part: crate::cases::Part::Lid,
                copies: 1,
            }],
            printer: Some(printer.clone()),
            ..Default::default()
        };
        let bed = Bed::new(Some(printer));
        let [w, depth, h] = m.bounds().ok_or("Empty lid.")?.size();
        if p.jobs[0].pause().is_none_or(|pause| pause.trigger() > h) {
            return Err("The lid needs a valid insertion layer.".into());
        }
        let area = super::Rect {
            x: bed.left,
            y: 5.,
            w: bed.width - bed.left - 5.,
            d: bed.depth - 10.,
        };
        // Standalone downloads keep oversized parts centered on the actual printer.
        let batch = Self {
            jobs: p.jobs.clone(),
            bed,
            meshes: vec![std::sync::Arc::new(Geometry::Solid(m))],
            splits: vec![None],
            plates: vec![super::Plate::single(area, 0, w, depth)],
            placement_error: None,
        };
        let mut buf = io::Cursor::new(vec![]);
        batch.archive(&p, &mut buf).map_err(|e| e.to_string())?;
        Ok(buf.into_inner())
    }
    pub fn export(&self, p: &Project, path: &Path, before: project::Stamp) -> Result<(), String> {
        self.export_spaced(p, path, before, Bed::new(p.printer.as_ref()).gap)
    }
    pub fn export_spaced(
        &self,
        p: &Project,
        path: &Path,
        before: project::Stamp,
        gap: f64,
    ) -> Result<(), String> {
        let mut bed = Bed::new(p.printer.as_ref());
        bed.gap = gap;
        if !self.matches(&p.jobs, bed) {
            return Err("The queue changed. Wait for the new preview.".into());
        }
        if !(1..=36).contains(&self.count()) {
            return Err(
                "A combined project needs 1–36 plates. Split the queue or export separate files."
                    .into(),
            );
        }
        project::write_with(path, before, |f| {
            self.archive(p, f).map_err(|e| e.to_string())
        })
    }

    fn archive(&self, p: &Project, file: &mut (impl Write + io::Seek)) -> io::Result<()> {
        let mut zip = ZipWriter::new(file);
        let options = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .compression_level(Some(2));
        for (name, data) in [("[Content_Types].xml", TYPES), ("_rels/.rels", RELS)] {
            zip.start_file(name, options)?;
            zip.write_all(data.as_bytes())?;
        }
        zip.start_file("Metadata/project_settings.config", options)?;
        let mut profile = settings(p);
        if let Some(pause) = self.jobs.iter().find_map(Job::pause) {
            for key in ["layer_height", "initial_layer_print_height"] {
                profile[key] = pause.layer.to_string().into();
            }
        }
        serde_json::to_writer(&mut zip, &profile)?;
        let mut pauses = String::new();
        zip.start_file("3D/3dmodel.model", options)?;
        let mut out = BufWriter::with_capacity(65536, &mut zip);
        // Match the Bambu project dialect used in apps/dashboard/pack.js.
        out.write_all(br##"<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"><metadata name="Application">BambuStudio-2.0.0.0</metadata><metadata name="BambuStudio:3mfVersion">1</metadata>"##)?;
        if self
            .jobs
            .iter()
            .any(|j| j.bin().is_some_and(|b| b.hf.is_none()))
        {
            out.write_all(
                br#"<metadata name="Attribution">Gridfinity Extended by ostat</metadata>"#,
            )?;
        }
        if self.jobs.iter().any(|j| matches!(j, Job::Case { .. })) {
            write!(
                out,
                r#"<metadata name="Copyright">{}</metadata>"#,
                crate::cases::CREDIT
            )?;
        }
        let palette = colors(&self.jobs);
        out.write_all(br#"<resources><basematerials id="1">"#)?;
        for color in &palette {
            write!(out, r#"<base name="PLA" displaycolor="{color}FF"/>"#)?;
        }
        out.write_all(b"</basematerials>")?;
        let mut config = b"<config>".to_vec();
        let mut bounds = vec![];
        for (i, geo) in self.meshes.iter().enumerate() {
            let Geometry::Solid(m) = geo.as_ref() else {
                return Err(io::Error::other("Expected a solid part."));
            };
            bounds.push(m.bounds().ok_or_else(|| io::Error::other("Empty part."))?);
            let name = match &self.jobs[i] {
                Job::Label { label, .. } => format!(
                    "Label {} - {}",
                    i + 1,
                    label
                        .title()
                        .chars()
                        .filter(|c| !c.is_control())
                        .collect::<String>()
                        .replace('&', "&amp;")
                        .replace('<', "&lt;")
                        .replace('"', "&quot;")
                        .replace('>', "&gt;")
                ),
                Job::Case { part, .. } => format!("Case {}", part.title()),
                Job::GridClick { gridclick, .. } => format!("{} - {}", gridclick.name(), i + 1),
                Job::Bin { bin, .. } => format!("Bin {} - {}", i + 1, bin.export_name()),
                Job::Scad { scad, .. } => format!("SCAD {} - {}", i + 1, scad.export_name()),
            };
            let id = i + 2;
            write!(
                config,
                r#"<object id="{id}"><metadata key="name" value="{name}"/><metadata key="extruder" value="1"/>"#
            )?;
            if let (Job::Label { label, .. }, Some((v, t))) = (&self.jobs[i], self.splits[i]) {
                let body = 2 + self.jobs.len() + 2 * i;
                let ink = body + 1;
                let slot = palette
                    .iter()
                    .enumerate()
                    .skip(1)
                    .find(|(_, c)| c.eq_ignore_ascii_case(&label.text_color))
                    .ok_or_else(|| io::Error::other("Missing label material."))?
                    .0;
                mesh_object(
                    &mut out,
                    body,
                    "Label body",
                    0,
                    &m.vertices[..v],
                    &m.triangles[..t],
                    0,
                )?;
                mesh_object(
                    &mut out,
                    ink,
                    "Flush text and icons",
                    slot,
                    &m.vertices[v..],
                    &m.triangles[t..],
                    v as u32,
                )?;
                write!(
                    out,
                    r#"<object id="{id}" type="model" name="{name}"><components><component objectid="{body}"/><component objectid="{ink}"/></components></object>"#
                )?;
                for (part, title, extruder) in [
                    (body, "Label body", 1),
                    (ink, "Flush text and icons", slot + 1),
                ] {
                    write!(
                        config,
                        r#"<part id="{part}" subtype="normal_part"><metadata key="name" value="{title}"/><metadata key="extruder" value="{extruder}"/><metadata key="matrix" value="1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1"/></part>"#
                    )?;
                }
            } else {
                mesh_object(&mut out, id, &name, 0, &m.vertices, &m.triangles, 0)?;
            }
            config.extend_from_slice(b"</object>");
        }
        out.write_all(b"</resources><build>")?;
        let columns = (self.count() as f64).sqrt().ceil() as usize;
        let mut instances = vec![0; self.jobs.len()];
        let mut unique = 1;
        for (n, plate) in self.plates.iter().enumerate() {
            let number = n + 1;
            let title = if let Some(pause) = plate
                .parts
                .iter()
                .find_map(|part| self.jobs[part.index].pause())
            {
                pauses.push_str(&format!(r#"<plate><plate_info id="{number}"/><layer top_z="{}" type="1" extruder="1" color="" extra="Insert acrylic panel" gcode=""/><mode value="SingleExtruder"/></plate>"#,pause.trigger()));
                format!("Lid · Pause after layer {}", pause.after)
            } else {
                format!("Plate {number}")
            };
            let ox = (n % columns) as f64 * self.bed.width * 1.2;
            let oy = -((n / columns) as f64) * self.bed.depth * 1.2;
            write!(
                config,
                r#"<plate><metadata key="plater_id" value="{number}"/><metadata key="plater_name" value="{title}"/><metadata key="locked" value="false"/>"#
            )?;
            for part in &plate.parts {
                let i = part.index;
                let id = i + 2;
                let b = bounds[i];
                let (matrix, dx, dy) = if part.rotate {
                    ("0 1 0 -1 0 0 0 0 1", b.max[1], -b.min[0])
                } else {
                    ("1 0 0 0 1 0 0 0 1", -b.min[0], -b.min[1])
                };
                let (x, y, z) = (part.rect.x + ox + dx, part.rect.y + oy + dy, -b.min[2]);
                write!(
                    out,
                    r#"<item objectid="{id}" printable="1" transform="{matrix} {x} {y} {z}"/>"#
                )?;
                let instance = instances[i];
                write!(
                    config,
                    r#"<model_instance><metadata key="object_id" value="{id}"/><metadata key="instance_id" value="{instance}"/><metadata key="identify_id" value="{unique}"/></model_instance>"#
                )?;
                instances[i] += 1;
                unique += 1;
            }
            config.extend_from_slice(b"</plate>");
        }
        out.write_all(b"</build></model>")?;
        out.flush()?;
        drop(out);
        zip.start_file("Metadata/model_settings.config", options)?;
        zip.write_all(&config)?;
        zip.write_all(b"<assemble/></config>")?;
        if !pauses.is_empty() {
            zip.start_file("Metadata/custom_gcode_per_layer.xml", options)?;
            write!(
                zip,
                r#"<?xml version="1.0" encoding="UTF-8"?><custom_gcodes_per_layer>{pauses}</custom_gcodes_per_layer>"#
            )?;
        }
        zip.finish()?;
        Ok(())
    }
}

pub(crate) fn label_project(
    engine: &mut Engine,
    j: &Job,
    printer: Option<&crate::printer::Printer>,
) -> Result<Vec<u8>, String> {
    let mut job = j.clone();
    *job.copies_mut() = 1;
    let single = Project {
        jobs: vec![job],
        printer: printer.cloned(),
        ..Default::default()
    };
    let batch = Batch::build(
        engine,
        single.jobs.clone(),
        Bed::new(single.printer.as_ref()),
        &|| false,
    )?;
    let mut output = io::Cursor::new(vec![]);
    batch
        .archive(&single, &mut output)
        .map_err(|e| e.to_string())?;

    Ok(output.into_inner())
}
pub fn parts(p: &Project, path: &Path, before: project::Stamp) -> Result<(), String> {
    super::validate(&p.jobs)?;
    Bed::new(p.printer.as_ref()).check_layers(&p.jobs, false)?;
    project::write_with(path, before, |file| {
        let mut engine = Engine::default();
        let mut archive = ZipWriter::new(file);
        let mut list = String::from(
            "Maker Workbox\r\nPrint each file the number of times shown. Check the printer and filament settings in your slicer.\r\n\r\n",
        );
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        let mut size = 0;
        for (i, j) in p.jobs.iter().enumerate() {
            let part = match j {
                Job::Label { .. } => "Label".to_owned(),
                Job::Case { part, .. } => format!("Case {}", part.title()),
                Job::GridClick { gridclick, .. } => gridclick.name(),
                Job::Bin { bin, .. } => format!("Bin {}", bin.export_name()),
                Job::Scad { scad, .. } => format!("SCAD {}", scad.export_name()),
            };
            let name = format!("{:03} - {}x {part}.3mf", i + 1, j.copies());
            let data = if let Job::Case { case, part, .. } = j {
                let g = case.render(&mut engine, *part, 0, true, &|| false)?;
                if case.pause_for(*part).is_some() {
                    archive
                        .start_file(format!("{:03} - panel.svg", i + 1), options)
                        .map_err(|e| e.to_string())?;
                    archive
                        .write_all(case.panel_svg().as_bytes())
                        .map_err(|e| e.to_string())?;
                    list.push_str(&format!(
                        "{} × acrylic sheet. {}\r\n",
                        j.copies(),
                        case.pause()
                    ));
                }
                case.encode(
                    *part,
                    &g,
                    Format::ThreeMf,
                    p.printer
                        .as_ref()
                        .unwrap_or(&crate::baseplate::default_printer()),
                )?
            } else if matches!(j, Job::Label { .. }) {
                label_project(&mut engine, j, p.printer.as_ref())?
            } else {
                let geometry = j.render(&mut engine, &mut None, &|| false)?;
                let Geometry::Solid(mesh) = geometry.as_ref() else {
                    return Err("Expected a solid part.".into());
                };
                let mut m = mesh.clone();
                if j.bin().is_some() {
                    m.colors.fill(scad_engine::Color::NONE);
                }
                encode_mesh(&m, Format::ThreeMf, p.printer.as_ref())?
            };
            size += data.len();
            if size > 200 * 1024 * 1024 {
                return Err("Split separate files into batches of at most 200 MB.".into());
            }
            list.push_str(&name);
            list.push_str("\r\n");
            archive
                .start_file(name, options)
                .map_err(|e| e.to_string())?;
            archive.write_all(&data).map_err(|e| e.to_string())?;
        }
        archive
            .start_file("Parts.txt", options)
            .map_err(|e| e.to_string())?;
        archive
            .write_all(list.as_bytes())
            .map_err(|e| e.to_string())?;
        archive.finish().map_err(|e| e.to_string())?;
        Ok(())
    })
}
