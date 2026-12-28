use super::*;
use scad_engine::{Color, Engine, Geometry, Job, MemoryFiles, Mesh};
use serde_json::json;
type Cancel<'a> = &'a (dyn Fn() -> bool + Sync);
pub(super) const MODEL: &str = include_str!("../../../apps/labels/scad/Cullenect.scad");
// Same slide rails, bevels and icon clearance as apps/labels/app/engine/render.js.
static PROGRAM: LazyLock<String> = LazyLock::new(|| {
    let scale = "scale(gridfinity?[1,1,1]:[min(1,(labelY-4)/11),min(1,(labelY-4)/11),1])";
    MODEL
        .replace(
            "translate(fastener_pos){",
            &format!("translate(fastener_pos) {scale} {{"),
        )
        .replace(
            "cube([flangeX,labelY,layer]",
            "cube([flangeX,gridfinity?labelY:11,layer]",
        )
        .replace(
            "translate(hardware_pos){",
            &format!("translate(hardware_pos) {scale} {{"),
        )
        .replace("labelX-driverX/2", "labelX-driverX/2-(gridfinity?0:2.5)")
        .replace(
            "labelX-(hardX/2)-marginRight",
            "labelX-(hardX/2)-max(marginRight,gridfinity?marginRight:2.5)",
        )
        .replace(
            "module cullenect_base() {",
            r#"
module case_insert() {
    module section(z,inset) {
        translate([2,2,z]) linear_extrude(height=0.001)
            offset(r=2-inset,$fn=48) square([labelX-4,labelY-4]);
    }
    hull(){section(0,0.5); section(0.5,0); section(labelZ-0.501,0); section(labelZ-0.001,0.5);}
}
module cullenect_base() {
    if(!gridfinity) case_insert(); else
"#,
        )
        .replace("str(Text1_Font, \":\", Text1_Font_Style)", "Text1_Font")
        .replace("str(Text2_Font, \":\", Text2_Font_Style)", "Text2_Font")
});
const INLAY: &str = r#"
    module markings(){
        translate([0,0,labelZ-0.4]) linear_extrude(height=0.5,convexity=10)
            projection(cut=false) everything();
    }
    if(workshop_part==1) difference(){cullenect_base();markings();}
    else intersection(){cullenect_base();markings();}
}
cullenect_label_generate();"#;

