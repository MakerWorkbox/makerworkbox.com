use super::{BTreeMap, Deserialize, Layout, Project, Value, decode, parse};
use crate::{
    bin::{Bin, Label, Lip, Placement},
    hf::{Case, Distribution},
    layout::{Section, Tile},
    project::History,
    tools::{Pocket, Shape, Tools},
};

type Fields = BTreeMap<String, String>;

fn query(raw: &str) -> Result<Fields, String> {
    let mut out = Fields::new();
    let decode_form = |s: &str| decode(&s.replace('+', " "));
    for item in raw
        .trim_start_matches('?')
        .split('&')
        .filter(|s| !s.is_empty())
    {
        let (key, value) = item.split_once('=').ok_or("Invalid generator settings.")?;
        if out.insert(decode_form(key)?, decode_form(value)?).is_some() {
            return Err("Duplicate generator setting.".into());
        }
    }
    Ok(out)
}

fn field<T: std::str::FromStr>(q: &mut Fields, key: &str, default: T) -> Result<T, String> {
    match q.remove(key) {
        None => Ok(default),
        Some(v) => v
            .parse()
            .map_err(|_| format!("Invalid web setting “{key}”.")),
    }
}

fn case(key: &str) -> Result<Case, String> {
    match key {
        "short" => Ok(Case::Legacy),
        "high" => Ok(Case::Medium),
        "tall" => Ok(Case::Large),
        _ => Err("Unknown HF case.".into()),
    }
}

