//! Gridfinity rugged storage box by smkent and bulbasaur0. See the bundled CC BY-SA license.
mod export;
pub(crate) mod interior;
mod nameplate;
mod panel;
use nameplate::Holder;
type Generated = (Arc<Geometry>, String, Option<Holder>);
pub(crate) use export::CREDIT;
pub(crate) use panel::Pause;
pub mod ui;
use scad_engine::{Engine, Geometry, Job, MemoryFiles};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;
macro_rules! source {
    ($file:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../apps/generators/src/cases/models/",
            $file
        ))
    };
}
mod scad;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Part {
    Base,
    Lid,
    Latch,
    Clip,
    Handle,
    Label,
    #[default]
    Open,
    Closed,
    Exploded,
}
impl Part {
    pub fn key(self) -> &'static str {
        match self {
            Self::Base => "bottom",
            Self::Lid => "top",
            Self::Latch => "latch",
            Self::Clip => "stacking_latch",
            Self::Handle => "handle",
            Self::Label => "label",
            Self::Open | Self::Exploded => "assembled_open",
            Self::Closed => "assembled_closed",
        }
    }
    pub fn assembly(self) -> bool {
        matches!(self, Self::Open | Self::Closed | Self::Exploded)
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Design {
    width: u8,
    depth: u8,
    bottom: u8,
    lid: u8,
    base: String,
    stack: bool,
    hold_bins: bool,
    seal: String,
    corners: bool,
    grip: bool,
    stops: bool,
    clips: bool,
    latch: String,
    third: bool,
    handle: bool,
    label: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    insert: Option<Box<crate::labels::Label>>,
    text: String,
    size: f64,
    screw: u8,
    window: bool,
    sheet: f64,
    play: f64,
    layer: f64,
    bars: bool,
}
impl Default for Design {
    fn default() -> Self {
        Self {
            width: 6,
            depth: 5,
            bottom: 4,
            lid: 2,
            base: "minimal".into(),
            stack: false,
            hold_bins: true,
            seal: "wedge".into(),
            corners: true,
            grip: true,
            stops: true,
            clips: false,
            latch: "clip".into(),
            third: false,
            handle: false,
            label: true,
            insert: None,
            text: "Tool kit".into(),
            size: 8.,
            screw: 30,
            window: false,
            sheet: 1.5875,
            play: 0.25,
            layer: 0.2,
            bars: true,
        }
    }
}
impl Design {
    pub fn fixture(window: bool) -> Self {
        Self {
            window,
            ..Default::default()
        }
    }
    pub(crate) fn shell(&self) -> Self {
        Self {
            insert: None,
            ..self.clone()
        }
    }
    pub(crate) fn queue_parts(&self) -> Vec<crate::queue::Job> {
        self.parts()
            .into_iter()
            .map(|(part, n)| {
                if part == Part::Label
                    && let Some(label) = &self.insert
                {
                    return crate::queue::Job::Label {
                        label: label.clone(),
                        copies: 1,
                    };
                }
                crate::queue::Job::Case {
                    case: Box::new(self.shell()),
                    part,
                    copies: n as u16,
                }
            })
            .collect()
    }
    pub(crate) fn validate_part(&self, part: Part) -> Result<(), String> {
        self.validate()?;
        if !self.parts().iter().any(|(p, _)| *p == part) {
            return Err("Select an enabled, printable case part.".into());
        }
        Ok(())
    }
    fn handle(&self) -> bool {
        self.handle && self.width >= 4 && self.bottom >= 6
    }
    fn label(&self) -> bool {
        self.label && self.width >= 3
    }
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=12).contains(&self.width)
            || !(1..=12).contains(&self.depth)
            || !(3..=30).contains(&self.bottom)
            || !(1..=10).contains(&self.lid)
        {
            return Err(
                "Choose 1–12 cells across and deep, a 3–30 U base and a 1–10 U lid.".into(),
            );
        }
        if !matches!(self.latch.as_str(), "clip" | "draw")
            || !matches!(
                self.base.as_str(),
                "minimal" | "thick" | "enabled" | "enabled_full"
            )
            || !matches!(
                self.seal.as_str(),
                "wedge" | "none" | "square" | "filament-1.75mm"
            )
            || !matches!(self.screw, 30 | 40)
        {
            return Err("Check the base, seal, latch and screw options.".into());
        }
        if self.latch == "draw" && self.bottom + self.lid < 9 {
            return Err("Draw latches need at least 9 U total height.".into());
        }
        if self.text.len() > 60
            || !self.text.bytes().all(|b| (32..=126).contains(&b))
            || !(3.0..=20.).contains(&self.size)
        {
            return Err(
                "Use up to 60 printable English characters and a text size of 3–20 mm.".into(),
            );
        }
        if self.window && self.stack && self.lid < 2 {
            return Err("Clear stacking needs a lid of at least 2 U.".into());
        }
        if !(1.0..=3.).contains(&self.sheet)
            || !(0.1..=0.6).contains(&self.play)
            || !(0.1..=0.32).contains(&self.layer)
        {
            return Err("Check sheet thickness, clearance and layer height.".into());
        }
        Ok(())
    }
    fn parameters(&self, part: Part) -> serde_json::Value {
        json!({"Part":part.key(),"$fa":5,"$fs":0.5,"Width":self.width,"Length":self.depth,
            "Bottom_Height":self.bottom,"Top_Height":self.lid,"Gridfinity_Base_Style":self.base,
            "Gridfinity_Stackable":self.stack,"Hold_Bins":self.hold_bins,"Lip_Seal_Type":self.seal,
            "Reinforced_Corners":self.corners,"Top_Grip":self.grip,"Hinge_End_Stops":self.stops,
            "Stacking_Latches":self.clips&&self.depth>=2,"Latch_Type":self.latch,"Third_Hinge":self.third&&self.width>=5,
            "Handle":self.handle(),"Label":self.label(),"Label_Text":if self.label(){self.text.trim()}else{""},"Label_Text_Size":self.size,
            "Rib_Width":if self.screw==30{4}else{6},"Latch_Width":if self.screw==30{22}else{28},
            "Panel_X":42*u32::from(self.width)-14,"Panel_Y":42*u32::from(self.depth)-14,
            "Seat_Z":self.seat(),"Resume_Z":f64::from(self.insertion().after)*self.layer,
            "Play":self.play,"Layer_MM":self.layer,"Crossbars":self.bars})
    }
    pub fn render(
        &self,
        engine: &mut Engine,
        part: Part,
        angle: u8,
        hardware: bool,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<Arc<Geometry>, String> {
        if part == Part::Label && self.insert.is_some() {
            self.verify_insert()?;
            return self
                .artwork(engine, cancelled)
                .map(|m| Arc::new(Geometry::Solid(m)));
        }
        self.generate(engine, Some(part), angle, hardware, cancelled)
            .map(|p| p.0)
    }
    fn sources(
        &self,
        engine: &mut Engine,
        requested: Option<Part>,
        angle: u8,
        hardware: bool,
    ) -> Result<(MemoryFiles, String), String> {
        let part = requested.unwrap_or(Part::Base);
        let mut files = MemoryFiles::default();
        let mut lib = source!("rugged-box-library.scad").replace(
            "translate([0, 0, -delta])",
            "translate([0, 0, -delta - 0.001])",
        );
        // Printed plastic is opaque. Translucent coplanar triangles obscure the lettering.
        lib = lib
            .replace("color(rb_color($b_part), 0.8)", "color(rb_color($b_part))")
            .replace("color(\"mintcream\", 0.8)", "color(\"mintcream\")");
        if self.insert.is_some() && part.assembly() {
            lib = lib.replace("            _box_label();", "            union() {}");
        } else if self.label() && (part.assembly() || part == Part::Label) {
            let font = crate::labels::case_font(engine, &self.text)?;
            lib = lib.replace(
                "$b_label_text, size=",
                &format!("$b_label_text, font={:?}, size=", font),
            );
        }
        if part.assembly() {
            let lift = if part == Part::Exploded {
                (u16::from(self.bottom) * 7).max(40)
            } else {
                0
            };
            lib = lib.replace(
                "rotate([240, 0, 0])",
                &format!(
                    "translate([0,0,{lift}]) rotate([{},0,0])",
                    360 - u16::from(angle)
                ),
            );
            if !hardware {
                for name in ["handle", "latch", "stacking_latch"] {
                    for view in ["box-preview", "box-preview-open"] {
                        lib = lib
                            .replace(&format!("rbox_{name}(placement=\"{view}\");"), "union() {}");
                    }
                }
            }
        }
        files.insert("rugged-box-library.scad", lib.into_bytes());
        macro_rules! add {
            ($n:literal) => {
                files.insert($n, source!($n).as_bytes().to_vec())
            };
        }
        add!("gridfinity-rebuilt-openscad/standard.scad");
        add!("gridfinity-rebuilt-openscad/gridfinity-rebuilt-utility.scad");
        add!("gridfinity-rebuilt-openscad/gridfinity-rebuilt-baseplate.scad");
        let mut main=source!("rugged-box-gridfinity.scad").replace("\r\n","\n")
            .replace("mirror([0, 0, 1])\n                gridfinity_bottom_base(","translate([0,0,0.001]) mirror([0,0,1]) gridfinity_bottom_base(")
            .replace("rbox_interior_base(height=stackable_plate_offset);","if (Top_Height == 1) translate([0,0,Wall_Thickness-0.1]) gridfinity_rectangle(adjust=0.2,height=stackable_plate_offset+0.1); else rbox_interior_base(height=stackable_plate_offset);")
            ;
        if self.window {
            main = main.replace("            custom_top();", "            window_lid();");
            main.push('\n');
            main.push_str(source!("window.scad"));
        } else {
            main=main.replace("            custom_top_interior_grid();","            custom_top_interior_grid(); if (Gridfinity_Stackable && Hold_Bins) bin_feet();");
        }
        main.push('\n');
        main.push_str(source!("bin-feet.scad"));
        Ok((files, main))
    }
    fn generate(
        &self,
        engine: &mut Engine,
        requested: Option<Part>,
        angle: u8,
        hardware: bool,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<Generated, String> {
        let part = requested.unwrap_or(Part::Base);
        self.validate()?;
        let (mut files, mut main) = self.sources(engine, requested, angle, hardware)?;
        // Evaluate the vendor holder equations in the same rbox_for_bottom scope.
        let action = if requested.is_none() {
            "cube(1); if(false)"
        } else {
            "gridfinity_box_part()"
        };
        main=main.replace("        gridfinity_box_part()", &format!(r#"        rbox_for_bottom() echo("FEATURES", _label_enabled(), _handle_enabled(), _label_size());
        rbox_for_bottom() echo("MOUNT", _label_size()[0]-1, _label_size()[1], -($b_inner_length/2+$b_wall_thickness+$b_lip_thickness+0.001), $b_outer_height-_label_space()[1]/2);
        {action}"#));

        let defs = self.parameters(part);
        let overrides: Vec<_> = defs
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.to_string()))
            .collect();
        files.insert("case.scad", main.into_bytes());
        let result = engine.render(&Job {
            path: "case.scad",
            files: &files,
            overrides: &overrides,
            options: Default::default(),
            cancelled,
        });
        let mut screws = String::new();
        let mut mount = None;
        let mut slot = None;
        let mut hinge = None;
        for line in result.log() {
            if let Some((_, values)) = line.text.split_once("\"MOUNT\", ") {
                mount = Holder::parse(values);
            }
            if let Some((_, values)) = line.text.split_once("\"WINDOW\", ") {
                hinge = values
                    .split(", ")
                    .map(str::parse::<f64>)
                    .collect::<Result<Vec<_>, _>>()
                    .ok()
                    .and_then(|v| v.try_into().ok());
            }
            if let Some((_, v)) = line.text.split_once("Box total screws needed: ") {
                screws = v.trim_end_matches('"').into();
            }
            if let Some((_, v)) = line.text.split_once("\"FEATURES\", ") {
                let mut fields = v.split(", ");
                let label = fields.next() == Some("true");
                let handle = fields.next() == Some("true");
                if self.label() && !label {
                    return Err("Widen the case or disable the slide-in label.".into());
                }
                if self.handle() && !handle {
                    return Err("Increase the base height or disable the handle.".into());
                }
                slot = fields.next().and_then(|w| {
                    Some((
                        w.trim_start_matches('[').parse::<f64>().ok()?,
                        fields.next()?.trim_end_matches(']').parse::<f64>().ok()?,
                    ))
                });
            }
        }
        if result.aborted || result.has_errors() {
            return Err(result
                .log()
                .last()
                .map(|l| l.text)
                .unwrap_or_else(|| "Case generation failed.".into()));
        }
        let g = result.rendered.geometry.ok_or("Empty case.")?;
        let Geometry::Solid(m) = g.as_ref() else {
            return Err("Expected a solid case.".into());
        };
        if m.triangles.is_empty() {
            return Err("Empty case part.".into());
        }
        if part == Part::Label {
            let (w, h) = slot.ok_or("Missing nameplate dimensions.")?;
            let [x, y, _] = m.bounds().ok_or("Empty label.")?.size();
            if x > w + 0.01 || y > h + 0.01 {
                return Err("Shorten the label or reduce the text size.".into());
            }
        }
        if (self.window || self.insert.is_some()) && part.assembly() {
            let mut scene = m.clone();
            if let Some(label) = self.inserted() {
                let holder = mount.ok_or("Missing nameplate placement.")?;
                holder.check(label)?;
                let mut plate = self.artwork(engine, cancelled)?;
                holder.mount(&mut plate);
                scene.append(&plate);
            }
            if self.window {
                scene.append(&self.sheet_mesh(
                    part,
                    angle,
                    hinge.ok_or("Missing acrylic hinge dimensions.")?,
                ));
            }
            return Ok((Arc::new(Geometry::Solid(scene)), screws, mount));
        }
        Ok((g, screws, mount))
    }
}
#[cfg(test)]
mod tests;
