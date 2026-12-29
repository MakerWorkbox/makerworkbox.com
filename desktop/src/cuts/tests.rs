use super::{engine::*, *};
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.00001
}
fn same(a: Rect, b: Rect) -> bool {
    close(a.x, b.x) && close(a.y, b.y) && close(a.w, b.w) && close(a.h, b.h)
}
fn replay(job: &Job, p: &Plan) {
    let mut counts = vec![0; job.parts.len()];
    let mut stock = HashSet::new();
    let mut used = 0.;
    let mut total = 0.;
    for l in &p.layouts {
        assert!(stock.insert(l.instance.clone()));
        let s = &job.stock[l.stock];
        total += s.length * if job.linear() { 1. } else { s.width };
        let mut blanks = vec![l.initial];
        let k = job.settings.kerf;
        for c in &l.cuts {
            let i = blanks
                .iter()
                .position(|r| {
                    let (a, b, t, u) = if c.x_axis {
                        (r.x, r.w, r.y, r.h)
                    } else {
                        (r.y, r.h, r.x, r.w)
                    };
                    close(t, c.from)
                        && close(t + u, c.to)
                        && close(a + c.offset, c.at)
                        && c.at > a
                        && c.at + k <= a + b + 1e-5
                })
                .expect("Cut must span one remaining blank and leave room for kerf");
            let r = blanks.remove(i);
            let (first, second) = if c.x_axis {
                (
                    Rect { w: c.at - r.x, ..r },
                    Rect {
                        x: c.at + k,
                        w: r.x + r.w - c.at - k,
                        ..r
                    },
                )
            } else {
                (
                    Rect { h: c.at - r.y, ..r },
                    Rect {
                        y: c.at + k,
                        h: r.y + r.h - c.at - k,
                        ..r
                    },
                )
            };
            blanks.push(first);
            if second.w > 1e-5 && second.h > 1e-5 {
                blanks.push(second);
            }
        }
        for piece in &l.placements {
            let r = &job.parts[piece.part];
            assert_eq!(
                r.material.trim().to_lowercase(),
                s.material.trim().to_lowercase()
            );
            assert!(close(r.thickness, s.thickness));
            if job.linear() {
                assert!(close(r.width, s.width));
            } else if r.grain != Grain::None {
                assert_ne!(s.grain, Grain::None);
                assert_eq!(piece.rotated, r.grain != s.grain);
            }
            assert!(close(
                piece.rect.w,
                if piece.rotated { r.width } else { r.length }
            ));
            assert!(close(
                piece.rect.h,
                if job.linear() {
                    1.
                } else if piece.rotated {
                    r.length
                } else {
                    r.width
                }
            ));
            counts[piece.part] += 1;
            used += piece.rect.w * piece.rect.h;
        }
        for &r in l.placements.iter().map(|p| &p.rect).chain(&l.free) {
            let idx = blanks
                .iter()
                .position(|&b| same(b, r))
                .expect("Missing piece or offcut");
            blanks.remove(idx);
        }
        assert!(blanks.is_empty());
    }
    for &i in &p.unplaced {
        counts[i] += 1;
    }
    assert_eq!(
        counts,
        job.parts.iter().map(|r| r.quantity).collect::<Vec<_>>()
    );
    assert!(close(total, p.total) && close(used, p.used));
}
#[test]
fn cabinets() {
    for job in [
        Job::cabinet(),
        Job::parse(include_bytes!(
            "../../../apps/cut-optimizer/examples/cabinet-removable-bottoms.cutcraft.json"
        ))
        .unwrap(),
        Job::parse(include_bytes!(
            "../../../apps/cut-optimizer/examples/cabinet.cutcraft.json"
        ))
        .unwrap(),
    ] {
        for p in optimize(&job) {
            replay(&job, &p);
            assert_eq!(p.layouts.len(), 2);
            assert_eq!(p.count(), 19, "{} unplaced {:?}", job.name, p.unplaced);
        }
    }
}
#[test]
fn workshop_frame() {
    let job = Job::frame();
    let p = optimize(&job).remove(0);
    replay(&job, &p);
    assert_eq!(p.count(), 10);
    assert_eq!(p.total, 6000.);
    assert_eq!(p.total - p.used, 500.);
    assert_eq!(p.cuts(), 10);
}

#[test]
fn frame_recovers_from_greedy_dead_end() {
    let mut j = Job::frame();
    j.settings.kerf = 0.;
    j.settings.trim = 0.;
    j.stock[0].length = 1000.;
    j.stock[0].quantity = 2;
    j.parts = [600., 500., 300., 200., 200., 200.]
        .into_iter()
        .enumerate()
        .map(|(i, length)| Row {
            id: i.to_string(),
            length,
            quantity: 1,
            ..j.parts[0].clone()
        })
        .collect();
    let p = optimize(&j).remove(0);
    replay(&j, &p);
    assert_eq!(p.count(), 6);
}

