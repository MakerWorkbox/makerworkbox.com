use super::*;
use scad_engine::{Color, Format};
use std::io::{Cursor, Read, Write};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

pub(crate) const CREDIT: &str = "Gridfinity Rugged Storage Box by smkent / bulbasaur0. Adapted for Maker Workbox. CC BY-SA 4.0 https://creativecommons.org/licenses/by-sa/4.0/ https://github.com/smkent/monoscad/tree/75d44f287daa04e555bb1436125bb62afc413a97/gridfinity/rugged-box";
impl Part {
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Open => "Open case",
            Self::Closed => "Closed case",
            Self::Exploded => "Exploded view",
            Self::Base => "Base",
            Self::Lid => "Lid",
            Self::Latch => "Latch",
            Self::Clip => "Stacking clip",
            Self::Handle => "Handle",
            Self::Label => "Nameplate",
        }
    }
    pub(crate) fn print_mesh(self, g: &Geometry) -> Result<scad_engine::Mesh, String> {
        if self.assembly() {
            return Err("Select a printable part.".into());
        }
        let Geometry::Solid(m) = g else {
            return Err("Expected solid geometry.".into());
        };
        let mut m = m.clone();
        m.paint(Color::NONE);
        for v in m.vertices.iter_mut().flatten() {
            *v = f64::from(*v as f32);
        }
        m.weld();
        if !m.is_closed() || m.volume() <= 0. {
            return Err(format!("{} is not a closed solid.", self.title()));
        }
        Ok(m)
    }
}
impl Design {
    pub(crate) fn encode(
        &self,
        part: Part,
        g: &Geometry,
        fmt: Format,
        printer: &crate::printer::Printer,
    ) -> Result<Vec<u8>, String> {
        self.validate_part(part)?;
        if part == Part::Label
            && let Some(label) = self.inserted()
        {
            self.verify_insert()?;
            if matches!(fmt, Format::ThreeMf) {
                return crate::queue::export::label_project(
                    &mut Engine::default(),
                    &crate::queue::Job::Label {
                        label: Box::new(label.clone()),
                        copies: 1,
                    },
                    Some(printer),
                );
            }
            if label.flush() {
                return Err("Use 3MF to keep the flush markings and body separate.".into());
            }
        }
        let m = part.print_mesh(g)?;
        if matches!(fmt, Format::ThreeMf) && self.pause_for(part).is_some() {
            return crate::queue::Batch::lid_project(self, m, printer);
        }
        let mut bytes = crate::queue::export::encode_mesh(&m, fmt, Some(printer))?;
        match fmt {
            Format::StlBinary => {
                let header = b"smkent / Maker Workbox CC BY-SA 4.0 https://makerworkbox.com/#about";
                bytes[..80].fill(0);
                bytes[..header.len()].copy_from_slice(header);
                Ok(bytes)
            }
            Format::ThreeMf => attributed(bytes).map_err(|e| e.to_string()),
            _ => Err("Choose STL or 3MF.".into()),
        }
    }
}
fn attributed(bytes: Vec<u8>) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut source = ZipArchive::new(Cursor::new(bytes))?;
    let mut dest = ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..source.len() {
        let mut file = source.by_index(i)?;
        dest.start_file(file.name()?, SimpleFileOptions::default())?;
        if file.name()?.ends_with(".model") {
            let mut xml = String::new();
            file.read_to_string(&mut xml)?;
            let pos = xml.find("<resources").ok_or("Missing 3MF resources.")?;
            xml.insert_str(
                pos,
                &format!("<metadata name=\"Copyright\">{CREDIT}</metadata>"),
            );
            dest.write_all(xml.as_bytes())?;
        } else {
            std::io::copy(&mut file, &mut dest)?;
        }
    }
    Ok(dest.finish()?.into_inner())
}
impl Design {
    pub(super) fn parts(&self) -> Vec<(Part, usize)> {
        let mut parts = vec![
            (Part::Base, 1),
            (Part::Lid, 1),
            (Part::Latch, if self.width <= 2 { 1 } else { 2 }),
        ];
        if self.clips && self.depth >= 2 {
            let gaps = (0..self.depth / 2)
                .step_by(2)
                .flat_map(|i| [i, self.depth - 2 - i])
                .collect::<std::collections::BTreeSet<_>>();
            parts.push((Part::Clip, 2 * gaps.len()));
        }
        if self.handle() {
            parts.push((Part::Handle, 1));
        }
        if self.label() {
            parts.push((Part::Label, 1));
        }
        parts
    }
    pub(super) fn screws(&self) -> String {
        let clips = self
            .parts()
            .into_iter()
            .find(|(p, _)| *p == Part::Clip)
            .map_or(0, |(_, n)| n);
        let base = 7. * f64::from(self.bottom) + if self.base == "minimal" { 3. } else { 5.4 };
        let top = 7. * f64::from(self.lid) + 6.548;
        let count = if self.width <= 2 { 3 } else { 6 }
            + usize::from(self.third && self.width >= 5)
            + clips * (2 + usize::from(base > 40.) + usize::from(top > 40.));
        if self.handle() {
            format!(
                "{} M3×{} + 2 M3×{}",
                count - 2,
                self.screw,
                if self.screw == 30 { 44 } else { 56 }
            )
        } else {
            format!("{count} M3×{}", self.screw)
        }
    }
    pub(crate) fn pause(&self) -> String {
        let defs = self.parameters(Part::Lid);
        let z = defs["Resume_Z"].as_f64().unwrap();
        let gap = z - defs["Seat_Z"].as_f64().unwrap() - self.sheet;
        let warning = if gap > 0.25 {
            " Reduce layer height to limit sag."
        } else {
            ""
        };
        let rails = if self.stack && self.hold_bins && self.width.max(self.depth) >= 3 {
            " Inspect the long rails for lifting."
        } else {
            ""
        };
        format!(
            "{} × {} mm acrylic, R3 corners. Use {:.3} mm layers including the first. Open the 3MF as a project. Verify the pause after layer {:.0} (Z {z:.3} mm) to insert the sheet. Gap {gap:.3} mm.{warning}{rails} For STL or a missing pause, add it manually. Check nozzle clearance before resuming.",
            42 * u16::from(self.width) - 14,
            42 * u16::from(self.depth) - 14,
            self.layer,
            z / self.layer
        )
    }
    pub(super) fn kit(&self, printer: &crate::printer::Printer) -> Result<Vec<u8>, String> {
        let mut engine = Engine::default();
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let mut list = format!(
            "Rugged case  {} × {}  ·  {} + {} U\n",
            self.width, self.depth, self.bottom, self.lid
        );
        let mut add = |name: &str, bytes: &[u8]| -> Result<(), String> {
            zip.start_file(
                name,
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
            )
            .map_err(|e| e.to_string())?;
            zip.write_all(bytes).map_err(|e| e.to_string())
        };
        for (part, n) in self.parts() {
            let g = self.render(&mut engine, part, 0, true, &|| false)?;
            if part == Part::Base {
                list.push_str(&format!("Screws  {}\n", self.screws()));
            }
            let name = format!("{}.3mf", part.key());
            list.push_str(&format!("{n} × {}  ({name})\n", part.title()));
            add(&name, &self.encode(part, &g, Format::ThreeMf, printer)?)?;
        }
        if self.window {
            add("panel.svg", self.panel_svg().as_bytes())?;
            list.push_str(&format!("\n{} mm sheet. {}\n", self.sheet, self.pause()));
        }
        add("Parts.txt", format!("{list}\n{CREDIT}\n").as_bytes())?;
        zip.finish()
            .map(|z| z.into_inner())
            .map_err(|e| e.to_string())
    }
}
