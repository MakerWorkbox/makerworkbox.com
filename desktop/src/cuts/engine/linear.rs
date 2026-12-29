//! Retry small incomplete linear jobs with a bounded search over bar assignments.
use super::*;

pub(super) fn retry(job: &Job, incumbent: Plan) -> Plan {
    if incumbent.unplaced.is_empty() || job.parts.iter().map(|r| r.quantity).sum::<usize>() > 48 {
        return incumbent;
    }
    let mut bars: Vec<_> = instances(&job.stock)
        .into_iter()
        .filter_map(|(i, n)| Layout::new(job, i, n, true))
        .collect();
    bars.sort_by(|a, b| a.initial.w.total_cmp(&b.initial.w));
    let mut pieces = instances(&job.parts);
    pieces.sort_by(|a, b| job.parts[b.0].length.total_cmp(&job.parts[a.0].length));
    let mut budget = 100_000;
    if !assign(job, &pieces, &mut bars, &mut budget) {
        return incumbent;
    }
    bars.retain(|b| !b.placements.is_empty());
    Plan {
        total: bars.iter().map(|b| job.stock[b.stock].length).sum(),
        used: pieces.iter().map(|&(i, _)| job.parts[i].length).sum(),
        layouts: bars,
        unplaced: vec![],
        conflict: None,
    }
}
fn assign(job: &Job, pieces: &[(usize, usize)], bars: &mut [Layout], budget: &mut usize) -> bool {
    let Some((&(part, copy), tail)) = pieces.split_first() else {
        return true;
    };
    let row = &job.parts[part];
    let material = row.material.trim().to_lowercase();
    let mut tried = HashSet::new();
    for i in 0..bars.len() {
        if *budget == 0 {
            return false;
        }
        *budget -= 1;
        let b = &bars[i];
        let Some(&blank) = b.free.first() else {
            continue;
        };
        let s = &job.stock[b.stock];
        if !row.accepts(s)
            || (s.thickness - row.thickness).abs() >= EPS
            || (s.width - row.width).abs() >= EPS
            || !blank.fits(row.length, 1., job.settings.kerf)
            || s.material.trim().to_lowercase() != material
            || !tried.insert((b.stock, blank.w.to_bits()))
        {
            continue;
        }
        let before = b.cuts.len();
        bars[i].place(
            0,
            Placement {
                part,
                copy,
                rect: Rect {
                    w: row.length,
                    ..blank
                },
                rotated: false,
            },
            job.settings.kerf,
        );
        if assign(job, tail, bars, budget) {
            return true;
        }
        let b = &mut bars[i];
        b.placements.pop();
        b.cuts.truncate(before);
        b.free = vec![blank];
        b.blocked = vec![false];
    }
    false
}
