use super::*;
impl Layout {
    pub(in crate::cuts) fn usable(&self, job: &Job, r: Rect) -> bool {
        if job.linear() {
            return r.w >= 50.;
        }
        let limit = job
            .sheet_settings
            .get(&self.instance)
            .and_then(|s| s.min_usable_offcut_width)
            .unwrap_or(job.settings.min_usable_offcut_width);
        if let Some(limit) = limit {
            return r.w.min(r.h) >= limit - EPS;
        }
        let stock = &job.stock[self.stock];
        let material = stock.material.trim().to_lowercase();
        job.parts.iter().any(|p| {
            p.accepts(stock)
                && (p.thickness - stock.thickness).abs() < EPS
                && p.material.trim().to_lowercase() == material
                && [false, true].into_iter().any(|rotated| {
                    if p.grain != Grain::None
                        && (stock.grain == Grain::None || rotated == (p.grain == stock.grain))
                    {
                        return false;
                    }
                    let (w, h) = if rotated {
                        (p.width, p.length)
                    } else {
                        (p.length, p.width)
                    };
                    r.fits(w, h, job.settings.kerf)
                })
        })
    }
    pub(super) fn penalty(&self, job: &Job) -> f64 {
        let n = self.cuts.len() as f64;
        match self.objective {
            Objective::Cuts => n,
            Objective::Material => 1.,
            Objective::Alignment | Objective::Offcut => {
                let largest = self
                    .free
                    .iter()
                    .filter(|r| self.usable(job, **r))
                    .map(|r| r.measure())
                    .fold(0., f64::max);
                let share = largest / self.initial.measure();
                if self.objective == Objective::Offcut {
                    return -share;
                }
                let offsets = self
                    .cuts
                    .iter()
                    .map(|c| (c.x_axis, (c.offset * 1000.).round() as i64))
                    .collect::<HashSet<_>>();
                (offsets.len() as f64 + n * 0.25) / self.placements.len().max(1) as f64 - share
            }
        }
    }
}
impl Plan {
    pub(in crate::cuts) fn offcuts(&self, job: &Job) -> Result<Job, String> {
        let mut next = job.portable();
        next.stock.clear();
        // The remaining blanks already exclude the trimmed edges.
        next.settings.trim = 0.;
        next.sheet_settings.clear();
        next.name = format!(
            "{} · offcuts",
            job.name.chars().take(190).collect::<String>()
        );
        for layout in &self.layouts {
            let stock = &job.stock[layout.stock];
            for (i, r) in layout.free.iter().enumerate() {
                if !layout.usable(job, *r) {
                    continue;
                }
                next.stock.push(Row {
                    id: format!("{}-offcut-{i}", layout.instance),
                    label: format!(
                        "Offcut · {}",
                        stock.label.chars().take(190).collect::<String>()
                    ),
                    length: r.w,
                    width: if job.linear() { stock.width } else { r.h },
                    quantity: 1,
                    ..stock.clone()
                });
            }
        }
        if next.stock.is_empty() {
            return Err("No offcuts meet the usable size preference.".into());
        }
        next.validate()?;
        Ok(next)
    }
}