fn finish(
    mut b: Bin,
    q: &mut Fields,
    notes: &mut Vec<String>,
    context: &str,
) -> Result<Bin, String> {
    b.columns = field(q, "columns", b.columns)?;
    b.rows = field(q, "rows", b.rows)?;
    let f = &mut b.finish;
    if let Some(style) = q.remove(if b.hf.is_some() { "label" } else { "style" }) {
        f.label = match style.as_str() {
            "adhesive" => Label::Adhesive,
            "cullenect" | "v2" => Label::Snap,
            "none" | "disabled" => Label::None,
            _ => return Err("Unknown label type.".into()),
        };
    }
    if let Some(pos) = q.remove("position") {
        f.placement = match pos.as_str() {
            "left" => Placement::Left,
            "right" => Placement::Right,
            "center" => Placement::Center,
            "fill" => Placement::Fill,
            _ => return Err("Unknown shelf position.".into()),
        };
    }
    // FormData includes inputs whose enclosing panels are hidden.
    if f.label != Label::Adhesive {
        q.remove("ledge");
    } else if q.get("ledge").is_some_and(|s| s == "custom") {
        let width = q
            .remove("customTape")
            .ok_or("Enter the custom tape width.")?;
        q.insert("ledge".into(), width);
    }
    q.remove("customTape");
    if f.label != Label::Adhesive
        || f.placement == Placement::Fill
        || q.get("tapeLength").is_some_and(String::is_empty)
    {
        q.remove("tapeLength");
    }
    if f.label == Label::None
        || (b.hf.is_some() && f.label != Label::Snap)
        || (f.label == Label::Adhesive && f.placement == Placement::Fill)
    {
        q.remove("units");
    }
    if let Some(h) = &mut b.hf {
        if let Some(s) = q.remove("across") {
            b.columns = s
                .parse::<u8>()
                .ok()
                .and_then(|n| n.checked_add(1))
                .ok_or("Invalid HF dividers.")?
        }
        if let Some(s) = q.remove("along") {
            b.rows = s
                .parse::<u8>()
                .ok()
                .and_then(|n| n.checked_add(1))
                .ok_or("Invalid HF dividers.")?
        }
        h.scoop = field(q, "scoop", h.scoop)?;
        h.pitch_x = field(q, "pitchX", h.pitch_x)?;
        h.pitch_y = field(q, "pitchY", h.pitch_y)?;
        h.height = field(q, "height", h.height)?;
        h.draft = field(q, "draft", h.draft)?;
        h.wall = field(q, "wall", h.wall)?;
        let floor = field(q, "floorThickness", h.floor())?;
        h.set_floor(floor);
        h.gap = field(q, "gap", h.gap)?;
        h.gap_y = field(q, "gapY", h.gap_y)?;
        h.reinforcement = field(q, "reinforcement", h.reinforcement)?;
        h.slope = field(q, "slope", h.slope)?;
        h.distribution = match q.remove("distribution").as_deref() {
            Some("each") => Distribution::Each,
            Some("columns") => Distribution::Columns,
            Some("rows") => Distribution::Rows,
            Some("one") | None => Distribution::One,
            _ => return Err("Invalid label distribution.".into()),
        };
        if f.label == Label::Snap {
            let tenths = field(q, "units", 1.0_f64)? * 10.;
            if tenths.fract() != 0. {
                return Err("Use HF label widths in 0.1 U steps.".into());
            }
            h.snap_tenths = tenths as u8;
        }
        if f.label == Label::Adhesive {
            h.tape_width = Some(field(q, "ledge", f64::from(f.tape))?);
            if f.placement != Placement::Fill && q.get("tapeLength").is_some_and(|s| !s.is_empty())
            {
                h.tape_length = Some(field(q, "tapeLength", 0.)?);
            }
        }
    } else {
        b.height = field(q, "height", b.height)?;
        if let Some(lip) = q.remove("lip") {
            f.lip = match lip.as_str() {
                "normal" => Lip::Standard,
                "reduced" => Lip::Reduced,
                "reduced_double" => {
                    notes.push(format!(
                        "{context} uses a reduced lip in place of the legacy double reduced lip."
                    ));
                    Lip::Reduced
                }
                "minimum" => Lip::Minimum,
                "none" => Lip::None,
                _ => return Err("Unsupported stacking lip.".into()),
            };
        }
        if let Some(wall) = q.remove("wall") {
            f.front = match wall.as_str() {
                "front" => true,
                "back" => false,
                _ => return Err("Choose a front or back label wall.".into()),
            };
        }
        if f.label != Label::None {
            f.units = field(q, "units", f.units)?;
        }
        if f.label == Label::Adhesive {
            let tape = field(q, "ledge", f64::from(f.tape))?;
            let limit = (7. * f64::from(b.height) - 10.)
                .min(42. * f64::from(b.depth) / f64::from(b.rows) - 14.)
                .min(36.);
            if !(1.0..=limit).contains(&tape) {
                return Err("Choose tape that fits the Gridfinity bin.".into());
            }
            f.tape = tape.round().min(limit.floor()) as u8;
            if tape.fract() != 0. {
                notes.push(format!("{context} uses {} mm tape, the nearest whole width that fits, in place of {tape} mm.", f.tape));
            }
        }
        for (key, flag) in [
            ("scoop", &mut b.scoop),
            ("magnets", &mut b.magnets),
            ("screws", &mut b.screws),
            ("notches", &mut f.notches),
        ] {
            if let Some(s) = q.remove(key) {
                *flag = match s.as_str() {
                    "on" | "true" | "1" => true,
                    "off" | "false" | "0" => false,
                    _ => return Err(format!("Invalid web setting “{key}”.")),
                };
            }
        }
    }
    let paint = q.get("paint").map(String::as_str).unwrap_or("plain");
    let plain = paint == "plain";
    let solid = paint == "single";
    let band = paint == "band";
    if plain {
        q.remove("paint");
        q.remove("bodyColor");
    }
    if plain || solid {
        q.remove("accent");
    }
    if !band {
        q.remove("band");
    }
    let lip = f.lip != Lip::None;
    let relief = lip
        && q.get("relief")
            .is_some_and(|s| matches!(s.as_str(), "on" | "true" | "1"));
    q.retain(|k, v| match k.as_str() {
        "clip" => lip && v.as_str() != "disabled",
        "sideX" | "sideY" => lip && v.as_str() != "1",
        "relief" => relief,
        "topHeight" | "topWidth" => relief,
        _ => true,
    });
    b.validate()
}

fn bin(raw: &str, hf: bool, notes: &mut Vec<String>) -> Result<Bin, String> {
    let mut q = query(raw)?;
    let mut b = if hf {
        let case = case(q.remove("profile").as_deref().unwrap_or("high"))?;
        // Legacy standalone links used one clearance for both axes.
        // Planner overrides, in contrast, apply independently to the profile.
        if let Some(gap) = q.get("gap").cloned() {
            q.entry("gapY".into()).or_insert(gap);
        }
        let mut b = case.bin();
        if case == Case::Large {
            b.width = 2;
            b.depth = 2
        }
        b.finish.label = Label::Adhesive;
        b
    } else {
        Bin::web_preset()
    };
    b.width = field(&mut q, "width", b.width)?;
    b.depth = field(&mut q, "depth", b.depth)?;
    let b = finish(
        b,
        &mut q,
        notes,
        if hf { "HF bin" } else { "Gridfinity bin" },
    )?;
    notes.push(format!(
        "Includes {} bin · {}.",
        if hf { "HF" } else { "Gridfinity" },
        b.size_label()
    ));
    omitted(&q, "bin", notes);
    Ok(b)
}

