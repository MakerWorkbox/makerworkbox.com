//! Ordered splits of rectangular blanks. The kerf always lies on the positive side.
use super::*;
mod linear;
mod offcuts;
pub(super) const EPS: f64 = 0.00001;
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub(super) struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
impl Rect {
    fn measure(self) -> f64 {
        self.w * self.h
    }
    fn fits(self, w: f64, h: f64, k: f64) -> bool {
        [self.w - w, self.h - h]
            .into_iter()
            .all(|d| d >= -EPS && (d <= EPS || d >= k - EPS))
    }
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(super) struct Placement {
    pub part: usize,
    pub copy: usize,
    pub rect: Rect,
    pub rotated: bool,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(super) struct Cut {
    pub x_axis: bool,
    pub at: f64,
    pub from: f64,
    pub to: f64,
    pub offset: f64,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(super) struct Layout {
    pub stock: usize,
    pub instance: String,
    #[serde(skip)]
    copy: usize,
    pub placements: Vec<Placement>,
    pub free: Vec<Rect>,
    pub cuts: Vec<Cut>,
    pub initial: Rect,
    strip: bool,
    vertical: bool,
    objective: Objective,
    #[serde(skip)]
    blocked: Vec<bool>,
}
#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub(super) struct Plan {
    pub layouts: Vec<Layout>,
    #[serde(skip)]
    pub conflict: Option<String>,
    pub unplaced: Vec<usize>,
    pub used: f64,
    pub total: f64,
}
impl Plan {
    pub fn count(&self) -> usize {
        self.layouts.iter().map(|l| l.placements.len()).sum()
    }
    pub fn cuts(&self) -> usize {
        self.layouts.iter().map(|l| l.cuts.len()).sum()
    }
    pub fn utilization(&self) -> f64 {
        if self.total == 0. {
            0.
        } else {
            100. * self.used / self.total
        }
    }
    fn rank(&self, job: &Job) -> (usize, i64, i64, usize) {
        let penalty = self.layouts.iter().map(|l| l.penalty(job)).sum::<f64>();
        (
            self.unplaced.len(),
            (self.total * 1000.).round() as i64,
            (penalty * 1e8).round() as i64,
            self.cuts(),
        )
    }
}
impl Layout {
    fn new(job: &Job, stock: usize, copy: usize, vertical: bool) -> Option<Self> {
        let row = &job.stock[stock];
        let instance = format!("{}:{copy}", row.id);
        let settings = job.settings_for(&instance);
        let trim = settings.trim;
        let initial = Rect {
            x: trim,
            y: if job.linear() { 0. } else { trim },
            w: row.length - 2. * trim,
            h: if job.linear() {
                1.
            } else {
                row.width - 2. * trim
            },
        };
        if initial.w <= 0. || initial.h <= 0. {
            return None;
        }
        let strip = !job.linear() && settings.algorithm == Algorithm::Strip;
        let vertical = job.linear()
            || if strip {
                match settings.strip_direction.unwrap_or(Direction::Horizontal) {
                    Direction::Mixed => vertical,
                    Direction::Vertical => true,
                    Direction::Horizontal => false,
                }
            } else {
                vertical
            };
        Some(Self {
            stock,
            instance,
            copy,
            placements: vec![],
            cuts: vec![],
            initial,
            strip,
            vertical,
            objective: settings.objective,
            free: vec![initial],
            blocked: vec![false],
        })
    }
    fn push(&mut self, r: Rect, block: bool) {
        if r.w > EPS && r.h > EPS {
            self.free.push(r);
            self.blocked.push(block);
        }
    }
    fn place(&mut self, slot: usize, p: Placement, k: f64) {
        let r = self.free.remove(slot);
        self.blocked.remove(slot);
        let Rect { x, y, w, h } = p.rect;
        let dx = r.w - w;
        let dy = r.h - h;
        let full = if self.vertical {
            (r.h - self.initial.h).abs() < EPS
        } else {
            (r.w - self.initial.w).abs() < EPS
        };
        let vertical = if self.strip && !full {
            !self.vertical
        } else {
            self.vertical
        };
        let cx = Cut {
            x_axis: true,
            at: x + w,
            from: y,
            to: y + if vertical { r.h } else { h },
            offset: w,
        };
        let cy = Cut {
            x_axis: false,
            at: y + h,
            from: x,
            to: x + if vertical { w } else { r.w },
            offset: h,
        };
        let right = Rect {
            x: x + w + k,
            y,
            w: dx - k,
            h: if vertical { r.h } else { h },
        };
        let top = Rect {
            x,
            y: y + h + k,
            w: if vertical { w } else { r.w },
            h: dy - k,
        };
        if vertical {
            if dx > EPS {
                self.cuts.push(cx);
            }
            if dy > EPS {
                self.cuts.push(cy);
            }
            self.push(right, false);
            self.push(top, self.strip && !full);
        } else {
            if dy > EPS {
                self.cuts.push(cy);
            }
            if dx > EPS {
                self.cuts.push(cx);
            }
            self.push(top, false);
            self.push(right, self.strip && !full);
        }
        self.placements.push(p);
    }
}
fn instances(rows: &[Row]) -> Vec<(usize, usize)> {
    rows.iter()
        .enumerate()
        .flat_map(|(i, r)| (1..=r.quantity).map(move |n| (i, n)))
        .collect()
}
fn area(row: &Row, linear: bool) -> f64 {
    row.length * if linear { 1. } else { row.width }
}
fn run(
    job: &Job,
    order: u8,
    vertical: bool,
    prefer_strip: bool,
    assigned: Option<&Layout>,
) -> Plan {
    let linear = job.linear();
    let mut plan = Plan::default();
    let mut parts = assigned.map_or_else(
        || instances(&job.parts),
        |l| l.placements.iter().map(|p| (p.part, p.copy)).collect(),
    );
    let size = |i: usize| {
        let r = &job.parts[i];
        if linear {
            return r.length;
        }
        match order {
            0 => r.length * r.width,
            1 => r.length.max(r.width),
            2 => r.width,
            3 => r.length,
            _ => r.length.min(r.width),
        }
    };
    parts.sort_by(|a, b| size(b.0).total_cmp(&size(a.0)));
    let mut stock = assigned.map_or_else(|| instances(&job.stock), |l| vec![(l.stock, l.copy)]);
    stock.sort_by(|a, b| area(&job.stock[a.0], linear).total_cmp(&area(&job.stock[b.0], linear)));
    let mut available: Vec<_> = stock
        .into_iter()
        .filter_map(|(i, n)| Layout::new(job, i, n, vertical))
        .collect();
    let materials: Vec<_> = job
        .stock
        .iter()
        .map(|r| r.material.trim().to_lowercase())
        .collect();
    for (part, copy) in parts {
        let row = &job.parts[part];
        let material = row.material.trim().to_lowercase();
        let k = job.settings.kerf;
        let mut best: Option<(f64, usize, usize, Placement)> = None;
        let used = plan.layouts.len();
        for (li, l) in plan.layouts.iter().chain(&available).enumerate() {
            if li >= used && best.is_some() {
                break;
            }
            let s = &job.stock[l.stock];
            if !row.accepts(s)
                || materials[l.stock] != material
                || (s.thickness - row.thickness).abs() >= EPS
                || linear && (s.width - row.width).abs() >= EPS
            {
                continue;
            }
            for rotated in [false, true] {
                if linear && rotated
                    || !linear
                        && row.grain != Grain::None
                        && (s.grain == Grain::None || rotated == (s.grain == row.grain))
                {
                    continue;
                }
                let (w, h) = if linear {
                    (row.length, 1.)
                } else if rotated {
                    (row.width, row.length)
                } else {
                    (row.length, row.width)
                };
                for (slot, r) in l.free.iter().enumerate() {
                    if l.blocked[slot] || !r.fits(w, h, k) {
                        continue;
                    }
                    let dx = r.w - w;
                    let dy = r.h - h;
                    let score = if l.strip || prefer_strip {
                        if l.vertical {
                            dx * 1e7 + dy
                        } else {
                            dy * 1e7 + dx
                        }
                    } else {
                        r.measure() - w * h
                    };
                    if best.as_ref().is_none_or(|b| score < b.0) {
                        best = Some((
                            score,
                            li,
                            slot,
                            Placement {
                                part,
                                copy,
                                rotated,
                                rect: Rect {
                                    x: r.x,
                                    y: r.y,
                                    w,
                                    h,
                                },
                            },
                        ));
                    }
                }
            }
        }
        if let Some((_, li, slot, p)) = best {
            let index = if li >= used {
                let l = available.remove(li - used);
                plan.total += area(&job.stock[l.stock], linear);
                plan.layouts.push(l);
                used
            } else {
                li
            };
            plan.used += p.rect.measure();
            plan.layouts[index].place(slot, p, k);
        } else {
            plan.unplaced.push(part);
        }
    }
    for l in &mut plan.layouts {
        if l.strip {
            let (a, b) = if l.vertical {
                (l.initial.y, l.initial.h)
            } else {
                (l.initial.x, l.initial.w)
            };
            l.cuts.sort_by_key(|c| {
                !(c.x_axis == l.vertical && (c.from - a).abs() < EPS && (c.to - a - b).abs() < EPS)
            });
        }
    }
    plan
}
pub(super) fn optimize(job: &Job) -> Vec<Plan> {
    if job.linear() || job.sheet_settings.is_empty() {
        return candidates(job, None);
    }
    // Rank the global layouts before applying preferences so alternative numbers
    // and the parts assigned to each sheet stay stable across local edits.
    let mut global = job.clone();
    global.sheet_settings.clear();
    let mut plans = candidates(&global, None);
    for plan in &mut plans {
        for (i, l) in plan.layouts.iter_mut().enumerate() {
            if !job.sheet_settings.contains_key(&l.instance) {
                continue;
            }
            let mut best = candidates(job, Some(l)).remove(0);
            if !best.unplaced.is_empty() {
                plan.conflict = Some(format!(
                    "Sheet {} cannot fit its assigned parts with these settings. Try another cut direction or mixed cuts.",
                    i + 1
                ));
                break;
            }
            *l = best.layouts.remove(0);
        }
    }
    plans
}
fn candidates(job: &Job, assigned: Option<&Layout>) -> Vec<Plan> {
    let mut plans = vec![];
    for order in 0..if job.linear() { 1 } else { 5 } {
        for vertical in [true, false] {
            for strip in [false, true] {
                let p = run(job, order, vertical, strip, assigned);
                if job.linear() {
                    return vec![linear::retry(job, p)];
                }
                if !plans.iter().any(|q: &Plan| q.layouts == p.layouts) {
                    plans.push(p);
                }
            }
        }
    }
    plans.sort_by_cached_key(|p| p.rank(job));
    let n = plans[0].unplaced.len();
    let total = plans[0].total;
    plans.retain(|p| p.unplaced.len() == n && (p.total - total).abs() < EPS);
    plans.truncate(4);
    plans
}