pub(super) fn run(
    engine: &mut Engine,
    code: &str,
    defs: &serde_json::Value,
    cancelled: Cancel,
) -> Result<Mesh, String> {
    if cancelled() {
        return Err("Canceled".into());
    }
    let mut files = MemoryFiles::default();
    files.insert("label.scad", code.as_bytes().to_vec());
    let overrides: Vec<_> = defs
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.to_string()))
        .collect();
    let outcome = engine.render(&Job {
        path: "label.scad",
        files: &files,
        overrides: &overrides,
        options: Default::default(),
        cancelled,
    });
    if !outcome.aborted
        && !outcome.has_errors()
        && let Some(Geometry::Solid(m)) = outcome.rendered.geometry.as_deref()
        && !m.triangles.is_empty()
    {
        let mut mesh = m.clone();
        mesh.surfaces = None;
        return Ok(mesh);
    }
    Err(outcome
        .log()
        .last()
        .map(|l| l.text)
        .unwrap_or_else(|| "Empty label. Check text and symbol settings.".into()))
}
impl Label {
    fn definitions(&self, e: &mut Engine) -> Result<serde_json::Value, String> {
        let f = &self.fastener;
        let [w, h, z] = self.size();
        let mut defs = json!({
            "Select_Output":0,"gridfinity":self.target!="case","labelXmm":w,"labelYmm":h,"labelZmm":z,
            "label_width":self.width_u,"backward_compatible":self.width_u==1.&&self.backward_compatible,
            "label_surface":if self.surface=="deboss"{1}else{0},"Text_Color":self.text_color,
            "Show_Fastener":f.show,"Fastener_Head":f.head,"Fastener_Shaft":f.shaft,
            "Fastener_Threads":f.threads,"Fastener_Driver":f.driver,"Fastener_Head_Flange":f.flange,
            "Fastener_Driver_Security":f.security,"Select_Hardware":self.hardware
        });
        for (key, t) in [("Text1", &self.text1), ("Text2", &self.text2)] {
            defs[key] = json!(t.text);
            defs[format!("{key}_Align")] = json!(t.align);
            defs[format!("{key}_Font")] = json!(fonts::select(e, t)?);
            defs[format!("{key}_Font_Size")] = json!(t.size);
            defs[format!("{key}_XY")] = json!([t.dx, t.dy]);
        }
        Ok(defs)
    }
    pub fn render(&self, e: &mut Engine, cancel: Cancel) -> Result<Vec<Mesh>, String> {
        self.validate()?;
        let mut defs = self.definitions(e)?;
        let before = PROGRAM
            .split_once("// Emboss or Deboss everything")
            .ok_or("Check Cullenect model revision.")?
            .0;
        let [w, h, _] = self.size();
        if self.marked() {
            let ink = format!("{before}everything();}} cullenect_label_generate();");
            let marks = |engine: &mut Engine, d: &serde_json::Value| {
                run(engine, &ink, d, cancel)?
                    .bounds()
                    .ok_or_else(|| "Empty marking.".to_string())
            };
            if self.flush()
                && (self.fastener.show || self.hardware != "none")
                && !self.text1.text.trim().is_empty()
                && self.text1.align == "left"
                && self.text2.text.trim().is_empty()
            {
                let mut icon = defs.clone();
                icon["Text1"] = json!("");
                let mut text = defs.clone();
                text["Show_Fastener"] = json!(false);
                text["Select_Hardware"] = json!("none");
                let left = marks(e, &icon)?.min[0];
                let right = marks(e, &text)?.max[0];
                if right > left - 0.8 {
                    let size = (100. * self.text1.size * (left - 0.8 - self.text1.dx)
                        / (right - self.text1.dx).max(0.01))
                    .round()
                        / 100.;
                    if size < 2.5 {
                        return Err(
                            "Text and icon overlap. Shorten the text or use a wider label.".into(),
                        );
                    }
                    defs["Text1_Font_Size"] = json!(size);
                }
            }
            let b = marks(e, &defs)?;
            let margin = if self.target == "case" { 2. } else { 0. };
            let overflow = (margin - b.min[0]).max(0.) + (b.max[0] + margin - w).max(0.);
            if overflow > 0.05 || b.min[1].min(h - b.max[1]) < margin - 0.05 {
                return Err(format!(
                    "Markings need {:.2} × {:.2} mm. Reduce the size or adjust the offsets to fit {w} × {h} mm.",
                    b.size()[0],
                    b.size()[1]
                ));
            }
        }
        let white = Color(0xffffffff);
        if !self.flush() || !self.marked() {
            let mut body = run(e, &PROGRAM, &defs, cancel)?;
            body.paint(white);
            return Ok(vec![body]);
        }
        let code = format!("workshop_part=1;\n{before}{INLAY}");
        let mut body = run(e, &code, &defs, cancel)?;
        defs["workshop_part"] = json!(2);
        let mut ink = run(e, &code, &defs, cancel)?;
        body.paint(white);
        ink.paint(Color(
            (u32::from_str_radix(&self.text_color[1..], 16).unwrap() << 8) | 255,
        ));
        Ok(vec![body, ink])
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snap_inlay_and_surfaces() {
        let mut e = Engine::default();
        let mut l = Label::sample();
        let meshes = l.render(&mut e, &|| false).unwrap();
        assert_eq!(meshes.len(), 2);
        let [x, y, z] = meshes[0].bounds().unwrap().size();
        assert!((x - 36.).abs() < 0.001 && (y - 11.).abs() < 0.001 && (z - 1.2).abs() < 0.001);
        assert!((meshes[1].bounds().unwrap().size()[2] - 0.4).abs() < 0.001);
        assert_eq!(meshes[1].colors[0], Color(0x333333ff));
        l.hardware = "none".into();
        for (style, height) in [("emboss", 1.4001), ("deboss", 1.2)] {
            l.surface = style.into();
            let mesh = l.render(&mut e, &|| false).unwrap();
            assert_eq!(mesh.len(), 1);
            assert!((mesh[0].bounds().unwrap().size()[2] - height).abs() < 0.001);
        }
        l.text1.text = "🦀".into();
        assert!(l.render(&mut e, &|| false).unwrap_err().contains("glyph"));
        l.text1.text = "Long washer label that cannot fit".into();
        assert!(l.render(&mut e, &|| false).unwrap_err().contains("fit"));
    }
}