fn omitted(q: &Fields, what: &str, notes: &mut Vec<String>) {
    if !q.is_empty() {
        let keys = q
            .iter()
            .take(12)
            .map(|(key, value)| {
                let name = super::caption(key, 32);
                // Report known generator settings only. Other query parameters
                // could contain private text or links.
                if matches!(
                    key.as_str(),
                    "clip"
                        | "sideX"
                        | "sideY"
                        | "relief"
                        | "topHeight"
                        | "topWidth"
                        | "paint"
                        | "bodyColor"
                        | "accent"
                        | "band"
                        | "original_border_style"
                        | "original_part"
                        | "original_layer"
                        | "original_joint_adjustment"
                        | "printer"
                        | "bed_size"
                        | "manual_border"
                        | "magnets"
                        | "hollow"
                        | "click"
                        | "original_grid"
                        | "engine"
                ) && value.len() <= 32
                    && value
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"#.-_, ".contains(&c))
                {
                    format!("{name}={value}")
                } else {
                    name
                }
            })
            .collect::<Vec<_>>();
        notes.push(format!(
            "Skipped {what} settings · {}{}",
            keys.join(", "),
            if q.len() > keys.len() { "…" } else { "" }
        ));
    }
}

pub(super) fn apply(
    tools: &Fields,
    p: &mut Project,
    notes: &mut Vec<String>,
) -> Result<(), String> {
    let mut bins = Vec::new();
    for (key, hf) in [("#bins", false), ("#storehouse", true)] {
        if let Some(raw) = tools.get(key) {
            bins.push(bin(raw, hf, notes)?)
        }
    }
    if let Some(last) = bins.pop() {
        if let Some(first) = bins.pop() {
            // Use the same path as switching workspaces to retain both drafts.
            let mut history = History::default();
            history.edit(history.revision(), first)?;
            history.edit(history.revision(), last)?;
            history.choose_bin_system(p.layout.case.is_some())?;
            p.bin = history.bin();
            p.other_bin = history.project().other_bin.clone();
        } else {
            p.bin = last
        }
    }
    if let Some(raw) = tools.get("#gridclick") {
        let mut q = query(raw)?;
        let plate = &mut p.baseplate;
        for (key, target) in [
            ("plate_size", &mut plate.size),
            ("alignment", &mut plate.alignment),
        ] {
            if let Some(raw) = q.remove(key) {
                let (a, b) = raw
                    .split_once(',')
                    .ok_or("Check the web plate size and alignment.")?;
                *target = [
                    a.parse().map_err(|_| "Invalid plate width or alignment.")?,
                    b.parse().map_err(|_| "Invalid plate depth or alignment.")?,
                ];
            }
        }
        plate.chamfer = field(&mut q, "original_chamfer", plate.chamfer)?;
        plate.radius = field(&mut q, "plate_corner_radius", plate.radius)?;
        plate.joints = field(&mut q, "connector_intersection_puzzle", plate.joints)?;
        plate.separate = field(&mut q, "separate_edge_padding", plate.separate)?;
        q.retain(|key, value| {
            !matches!(
                (key.as_str(), value.as_str()),
                ("printer", "h3c")
                    | ("bed_size", "320,280")
                    | ("manual_border", "-1,-1")
                    | ("original_grid", "true")
                    | ("original_part", "body")
                    | ("original_layer", "0.2")
                    | ("original_border_style", "solid")
                    | ("original_joint_adjustment", "0")
                    | (
                        "magnets" | "hollow" | "click" | "connector_edge_puzzle",
                        "false"
                    )
            )
        });
        plate.validate()?;
        notes.push(format!(
            "Includes a {} × {} mm baseplate.",
            plate.size[0], plate.size[1]
        ));
        omitted(&q, "baseplate", notes);
    }
    if tools.contains_key("#cases") {
        notes.push("The case design stays on the web.".into())
    }
    if tools.contains_key("#enclosures") {
        notes.push("The enclosure design stays on the web.".into())
    }
    Ok(())
}

