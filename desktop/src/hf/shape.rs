//! Stable cell addresses: 40 main, then four in each rotated front section.
use super::Case;
use crate::{
    bin::Bin,
    layout::{Layout, Section, Tile},
};

#[derive(Clone, Copy)]
pub struct Cell {
    pub bit: u64,
    pub section: Section,
    pub x: u8,
    pub y: u8,
    pub rect: [f64; 4],
}
pub fn bit(section: Section, x: u8, y: u8) -> u64 {
    let (base, w, d) = match section {
        Section::Main => (0, 10, 4),
        Section::Left => (40, 2, 2),
        Section::Right => (44, 2, 2),
    };
    if x >= w || y >= d {
        return 0;
    }
    1u64 << (base + y * w + x)
}
pub fn cells(case: Case, mask: u64) -> Vec<Cell> {
    let mut out = Vec::new();
    for r in Layout::for_case(case).regions() {
        let [w, d] = r.pitch;
        for y in 0..r.cells[1] {
            for x in 0..r.cells[0] {
                let bit = bit(r.section, x, y);
                if mask & bit != 0 {
                    out.push(Cell {
                        bit,
                        section: r.section,
                        x,
                        y,
                        rect: [
                            r.origin[0] + f64::from(x) * w,
                            r.origin[1] + f64::from(y) * d,
                            w,
                            d,
                        ],
                    });
                }
            }
        }
    }
    out
}
pub fn bounds(cells: &[Cell]) -> [f64; 4] {
    let mut lo = [f64::MAX; 2];
    let mut hi = [f64::MIN; 2];
    for c in cells {
        for i in 0..2 {
            lo[i] = lo[i].min(c.rect[i]);
            hi[i] = hi[i].max(c.rect[i] + c.rect[i + 2]);
        }
    }
    [lo[0], lo[1], hi[0] - lo[0], hi[1] - lo[1]]
}
pub fn validate(bin: &Bin, mask: u64) -> Result<(), String> {
    let h = bin.hf.ok_or("Choose an HF organizer.")?;
    if mask == 0 || mask >> 48 != 0 {
        return Err("Select cells inside the organizer.".into());
    }
    if bin
        != &(Bin {
            shape: Some(mask),
            ..h.case.bin()
        })
    {
        return Err("Custom footprints use an open HF bin with standard walls.".into());
    }
    let cells = cells(h.case, mask);
    let mut found = cells[0].bit;
    loop {
        let before = found;
        for c in &cells {
            if found & c.bit == 0 {
                continue;
            }
            for other in &cells {
                let [dx, dy] = [0, 1].map(|i| {
                    (c.rect[i] + c.rect[i + 2]).min(other.rect[i] + other.rect[i + 2])
                        - c.rect[i].max(other.rect[i])
                });
                if dx.min(dy) >= -0.001 && dx.max(dy) > 2. * (h.wall + h.gap + h.draft) {
                    found |= other.bit;
                }
            }
        }
        if found == mask {
            return Ok(());
        }
        if found == before {
            return Err("Join the selected cells along an edge to make one bin.".into());
        }
    }
}
pub fn tile(case: Case, mask: u64) -> Tile {
    Tile::new(
        0,
        0,
        Bin {
            shape: Some(mask),
            ..case.bin()
        },
    )
}
pub fn source(case: Case, mask: u64) -> String {
    let h = case.preset();
    let cells = cells(case, mask);
    let [x, y, w, d] = bounds(&cells);
    let mut code = String::from("$fn=32; module outline(){ union(){\n");
    for c in cells {
        let [left, top, a, b] = c.rect;
        code.push_str(&format!(
            "translate([{:.5},{:.5}]) square([{:.5},{:.5}]);\n",
            left - x - w / 2. - 0.001,
            y + d / 2. - top - b - 0.001,
            a + 0.002,
            b + 0.002
        ));
    }
    // Offset the entire union so touching sections share one cavity. Keep
    // straight walls within the narrowest part of the organizer's draft.
    let inset = h.gap / 2. + h.draft;
    let wall = h.wall;
    let height = h.height;
    code.push_str(&format!(
        "}} }}
module profile(t) {{offset(r=2) offset(delta=-2-t) outline();}}
difference() {{
 linear_extrude(height={height}) profile({inset});
 translate([0,0,{wall}]) linear_extrude(height={height}) profile({inset}+{wall});
}}"
    ));
    code
}

#[test]
fn seven_cell_bin_crosses_the_front_seam() {
    use crate::project::{Project, open, save};
    let mask = (15u64 << 40) | (7 << 30);
    let case = Case::Medium;
    let mut layout = Layout::for_case(case);
    let t = tile(case, mask);
    assert!(tile(case, 1 | 1 << 11).bin.validate().is_err());
    layout.add(t.clone()).unwrap();
    assert_eq!(layout.used_cells(), 7.);
    assert_eq!(layout.blocked(None), mask);
    assert!(layout.add(t.clone()).is_err());
    assert!(t.covers(Section::Left, 4, 4));
    assert!(t.covers(Section::Main, 5, 7));
    assert!(!t.covers(Section::Main, 7, 7));
    layout.add(Tile::new(0, 0, case.bin())).unwrap();
    layout.validate().unwrap();
    let jobs = layout.jobs(&[]).unwrap();
    let mut engine = scad_engine::Engine::default();
    let geo = t.bin.render(&mut engine, &|| false).unwrap();
    let scad_engine::Geometry::Solid(m) = geo.as_ref() else {
        panic!()
    };
    let size = m.bounds().unwrap().size();
    assert!(
        (size[0] - 120.24).abs() < 0.02 && (size[1] - 135.14).abs() < 0.02,
        "{size:?}"
    );
    assert!((size[2] - 49.25).abs() < 0.01);
    // A single watertight surface, including the floor across the pitch change.
    let mut edges = std::collections::HashMap::new();
    let mut adjacent = vec![Vec::new(); m.vertices.len()];
    for &[a, b, c] in &m.triangles {
        for (u, v) in [(a, b), (b, c), (c, a)] {
            *edges.entry((u.min(v), u.max(v))).or_insert(0) += 1;
            adjacent[u as usize].push(v as usize);
        }
    }
    assert!(edges.values().all(|n| *n == 2));
    let mut stack = vec![m.triangles[0][0] as usize];
    while let Some(i) = stack.pop() {
        stack.append(&mut adjacent[i]);
    }
    assert!(adjacent.iter().all(Vec::is_empty));
    layout.render(&mut engine, &|| false).unwrap();
    let project = Project {
        layout,
        jobs,
        ..Default::default()
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("seven.mwb");
    save(&path, &project).unwrap();
    assert_eq!(open(&path).unwrap(), project);
}
