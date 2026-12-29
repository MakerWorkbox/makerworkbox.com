use crate::{
    bin::Bin,
    hf::Case,
    queue::{self, Job},
};
use scad_engine::{Engine, Geometry, Mesh};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

mod context;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Section {
    #[default]
    Main,
    Left,
    Right,
}
impl Section {
    fn main(&self) -> bool {
        *self == Self::Main
    }
    pub fn orient<T>(self, [w, d]: [T; 2]) -> [T; 2] {
        if self.main() { [w, d] } else { [d, w] }
    }
}
#[derive(Clone, Copy)]
pub struct Region {
    pub section: Section,
    pub cells: [u8; 2],
    pub origin: [f64; 2],
    pub pitch: [f64; 2],
    edges: [bool; 4],
}
impl Region {
    pub fn size(self) -> [f64; 2] {
        [0, 1].map(|i| self.pitch[i] * f64::from(self.cells[i]))
    }
    /// Half-cell bounds. Index 1 is the old grid origin, leaving index 0
    /// available for a back or left half-cell strip.
    pub fn bounds(self) -> [[u8; 2]; 2] {
        let [n, e, s, w] = self.edges.map(u8::from);
        [
            [1 - w, 1 - n],
            [1 + 2 * self.cells[0] + e, 1 + 2 * self.cells[1] + s],
        ]
    }
    pub fn pick(self, point: [f64; 2]) -> Option<[u8; 2]> {
        let [lo, hi] = self.bounds();
        let pos = [0, 1].map(|i| 1. + 2. * (point[i] - self.origin[i]) / self.pitch[i]);
        (0..2)
            .all(|i| (f64::from(lo[i])..f64::from(hi[i])).contains(&pos[i]))
            .then(|| pos.map(|n| n as u8))
    }
    pub fn rect(self, t: &Tile) -> [f64; 4] {
        if let (Some(mask), Some(h)) = (t.bin.shape, t.bin.hf) {
            return crate::hf::shape::bounds(&crate::hf::shape::cells(h.case, mask));
        }
        let [x, y] = t.start();
        let [w, d] = t.span();
        [
            self.origin[0] + (f64::from(x) - 1.) * self.pitch[0] / 2.,
            self.origin[1] + (f64::from(y) - 1.) * self.pitch[1] / 2.,
            f64::from(w) * self.pitch[0] / 2.,
            f64::from(d) * self.pitch[1] / 2.,
        ]
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tile {
    #[serde(default, skip_serializing_if = "Section::main")]
    pub section: Section,
    pub x: u8,
    pub y: u8,
    /// Subtract half a cell from each flagged coordinate. This includes the optional left and back strips.
    #[serde(default, skip_serializing_if = "no_offset")]
    pub offset: [bool; 2],
    pub bin: Bin,
    pub name: String,
}
fn no_offset(offset: &[bool; 2]) -> bool {
    *offset == [false; 2]
}
impl Tile {
    pub fn new(x: u8, y: u8, bin: Bin) -> Self {
        Self {
            section: Section::Main,
            x,
            y,
            offset: [false; 2],
            bin,
            name: String::new(),
        }
    }
    /// Half-cell coordinates relative to the same origin as Region::bounds.
    pub fn start(&self) -> [u8; 2] {
        [0, 1].map(|i| {
            [self.x, self.y][i]
                .saturating_mul(2)
                .saturating_add(u8::from(!self.offset[i]))
        })
    }
    pub fn set_start(&mut self, start: [u8; 2]) {
        [self.x, self.y] = start.map(|n| n / 2);
        self.offset = start.map(|n| n % 2 == 0);
    }
    pub fn placed_bin(&self) -> Bin {
        let mut b = self.bin.clone();
        b.half_pitch |= b.hf.is_none() && self.offset.contains(&true);
        b
    }
    pub fn span(&self) -> [u8; 2] {
        self.section.orient(self.bin.half_units())
    }
    pub fn covers(&self, section: Section, x: u8, y: u8) -> bool {
        if let Some(mask) = self.bin.shape {
            return x > 0
                && y > 0
                && mask & crate::hf::shape::bit(section, (x - 1) / 2, (y - 1) / 2) != 0;
        }
        self.section == section && self.contains(x, y)
    }
    pub fn contains(&self, x: u8, y: u8) -> bool {
        let [left, top] = self.start();
        let [w, d] = self.span();
        x >= left && y >= top && x - left < w && y - top < d
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub case: Option<Case>,
    /// Include a 21 mm strip on each selected side (north, east, south, west).
    #[serde(default, skip_serializing_if = "no_edges")]
    pub half_edges: [bool; 4],
    /// Share of the remaining width and depth on the left and front.
    #[serde(
        default = "default_alignment",
        skip_serializing_if = "is_default_alignment"
    )]
    pub alignment: [f64; 2],
    pub width: f64,
    pub depth: f64,
    pub height: u8,
    pub tiles: Vec<Tile>,
}
fn default_alignment() -> [f64; 2] {
    [0., 1.]
}
fn is_default_alignment(value: &[f64; 2]) -> bool {
    *value == default_alignment()
}
pub(crate) fn no_edges(edges: &[bool; 4]) -> bool {
    !edges.contains(&true)
}
impl Default for Layout {
    fn default() -> Self {
        Self {
            case: None,
            half_edges: [false; 4],
            alignment: default_alignment(),
            width: 420.,
            depth: 294.,
            height: 4,
            tiles: vec![],
        }
    }
}
pub fn tile_color(i: usize) -> [u8; 3] {
    [
        [64, 178, 157],
        [99, 153, 213],
        [188, 143, 210],
        [214, 166, 87],
    ][i % 4]
}
// HF's 10 × 4 main section expressed in half-cell coordinates.
const HF_MAIN: [[u8; 2]; 2] = [[1, 1], [21, 9]];
impl Layout {
    pub fn for_case(case: Case) -> Self {
        Self {
            case: Some(case),
            width: 10.,
            depth: 4.,
            ..Default::default()
        }
    }
    pub fn new_bin(&self, width: u8, depth: u8) -> Bin {
        Bin {
            width,
            depth,
            ..self.case.map_or_else(
                || Bin {
                    height: self.height,
                    ..Default::default()
                },
                Case::bin,
            )
        }
    }
    fn reserved(&self) -> [f64; 2] {
        let [n, e, s, w] = self.half_edges.map(|on| if on { 21. } else { 0. });
        [w + e, n + s]
    }
    pub fn usable(&self) -> [f64; 2] {
        let [x, y] = self.reserved();
        [self.width - x, self.depth - y]
    }
    pub fn grid(&self) -> [u8; 2] {
        if self.case.is_some() {
            return [self.width as u8, self.depth as u8];
        }
        self.usable().map(|n| (n / 42.).floor() as u8)
    }
    pub fn legacy_hf(&self) -> bool {
        self.case.is_some() && [self.width, self.depth] != [10., 4.]
    }
    pub fn into_current(mut self) -> Result<Self, String> {
        self.validate()?;
        if self.legacy_hf() && self.tiles.iter().all(|t| Self::inside(t, HF_MAIN)) {
            self.width = 10.;
            self.depth = 4.;
        }
        Ok(self)
    }
    pub fn fit_hf(&self) -> Result<Self, String> {
        let mut fixed = Self::for_case(self.case.ok_or("Select an HF case.")?);
        fixed.height = self.height;
        for t in &self.tiles {
            if Self::inside(t, HF_MAIN) {
                fixed.tiles.push(t.clone());
            }
        }
        for t in &self.tiles {
            if !Self::inside(t, HF_MAIN) {
                fixed.add(t.clone())?;
            }
        }
        fixed.validate()?;
        Ok(fixed)
    }
    pub fn check_plate_borders(&self) -> Result<(), String> {
        let hi = self.grid().map(|n| 1 + 2 * n);
        if self.case.is_none() && self.tiles.iter().any(|t| !Self::inside(t, [[1; 2], hi])) {
            return Err(
                "Move bins off the shaded edges before syncing. GridClick borders are solid."
                    .into(),
            );
        }
        Ok(())
    }
    pub fn needs_v21(&self) -> bool {
        self.case.is_some()
            && self
                .tiles
                .iter()
                .any(|t| t.bin.half[1] || !no_offset(&t.offset))
    }
    pub fn needs_v17(&self) -> bool {
        self.tiles
            .iter()
            .any(|t| !no_offset(&t.offset) || t.bin.needs_v17())
    }
    pub fn capacity(&self) -> f64 {
        self.regions()
            .into_iter()
            .map(|r| {
                let [lo, hi] = r.bounds();
                f64::from(hi[0] - lo[0]) * f64::from(hi[1] - lo[1]) / 4.
            })
            .sum()
    }
    pub fn blocked(&self, except: Option<usize>) -> u64 {
        let Some(case) = self.case else {
            return 0;
        };
        crate::hf::shape::cells(case, u64::MAX)
            .iter()
            .filter(|c| {
                self.tiles.iter().enumerate().any(|(i, t)| {
                    Some(i) != except
                        && (1..=2)
                            .any(|x| (1..=2).any(|y| t.covers(c.section, 2 * c.x + x, 2 * c.y + y)))
                })
            })
            .fold(0, |m, c| m | c.bit)
    }
    pub fn used_cells(&self) -> f64 {
        self.tiles
            .iter()
            .map(|t| {
                if let Some(mask) = t.bin.shape {
                    return f64::from(mask.count_ones());
                }
                let [w, d] = t.bin.units();
                w * d
            })
            .sum()
    }
    pub fn needs_v15(&self) -> bool {
        !no_edges(&self.half_edges) || !is_default_alignment(&self.alignment)
    }
    fn grid_origin(&self) -> [f64; 2] {
        if self.case.is_some() {
            return [0.; 2];
        }
        let [width, depth] = self.usable();
        let [cols, rows] = self.grid();
        let [west, north] =
            [self.half_edges[3], self.half_edges[0]].map(|on| if on { 21. } else { 0. });
        [
            west + (width - f64::from(cols) * 42.) * self.alignment[0],
            north + (depth - f64::from(rows) * 42.) * (1. - self.alignment[1]),
        ]
    }
    pub fn regions(&self) -> Vec<Region> {
        let pitch = self.case.map_or([42., 42.], |c| {
            let h = c.preset();
            [h.pitch_x, h.pitch_y]
        });
        let main = Region {
            section: Section::Main,
            cells: self.grid(),
            origin: self.grid_origin(),
            pitch,
            edges: self.half_edges,
        };
        let mut regions = vec![main];
        if self.case.is_some() && !self.legacy_hf() {
            let [w, d] = main.size();
            for (section, left) in [(Section::Left, 0.), (Section::Right, w - 2. * pitch[1])] {
                regions.push(Region {
                    section,
                    cells: [2, 2],
                    origin: [left, d],
                    pitch: section.orient(pitch),
                    edges: [false; 4],
                });
            }
        }
        regions
    }
    pub fn area(&self) -> [f64; 2] {
        if self.case.is_none() {
            return [self.width, self.depth];
        }
        let regions = self.regions();
        let [w, d] = regions[0].size();
        [w, d + regions.get(1).map_or(0., |r| r.size()[1])]
    }
    fn inside(t: &Tile, [lo, hi]: [[u8; 2]; 2]) -> bool {
        let [w, d] = t.span();
        let [x, y] = t.start();
        x >= lo[0] && y >= lo[1] && x.saturating_add(w) <= hi[0] && y.saturating_add(d) <= hi[1]
    }
    pub fn validate(&self) -> Result<(), String> {
        if !self.alignment.iter().all(|a| (0.0..=1.).contains(a))
            || (self.case.is_some() && !is_default_alignment(&self.alignment))
        {
            return Err("Choose a valid Gridfinity drawer alignment.".into());
        }
        if !self.grid().iter().all(|n| (1..=24).contains(n)) || !(3..=20).contains(&self.height) {
            return Err("Use 1–24 cells per side and 3–20 U height.".into());
        }
        if self.tiles.len() > 576 {
            return Err("Use at most 576 bins per layout.".into());
        }
        if self.case.is_some()
            && (self.width.fract() != 0. || self.depth.fract() != 0. || !no_edges(&self.half_edges))
        {
            return Err("HF cases use a fixed 10 × 4 grid with two 2 × 2 front sections.".into());
        }
        let regions = self.regions();
        let mut taken = [[[false; 50]; 50]; 3];
        for t in &self.tiles {
            if t.bin.hf.map(|h| h.case) != self.case {
                return Err("Choose a bin for the same system as the layout.".into());
            }
            if self.case.is_some() && t.section.orient(t.offset)[0] {
                return Err("HF bins can shift by half a cell only along the long edge.".into());
            }
            t.bin.validate()?;
            if let Some(mask) = t.bin.shape {
                if self.legacy_hf() || t.section != Section::Main || t.start() != [1, 1] {
                    return Err("Edit the footprint to reposition this bin.".into());
                }
                for cell in crate::hf::shape::cells(self.case.unwrap(), mask) {
                    for x in 1 + 2 * cell.x..=2 + 2 * cell.x {
                        for y in 1 + 2 * cell.y..=2 + 2 * cell.y {
                            if std::mem::replace(
                                &mut taken[cell.section as usize][x as usize][y as usize],
                                true,
                            ) {
                                return Err("That space overlaps another bin.".into());
                            }
                        }
                    }
                }
            }
            let region = regions
                .iter()
                .find(|r| r.section == t.section)
                .ok_or("Choose a section available in this layout.")?;
            if !Self::inside(t, region.bounds()) {
                return Err("A bin extends past the edge of its section.".into());
            }
            if let Some(h) = t.bin.hf {
                let standard = h.case.preset();
                if h.height > standard.height
                    || h.pitch_x * f64::from(t.bin.width) - h.gap
                        > standard.pitch_x * f64::from(t.bin.width)
                    || h.pitch_y * t.bin.units()[1] - h.gap_y > standard.pitch_y * t.bin.units()[1]
                {
                    return Err("The custom HF bin exceeds the selected case dimensions.".into());
                }
            }
            if t.name.chars().count() > 60 || t.name.chars().any(char::is_control) {
                return Err("Use up to 60 characters for each bin name.".into());
            }
            if t.bin.shape.is_some() {
                continue;
            }
            let [w, d] = t.span();
            let [left, top] = t.start();
            for x in left..left + w {
                for y in top..top + d {
                    if std::mem::replace(
                        &mut taken[t.section as usize][x as usize][y as usize],
                        true,
                    ) {
                        return Err("That space overlaps another bin.".into());
                    }
                }
            }
        }
        Ok(())
    }
    pub fn add(&mut self, mut tile: Tile) -> Result<usize, String> {
        if tile.bin.shape.is_some() {
            let mut trial = self.clone();
            trial.tiles.push(tile);
            trial.validate()?;
            *self = trial;
            return Ok(self.tiles.len() - 1);
        }
        for r in self.regions() {
            tile.section = r.section;
            let [w, d] = tile.span();
            let half = self.case.is_none()
                && (tile.bin.half.contains(&true)
                    || self
                        .tiles
                        .iter()
                        .any(|t| !no_offset(&t.offset) || t.bin.half.contains(&true)));
            let [dx, dy] = if self.case.is_some() {
                r.section.orient([2, 1])
            } else if half {
                [1, 1]
            } else {
                [2, 2]
            };
            let [lo, hi] = r.bounds();
            let start = if half { lo } else { [1, 1] };
            // Fill both halves of a long HF edge before opening another cell.
            let inner =
                usize::from(self.case.is_some() && tile.bin.half[1] && r.section == Section::Main);
            let outer = 1 - inner;
            let range = |i: usize| (start[i]..hi[i]).step_by([dx, dy][i]);
            for a in range(outer) {
                for b in range(inner) {
                    let [x, y] = if inner == 0 { [b, a] } else { [a, b] };
                    tile.set_start([x, y]);
                    if Self::inside(&tile, [lo, hi])
                        && !self.tiles.iter().any(|t| {
                            if t.bin.shape.is_some() {
                                return (x..x + w)
                                    .any(|a| (y..y + d).any(|b| t.covers(tile.section, a, b)));
                            }
                            let [tw, td] = t.span();
                            let [tx, ty] = t.start();
                            t.section == tile.section
                                && x < tx + tw
                                && x + w > tx
                                && y < ty + td
                                && y + d > ty
                        })
                    {
                        self.tiles.push(tile);
                        return Ok(self.tiles.len() - 1);
                    }
                }
            }
        }
        Err("No space for this bin. Try a smaller footprint.".into())
    }
    /// Preserve orientation and the original tile order, matching planner/arrange.js.
    pub fn proposals(&self) -> Vec<(&'static str, Self)> {
        let mut options = Vec::new();
        if self.case.is_some() {
            return options;
        }
        let [extra_x, extra_y] = self.reserved();
        let count = self.used_cells();
        if count == 0. || count > 144. {
            return options;
        }
        let mut keep = self.clone();
        let [left, back] = [0, 1].map(|i| self.tiles.iter().map(|t| t.start()[i]).min().unwrap());
        for t in &mut keep.tiles {
            let [x, y] = t.start();
            t.set_start([1 + x - left, 1 + y - back]);
        }
        let extent = |p: &Self| {
            p.tiles.iter().fold([0, 0], |[w, d], t| {
                let [x, y] = t.start();
                let [a, b] = t.span();
                [w.max((x + a) / 2), d.max((y + b) / 2)]
            })
        };
        let [w, d] = extent(&keep);
        if w <= 12 && d <= 12 {
            keep.width = f64::from(w) * 42. + extra_x;
            keep.depth = f64::from(d) * 42. + extra_y;
            options.push(("Keep arrangement", keep));
        }
        let mut sizes: Vec<_> = (1u8..=12)
            .flat_map(|w| (1u8..=12).map(move |d| (w, d)))
            .filter(|&(w, d)| {
                f64::from(w * d) >= count
                    && self
                        .tiles
                        .iter()
                        .all(|t| t.bin.width <= w && t.bin.depth <= d)
            })
            .collect();
        sizes.sort_by_key(|&(w, d)| (w * d, w.abs_diff(d), 12 - w));
        let orders = [0, 1, 2].map(|kind| {
            let mut indices: Vec<_> = (0..self.tiles.len()).collect();
            indices.sort_by_key(|&i| {
                let [w, d] = self.tiles[i].span();
                std::cmp::Reverse(match kind {
                    0 => d * 10 + w,
                    1 => w * 10 + d,
                    _ => w * d,
                })
            });
            indices
        });
        for (w, d) in sizes {
            if options.iter().any(|(_, p)| p.grid() == [w, d]) {
                continue;
            }
            'order: for order in &orders {
                let mut p = self.clone();
                let mut used = [0u32; 24];
                for &i in order {
                    let tile = &mut p.tiles[i];
                    let [width, depth] = tile.span();
                    let mask = (1u32 << width) - 1;
                    let mut found = false;
                    for y in 0..=2 * d - depth {
                        let rows = &mut used[y as usize..(y + depth) as usize];
                        let blocked = rows.iter().fold(0, |a, b| a | b);
                        if let Some(x) = (0..=2 * w - width).find(|x| blocked & (mask << x) == 0) {
                            for row in rows {
                                *row |= mask << x;
                            }
                            tile.set_start([x + 1, y + 1]);
                            found = true;
                            break;
                        }
                    }
                    if !found {
                        continue 'order;
                    }
                }
                if extent(&p) == [w, d] {
                    p.width = f64::from(w) * 42. + extra_x;
                    p.depth = f64::from(d) * 42. + extra_y;
                    options.push(("Compact", p));
                }
                break;
            }
            if options.len() >= 4 {
                break;
            }
        }
        options
    }
    pub fn jobs(&self, existing: &[Job]) -> Result<Vec<Job>, String> {
        self.validate()?;
        let mut jobs = existing.to_vec();
        for t in &self.tiles {
            Job::add(
                &mut jobs,
                Job::Bin {
                    bin: t.placed_bin(),
                    copies: 1,
                },
            );
        }
        queue::validate(&jobs)?;
        Ok(jobs)
    }
    pub fn render(
        &self,
        engine: &mut Engine,
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Result<Arc<Geometry>, String> {
        self.validate()?;
        let regions = self.regions();
        let [width, depth] = self.area();
        let mut scene = Mesh::default();
        let mut cache: Vec<(Bin, Arc<Geometry>)> = Vec::new();
        for (index, t) in self.tiles.iter().enumerate() {
            if cancel() {
                return Err("Canceled".into());
            }
            let b = &t.placed_bin();
            let geo = if let Some((_, g)) = cache.iter().find(|(bin, _)| bin == b) {
                g.clone()
            } else {
                let g = b.render(engine, cancel)?;
                cache.push((b.clone(), g.clone()));
                g
            };
            let Geometry::Solid(mesh) = geo.as_ref() else {
                return Err("Expected a solid bin.".into());
            };
            if scene.triangles.len() + mesh.triangles.len() > 4_000_000 {
                return Err("Too many triangles to preview this layout.".into());
            }
            let mut part = mesh.clone();
            part.surfaces = None;
            let [r, g, b] = tile_color(index);
            part.paint(scad_engine::Color(u32::from_be_bytes([r, g, b, 255])));
            let r = regions
                .iter()
                .find(|r| r.section == t.section)
                .ok_or("Missing section.")?;
            let [left, top, w, d] = r.rect(t);
            let x = left + w / 2. - width / 2.;
            let y = depth / 2. - top - d / 2.;
            for v in &mut part.vertices {
                if !t.section.main() {
                    *v = [v[1], -v[0], v[2]];
                }
                v[0] += x;
                v[1] += y;
            }
            scene.append(&part);
        }
        Ok(Arc::new(Geometry::Solid(scene)))
    }
    pub fn hf_example() -> Self {
        let mut p = Self::for_case(Case::Medium);
        for (section, x, y, w, d, name) in [
            (Section::Main, 0, 0, 3, 2, "Bolts"),
            (Section::Main, 3, 0, 3, 2, "Nuts"),
            (Section::Main, 6, 0, 4, 2, "Washers"),
            (Section::Main, 0, 2, 5, 2, "Tools"),
            (Section::Main, 5, 2, 5, 2, "Spacers"),
            (Section::Left, 0, 0, 2, 1, "M3"),
            (Section::Left, 1, 0, 2, 1, "M4"),
            (Section::Right, 0, 0, 2, 2, "Clips"),
        ] {
            p.tiles.push(Tile {
                section,
                x,
                y,
                offset: [false; 2],
                bin: p.new_bin(w, d),
                name: name.into(),
            });
        }
        p
    }
    pub fn example() -> Self {
        let mut p = Self {
            width: 428.,
            depth: 300.,
            ..Default::default()
        };
        for (x, y, width, depth, name) in [
            (0, 0, 3, 3, "Fasteners"),
            (3, 0, 3, 3, "Connectors"),
            (6, 0, 4, 2, "Heat shrink"),
            (6, 2, 2, 2, "M3"),
            (8, 2, 2, 2, "M4"),
            (0, 3, 2, 4, "Drivers"),
            (2, 3, 4, 2, "Terminals"),
            (2, 5, 4, 2, "Crimps"),
            (6, 4, 4, 3, "Adapters"),
        ] {
            p.tiles.push(Tile {
                section: Section::Main,
                x,
                y,
                offset: [false; 2],
                bin: Bin {
                    width,
                    depth,
                    ..Bin::default()
                },
                name: name.into(),
            });
        }
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{self, History};
    #[test]
    fn offset_feet_and_solid_borders() {
        let mut plan = Layout {
            width: 105.,
            depth: 84.,
            half_edges: [false, false, false, true],
            ..Default::default()
        };
        let mut t = Tile::new(0, 0, plan.new_bin(1, 1));
        t.set_start([2, 1]);
        plan.tiles.push(t);
        assert!(plan.jobs(&[]).unwrap()[0].bin().unwrap().half_pitch);
        plan.check_plate_borders().unwrap();
        plan.tiles[0].set_start([0, 1]);
        plan.validate().unwrap();
        assert!(plan.check_plate_borders().is_err());
    }

    #[test]
    fn adjacent_quarters_share_one_cell_and_round_trip() {
        let mut p = Layout {
            width: 42.,
            depth: 42.,
            ..Default::default()
        };
        let mut b = p.new_bin(1, 1);
        let whole = Tile::new(0, 0, b.clone());
        let old = serde_json::to_string(&whole).unwrap();
        assert!(!old.contains("offset"));
        assert_eq!(serde_json::from_str::<Tile>(&old).unwrap(), whole);
        b.set_half_units([1, 1]);
        for (i, [x, y]) in [[0., 0.], [21., 0.], [0., 21.], [21., 21.]]
            .into_iter()
            .enumerate()
        {
            assert_eq!(p.add(Tile::new(0, 0, b.clone())).unwrap(), i);
            assert_eq!(p.regions()[0].rect(&p.tiles[i]), [x, y, 21., 21.]);
        }
        assert!(p.add(Tile::new(0, 0, b)).is_err());
        assert!(p.needs_v17());
        assert_eq!(p.used_cells(), p.capacity());
        p.validate().unwrap();
        let proposals = p.proposals();
        assert_eq!(proposals[0].1, p);
        let mut h = History::default();
        h.set_layout(p.clone()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Quarters.mwb");
        project::save(&file, h.project()).unwrap();
        assert_eq!(project::open(&file).unwrap().layout, p);
        p.tiles[0].bin.set_half_units([2, 1]);
        assert!(p.validate().unwrap_err().contains("overlap"));
        p.tiles[0].bin.set_half_units([1, 2]);
        assert!(p.validate().unwrap_err().contains("overlap"));
        let mut hf = Layout::hf_example();
        hf.tiles[0].offset = [true, false];
        assert!(hf.validate().is_err());
    }

    #[test]
    fn offset_alone_needs_new_format_and_moves_the_case_mesh() {
        let case = crate::cases::Design::default();
        let mut p = case.blank_plan();
        let mut t = Tile::new(0, 0, p.new_bin(1, 1));
        t.set_start([2, 2]);
        p.tiles.push(t);
        case.check_plan(&p).unwrap();
        assert!(p.needs_v17());
        let mesh = p.render(&mut Engine::default(), &|| false).unwrap();
        let Geometry::Solid(m) = mesh.as_ref() else {
            panic!()
        };
        let bounds = m.bounds().unwrap();
        assert!((bounds.min[0] + p.width / 2. - 21.25).abs() < 0.01);
        assert!((bounds.max[1] - p.depth / 2. + 21.25).abs() < 0.01);
    }

    #[test]
    fn fixed_hf_preserves_legacy_bins_until_explicit_repack() {
        for case in [Case::Medium, Case::Large, Case::Legacy] {
            let mut p = Layout::for_case(case);
            p.width = 12.;
            p.tiles.push(Tile::new(9, 3, p.new_bin(1, 1)));
            assert!(p.legacy_hf());
            let fixed = p.clone().into_current().unwrap();
            assert_eq!(fixed.tiles, p.tiles);
            assert_eq!(
                fixed.regions().iter().map(|r| r.cells).collect::<Vec<_>>(),
                [[10, 4], [2, 2], [2, 2]]
            );
            p.tiles[0].x = 10;
            let legacy = p.into_current().unwrap();
            assert!(legacy.legacy_hf());
            assert_eq!(legacy.tiles[0].x, 10);
            let repacked = legacy.fit_hf().unwrap();
            assert_eq!(repacked.grid(), [10, 4]);
            assert_eq!(repacked.tiles[0].bin, legacy.tiles[0].bin);
            let mut invalid = fixed;
            invalid.half_edges[0] = true;
            assert!(invalid.validate().is_err());
        }
    }

    #[test]
    fn half_edges_reserve_space_without_changing_bin_footprints() {
        let mut p = Layout::default();
        assert!(!serde_json::to_string(&p).unwrap().contains("half_edges"));
        p.width = 147.;
        p.depth = 126.;
        p.half_edges = [true, false, true, true];
        assert_eq!(p.grid(), [3, 2]);
        let bin = Tile::new(0, 0, p.new_bin(3, 2));
        assert_eq!(p.regions()[0].rect(&bin), [21., 21., 126., 84.]);
        p.tiles.push(bin);
        p.validate().unwrap();
        assert_eq!(
            serde_json::from_str::<Layout>(&serde_json::to_string(&p).unwrap()).unwrap(),
            p
        );
        for (_, proposal) in p.proposals() {
            assert_eq!(proposal.half_edges, p.half_edges);
            proposal.validate().unwrap();
        }
        assert!(crate::cases::Design::default().around(&p).is_err());
        p.half_edges[1] = true;
        assert!(p.validate().is_err());
    }

    #[test]
    fn match_web_arrangements() {
        let p = Layout::example();
        let options = p.proposals();
        assert_eq!(
            options.iter().map(|(_, p)| p.grid()).collect::<Vec<_>>(),
            [[10, 7], [6, 12], [7, 11], [8, 10]]
        );
        for (_, next) in options {
            next.validate().unwrap();
            assert!(
                p.tiles
                    .iter()
                    .zip(&next.tiles)
                    .all(|(a, b)| a.bin == b.bin && a.name == b.name)
            );
        }
    }

    #[test]
    fn drawer_round_trip_queue_and_undo() {
        let mut h = History::default();
        let mut p = Layout::example();
        assert_eq!(p.grid(), [10, 7]);
        h.set_layout(p.clone()).unwrap();
        assert!(p.add(Tile::new(0, 0, Bin::default())).is_err());
        p.width = 419.9;
        assert!(h.set_layout(p.clone()).is_err());
        p.width = 420.;
        p.tiles[0].x = 255;
        assert!(h.set_layout(p).is_err());
        h.set_jobs(h.project().layout.jobs(&[]).unwrap()).unwrap();
        assert_eq!(h.project().jobs.iter().map(Job::copies).sum::<u16>(), 9);
        assert_eq!(h.project().jobs.len(), 5);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Drawer.mwb");
        project::save(&path, h.project()).unwrap();
        assert_eq!(project::open(&path).unwrap(), *h.project());
        h.undo();
        assert_eq!(h.project().layout, Layout::example());
        assert!(h.project().jobs.is_empty());
    }
    #[test]
    fn preview_matches_grid_in_world_space() {
        let mut p = Layout::default();
        let t = Tile::new(0, 0, Bin::default());
        p.add(t.clone()).unwrap();
        p.add(t).unwrap();
        let g = p.render(&mut Engine::default(), &|| false).unwrap();
        let Geometry::Solid(m) = g.as_ref() else {
            panic!()
        };
        let b = m.bounds().unwrap();
        for (v, want) in b
            .min
            .into_iter()
            .zip([-209.75, 21.25, 0.])
            .chain(b.max.into_iter().zip([-42.25, 146.75, 31.74]))
        {
            assert!((v - want).abs() < 0.001, "{v} != {want}");
        }
    }
}

#[test]
fn handle_regions_rotate_without_changing_queue_dimensions() {
    let mut p = Layout::hf_example();
    p.validate().unwrap();
    assert_eq!(p.area(), [406., 303.2]);
    let mut copy = p.clone();
    copy.width = 9.;
    assert!(copy.validate().is_err());
    assert!(p.add(Tile::new(0, 0, p.new_bin(1, 1))).is_err());
    p.tiles.retain(|t| t.section == Section::Left && t.x == 0);
    assert_eq!(p.jobs(&[]).unwrap()[0].bin().unwrap().width, 2);
    let g = p.render(&mut Engine::default(), &|| false).unwrap();
    let Geometry::Solid(mesh) = g.as_ref() else {
        panic!()
    };
    let bounds = mesh.bounds().unwrap();
    for (got, want) in bounds
        .min
        .into_iter()
        .zip([-202.625, -151.225, 0.])
        .chain(bounds.size().into_iter().zip([54.75, 80.45, 49.25]))
    {
        assert!((got - want).abs() < 0.001, "{got} != {want}");
    }
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Case.mwb");
    let project = crate::project::Project {
        layout: p,
        ..Default::default()
    };
    crate::project::save(&file, &project).unwrap();
    assert_eq!(crate::project::open(&file).unwrap(), project);
}