#[derive(Deserialize)]
struct WebLayout {
    profile: String,
    width: f64,
    depth: f64,
    height: u8,
    bins: Vec<WebTile>,
    #[serde(default)]
    interior: bool,
}
#[derive(Deserialize)]
struct WebTile {
    x: u8,
    y: u8,
    w: u8,
    d: u8,
    text: String,
    #[serde(default)]
    section: Option<String>,
    #[serde(default)]
    custom: BTreeMap<String, Value>,
    #[serde(default)]
    tool: Option<Tool>,
}
#[derive(Deserialize)]
struct Options {
    label: String,
    position: String,
    tape: u8,
    scoop: u8,
    #[serde(default, rename = "hfWall")]
    hf_wall: Option<f64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Tool {
    shape: String,
    width: f64,
    length: f64,
    depth: f64,
    clearance: f64,
    turn: u8,
    grips: bool,
    points: Option<Vec<[f64; 2]>>,
}
impl Tool {
    fn pockets(self) -> Result<Vec<Pocket>, String> {
        if self.turn > 3
            || !(1.0..=290.).contains(&self.width)
            || !(1.0..=290.).contains(&self.length)
            || !(0.5..=133.).contains(&self.depth)
            || !(0.0..=4.).contains(&self.clearance)
        {
            return Err("Invalid web tool pocket.".into());
        }
        let shape = match (self.shape.as_str(), self.points) {
            ("capsule", None) => Shape::Capsule,
            ("rectangle", None) => Shape::Rectangle,
            ("ellipse", None) => Shape::Ellipse,
            ("trace", Some(points))
                if (3..=180).contains(&points.len())
                    && [0, 1]
                        .iter()
                        .all(|&i| [0., 1.].iter().all(|&n| points.iter().any(|p| p[i] == n))) =>
            {
                let area: f64 = points
                    .iter()
                    .zip(points.iter().cycle().skip(1))
                    .map(|(a, b)| a[0] * b[1] - a[1] * b[0])
                    .sum();
                if area.abs() < 0.01 {
                    return Err("The traced web tool is too narrow.".into());
                }
                Shape::Outline(
                    points
                        .into_iter()
                        .map(|[x, y]| [x - 0.5, 0.5 - y])
                        .collect(),
                )
            }
            _ => return Err("Invalid web tool outline.".into()),
        };
        let mut pockets = vec![Pocket {
            name: "Tool".into(),
            width: self.width,
            length: self.length,
            depth: self.depth,
            clearance: self.clearance,
            angle: -90. * f64::from(self.turn),
            x: 0.,
            y: 0.,
            shape,
        }];
        if self.grips {
            // tool-bin.js places the two finger grips at the outside crossings
            // of the short axis, before applying quarter turns.
            let axis = usize::from(self.width < self.length);
            let span = [self.width, self.length][1 - axis];
            let mut edges = [-0.5, 0.5];
            if let Shape::Outline(path) = &pockets[0].shape {
                edges = [f64::INFINITY, f64::NEG_INFINITY];
                for (a, b) in path.iter().zip(path.iter().cycle().skip(1)) {
                    let positive = |n: f64| if axis == 0 { n > 0. } else { n < 0. };
                    if positive(a[axis]) == positive(b[axis]) {
                        continue;
                    }
                    let t = a[axis] / (a[axis] - b[axis]);
                    let hit = a[1 - axis] + t * (b[1 - axis] - a[1 - axis]);
                    edges = [edges[0].min(hit), edges[1].max(hit)];
                }
            }
            for edge in edges {
                let mut point = [0., 0.];
                point[1 - axis] = edge * span;
                for _ in 0..self.turn {
                    point = [point[1], -point[0]];
                }
                pockets.push(Pocket {
                    name: "Finger grip".into(),
                    shape: Shape::Ellipse,
                    width: 16.,
                    length: 16.,
                    x: point[0],
                    y: point[1],
                    angle: 0.,
                    depth: self.depth.min(8.),
                    clearance: 0.,
                });
            }
        }
        Ok(pockets)
    }
}
fn options(value: Option<&Value>, gf: bool) -> Result<Options, String> {
    let Some(value) = value else {
        return Ok(Options {
            label: "named".into(),
            position: "center".into(),
            tape: 9,
            scoop: 0,
            hf_wall: None,
        });
    };
    let o: Options = parse(value.clone())?;
    let valid_color = |k: &str| {
        value.get(k).is_none_or(|v| {
            v.as_str().is_some_and(|s| {
                s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|c| c.is_ascii_hexdigit())
            })
        })
    };
    if !matches!(o.label.as_str(), "named" | "snap" | "adhesive" | "none")
        || !matches!(o.position.as_str(), "left" | "right" | "center" | "fill")
        || !matches!(o.tape, 6 | 9 | 12 | 18 | 24)
        || value.get("hfWall").is_some_and(Value::is_null)
        || o.hf_wall.is_some_and(|n| ![0.8, 1.2].contains(&n))
        || !(if gf {
            o.scoop <= 1
        } else {
            matches!(o.scoop, 0 | 12 | 18 | 24 | 32 | 40)
        })
        || !valid_color("bodyColor")
        || !valid_color("accent")
        || value
            .get("band")
            .is_some_and(|v| !v.as_f64().is_some_and(|n| n >= 0.2))
        || !matches!(
            value.get("paint").map(Value::as_str),
            None | Some(Some(
                "plain" | "single" | "shelf" | "rim" | "labelRim" | "band"
            ))
        )
    {
        return Err("Invalid web layout options.".into());
    }
    Ok(o)
}