#[test]
fn selected_plan_and_history_round_trip() {
    use crate::project::{self, History};
    let mut h = History::default();
    let d = Design {
        job: Job::cabinet(),
        choice: 1,
    };
    h.set_cuts(d.clone()).unwrap();
    h.undo();
    assert!(h.project().cuts.is_none());
    h.redo();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cut.mwb");
    project::save(&path, h.project()).unwrap();
    let saved = project::open(&path).unwrap().cuts.unwrap();
    assert_eq!(saved, d);
    assert_eq!(
        optimize(&saved.job)[saved.choice],
        optimize(&d.job)[d.choice]
    );
    let mut invalid = saved;
    invalid.choice = 7;
    assert!(h.set_cuts(invalid).is_err());
    assert_eq!(h.project().cuts.as_ref(), Some(&d));
}

#[test]
fn incompatible_and_blade_allowance() {
    let mut j = Job::frame();
    j.parts.truncate(1);
    j.parts[0].quantity = 1;
    j.stock[0].length = j.parts[0].length + 2. * j.settings.trim;
    let p = optimize(&j).remove(0);
    assert_eq!((p.count(), p.cuts()), (1, 0));
    j.stock[0].length += 1.;
    assert_eq!(optimize(&j)[0].count(), 0);
    j.stock[0].length += 1.;
    assert_eq!(optimize(&j)[0].cuts(), 1);
    j.stock[0].width = 10.;
    assert_eq!(optimize(&j)[0].count(), 0);
    j.parts[0].quantity = 501;
    assert!(j.validate().is_err());
}

#[test]
fn all_orders_replay_with_trim_kerf_and_varied_grain() {
    let mut job = Job::cabinet();
    job.sheet_settings.clear();
    job.stock.truncate(1);
    job.stock[0].quantity = 3;
    job.stock[0].length = 1010.;
    job.stock[0].width = 610.;
    let mut seed = 1234u32;
    let mut size = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (20 + seed % 334) as f64
    };
    for n in 0..40 {
        job.settings.algorithm = if n % 3 == 0 {
            Algorithm::Auto
        } else {
            Algorithm::Strip
        };
        job.settings.strip_direction = Some(if n % 2 == 0 {
            Direction::Horizontal
        } else {
            Direction::Vertical
        });
        job.settings.kerf = (n % 6) as f64 * 0.75;
        job.settings.trim = (n % 9) as f64;
        for (i, row) in job.parts.iter_mut().enumerate() {
            row.length = size();
            row.width = size();
            row.material = job.stock[0].material.clone();
            row.thickness = job.stock[0].thickness;
            row.grain = [Grain::None, Grain::Length, Grain::Width][i % 3];
        }
        for p in optimize(&job) {
            replay(&job, &p);
        }
    }
}
#[test]
fn reusable_offcuts_respect_sheet_overrides_and_compatibility() {
    let mut j = Job::cabinet();
    j.settings.min_usable_offcut_width = Some(1e6);
    let p = optimize(&j).remove(0);
    assert!(p.offcuts(&j).is_err());
    let l = &p.layouts[0];
    let o = j.sheet_settings.entry(l.instance.clone()).or_default();
    o.min_usable_offcut_width = Some(Some(0.));
    o.objective = Some(Objective::Cuts);
    let reuse = p.offcuts(&j).unwrap();
    assert_eq!(reuse.stock.len(), l.free.len());
    assert_eq!(reuse.parts, j.parts);
    assert!(reuse.sheet_settings.is_empty());
    assert_eq!(
        Job::parse(&serde_json::to_vec(&reuse).unwrap()).unwrap(),
        reuse
    );
    j.sheet_settings
        .get_mut(&l.instance)
        .unwrap()
        .min_usable_offcut_width = Some(None);
    let r = Rect {
        x: 0.,
        y: 0.,
        w: 1.,
        h: 1.,
    };
    assert!(!l.usable(&j, r));
    assert_eq!(Job::parse(&serde_json::to_vec(&j).unwrap()).unwrap(), j);
    let linear = Job::frame();
    let p = optimize(&linear).remove(0);
    assert_eq!(p.offcuts(&linear).unwrap().stock.len(), 2);
}

#[test]
fn offcut_export_does_not_trim_twice() {
    let mut j = Job::frame();
    j.parts.truncate(1);
    j.parts[0].quantity = 1;
    j.parts[0].length = 100.;
    j.stock[0].length = 212.;
    let p = optimize(&j).remove(0);
    let reuse = p.offcuts(&j).unwrap();
    assert_eq!(reuse.stock[0].length, 100.);
    assert_eq!(optimize(&reuse)[0].count(), 1);
}
#[test]
fn fractions_do_not_round_cut_locations_to_the_wrong_edge() {
    let mut j = Job::frame();
    j.units = Units::In;
    j.inch_format = Some(Inches::Fraction);
    j.fraction_precision = Some(16);
    assert_eq!(j.dim(10.0625 * 25.4), "10 1/16");
    assert_eq!(j.dim(10.04 * 25.4), "10.04");
}

#[test]
fn local_cut_ids_remain_compatible() {
    let mut job = Job::cabinet();
    job.parts[0].id = "p".repeat(1001);
    assert!(job.validate().is_ok());
    assert!(job.check_agent_limits().is_err());
}