pub(super) fn layout(value: Value, notes: &mut Vec<String>) -> Result<Layout, String> {
    let gf = value["profile"] == "gf";
    let o = options(value.get("options"), gf)?;
    if value.get("caseQuery").is_some_and(|v| {
        !gf || value["interior"] != true
            || !v.as_str().is_some_and(|s| s.encode_utf16().count() <= 5000)
    }) {
        return Err("Invalid linked case.".into());
    }
    if value["options"]["paint"]
        .as_str()
        .is_some_and(|p| p != "plain")
    {
        notes.push("Layout colors use the desktop palette.".into());
    }
    if !value["bins"].as_array().is_some_and(|a| {
        a.len() <= 576
            && a.iter().all(|b| {
                b.get("tool").is_none_or(|v| {
                    v.is_object()
                        && gf
                        && b.get("custom").is_none()
                        && v.get("points").is_none_or(Value::is_array)
                }) && b.get("section").is_none_or(Value::is_string)
            })
    }) {
        return Err("Invalid web bins.".into());
    }
    let plan: WebLayout = parse(value)?;
    if plan.interior {
        notes.push("The case interior opens as a drawer without the linked case.".into())
    }
    let mut layout = Layout {
        case: if gf { None } else { Some(case(&plan.profile)?) },
        width: plan.width,
        depth: plan.depth,
        height: plan.height,
        ..Default::default()
    };
    layout.validate()?;
    let mut skipped = Fields::new();
    for (index, t) in plan.bins.into_iter().enumerate() {
        if t.text.encode_utf16().count() > 60
            || !(1..=if gf { 7 } else { 10 }).contains(&t.w)
            || !(1..=if gf { 7 } else { 10 }).contains(&t.d)
        {
            return Err("Invalid web bin dimensions or name.".into());
        }
        let mut b = layout.new_bin(t.w, t.d);
        if gf {
            b.finish.lip = Lip::Reduced;
            b.scoop = o.scoop > 0
        } else if let Some(h) = &mut b.hf {
            h.scoop = f64::from(o.scoop);
            // The website keeps a 1.2 mm floor once a layout selects its wall thickness.
            if let Some(wall) = o.hf_wall {
                h.wall = wall;
                h.floor = Some(1.2);
            }
        }
        b.finish.label = match o.label.as_str() {
            "adhesive" => Label::Adhesive,
            "snap" => Label::Snap,
            "named" if !t.text.trim().is_empty() => Label::Snap,
            _ => Label::None,
        };
        b.finish.tape = o.tape;
        let mut q = Fields::from([("position".into(), o.position.clone())]);
        for (k, v) in t.custom {
            let s = match v {
                Value::String(s) => s,
                Value::Number(_) | Value::Bool(_) => v.to_string(),
                _ => return Err("Invalid web bin setting.".into()),
            };
            if k.len() > 31
                || !k.starts_with(|c: char| c.is_ascii_lowercase())
                || !k.bytes().all(|b| b.is_ascii_alphanumeric())
                || s.encode_utf16().count() > 60
            {
                return Err("Invalid web bin setting.".into());
            }
            q.insert(k, s);
        }
        if let Some(tool) = t.tool {
            b.scoop = false;
            b.finish.label = Label::None;
            b.tools = Some(
                Tools {
                    pockets: tool.pockets()?,
                }
                .into(),
            );
        }
        let mut tile = Tile::new(
            t.x,
            t.y,
            finish(b, &mut q, notes, &format!("Layout bin {}", index + 1))?,
        );
        skipped.extend(q);
        tile.name = t.text;
        tile.section = match t.section.as_deref() {
            None => Section::Main,
            Some("left") => Section::Left,
            Some("right") => Section::Right,
            _ => return Err("Unknown HF section.".into()),
        };
        layout.tiles.push(tile);
    }
    omitted(&skipped, "layout bin", notes);
    let was_legacy = layout.legacy_hf();
    let layout = layout.into_current()?;
    if was_legacy && !layout.legacy_hf() {
        notes.push(
            "The HF layout fits the standard 10 × 4 case. Bin positions are unchanged.".into(),
        );
    }
    Ok(layout)
}