#[test]
fn one_sheet_edit_keeps_other_layouts_and_copy_ids() {
    let mut j = Job::cabinet();
    let before = optimize(&j);
    let id = before[0].layouts[1].instance.clone();
    j.sheet_settings.insert(
        id.clone(),
        Overrides {
            algorithm: Some(Algorithm::Strip),
            strip_direction: Some(Direction::Vertical),
            objective: Some(Objective::Cuts),
            ..Default::default()
        },
    );
    let after = optimize(&j);
    let copies = |l: &Layout| {
        let mut ids: Vec<_> = l.placements.iter().map(|p| (p.part, p.copy)).collect();
        ids.sort();
        ids
    };
    for (i, old) in before.iter().enumerate() {
        let p = &after[i];
        assert_eq!(p.layouts[0], old.layouts[0]);
        assert_eq!(p.layouts[1].instance, id);
        assert_eq!(copies(&p.layouts[1]), copies(&old.layouts[1]));
        assert!(p.layouts[1].cuts[0].x_axis);
        replay(&j, p);
    }
}

#[test]
fn incompatible_sheet_change_keeps_last_valid_project() {
    let mut j = Job::cabinet();
    j.sheet_settings.clear();
    j.stock.truncate(1);
    j.stock[0].length = 100.;
    j.stock[0].width = 100.;
    j.stock[0].quantity = 2;
    j.settings.kerf = 0.;
    j.settings.algorithm = Algorithm::Strip;
    j.settings.strip_direction = Some(Direction::Horizontal);
    j.parts = [60., 40., 50., 50.]
        .iter()
        .enumerate()
        .map(|(i, &length)| Row {
            id: i.to_string(),
            length,
            width: 50.,
            quantity: 1,
            grain: Grain::Length,
            ..j.stock[0].clone()
        })
        .collect();
    let p = optimize(&j).remove(0);
    assert_eq!(p.layouts.len(), 1);
    assert_eq!(p.count(), 4);
    let mut h = crate::project::History::default();
    let d = Design {
        job: j.clone(),
        choice: 0,
    };
    h.set_cuts(d.clone()).unwrap();
    j.sheet_settings.insert(
        p.layouts[0].instance.clone(),
        Overrides {
            strip_direction: Some(Direction::Vertical),
            ..Default::default()
        },
    );
    assert!(h.set_cuts(Design { job: j, choice: 0 }).is_err());
    assert_eq!(h.project().cuts.as_ref(), Some(&d));
}

#[test]
fn sheet_changes_inherit_unedited_settings_and_preserve_explicit_auto() {
    let mut j = Job::cabinet();
    let id = "stock-1:1";
    j.settings.min_usable_offcut_width = Some(55.);
    let before = j.settings_for(id);
    let mut after = before.clone();
    after.min_usable_offcut_width = None;
    after.algorithm = Algorithm::Strip;
    j.sheet_settings
        .entry(id.into())
        .or_default()
        .update(&before, &after);
    j.settings.objective = Objective::Cuts;
    let json = serde_json::to_value(&j).unwrap();
    assert_eq!(
        json["sheetSettings"][id],
        serde_json::json!({"minUsableOffcutWidth":null,"algorithm":"strip"})
    );
    let mut reopened: Job = serde_json::from_value(json).unwrap();
    let settings = reopened.settings_for(id);
    assert_eq!(settings.min_usable_offcut_width, None);
    assert_eq!(settings.objective, Objective::Cuts);
    reopened.sheet_settings.remove(id);
    assert_eq!(reopened.settings_for(id), j.settings);
    assert_eq!(
        reopened.settings_for("stock-2:1"),
        j.settings_for("stock-2:1")
    );
}

#[test]
fn alternative_import() {
    let mut j = Job::cabinet();
    j.sheet_settings.clear();
    j.stock.truncate(1);
    j.stock[0].length = 100.;
    j.stock[0].width = 100.;
    j.stock[0].quantity = 3;
    j.settings.kerf = 0.;
    j.sheet_settings.insert(
        "stock-1:1".into(),
        Overrides {
            algorithm: Some(Algorithm::Strip),
            strip_direction: Some(Direction::Vertical),
            ..Default::default()
        },
    );
    j.parts = [
        (70., 20.),
        (30., 10.),
        (40., 40.),
        (50., 40.),
        (20., 60.),
        (40., 10.),
        (70., 30.),
        (40., 40.),
        (60., 10.),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (length, width))| Row {
        id: i.to_string(),
        length,
        width,
        quantity: 1,
        grain: Grain::Length,
        ..j.stock[0].clone()
    })
    .collect();
    let plans = optimize(&j);
    assert!(plans[0].conflict.is_some());
    let bytes = serde_json::to_vec(&j).unwrap();
    let restored = Design::preferred(Job::parse(&bytes).unwrap()).unwrap();
    assert!(restored.choice > 0);
    restored.validate().unwrap();
    replay(&restored.job, &plans[restored.choice]);
}
