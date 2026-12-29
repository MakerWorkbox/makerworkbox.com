use super::*;
use std::fs;
fn blade(id: &str, name: &str, kerf: f64) -> Blade {
    Blade {
        id: id.into(),
        name: name.into(),
        kerf,
    }
}

#[test]
fn explicit_units_and_fractions() {
    for (input, scale, mm) in [
        ("1/16 in", 1., 1.5875),
        ("1 1 / 2″", 1., 38.1),
        ("1/8", 25.4, 3.175),
        ("0.16 cm", 25.4, 1.6),
        (".0016 m", 1., 1.6),
        ("1.6 MM", 25.4, 1.6),
    ] {
        assert!((parse_dimension(input, scale).unwrap() - mm).abs() < 1e-10);
    }
    for bad in ["1/0", "-1.6", "1e2", "1 2 3/4", "1.2.3", "1/16 ft", ""] {
        assert!(parse_dimension(bad, 1.).is_err());
    }
}
#[test]
fn persistent_profiles_are_independent_of_projects() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("cuts/blades.json");
    let mut job = Job::cabinet();
    let mut store = Blades::load(Some(path.clone()));
    store
        .save(
            &Draft {
                name: "  Fine blade  ".into(),
                width: "1/16 in".into(),
                ..Default::default()
            },
            &job,
        )
        .unwrap();
    drop(store);
    let mut reopened = Blades::load(Some(path.clone()));
    let profile = reopened.profiles[0].clone();
    assert_eq!(profile.name, "Fine blade");
    assert_eq!(profile.kerf, 1.5875);
    profile.apply(&mut job.settings);
    let mut h = crate::project::History::default();
    h.set_cuts(Design::preferred(job.clone()).unwrap()).unwrap();
    reopened
        .save(
            &Draft {
                editing: Some(profile.id.clone()),
                name: "Updated".into(),
                width: "1.8 mm".into(),
                error: None,
            },
            &job,
        )
        .unwrap();
    let current = &reopened.profiles[0];
    assert!(!current.matches(&job.settings));
    assert_eq!(current.id, profile.id);
    let file = tmp.path().join("cabinet.mwb");
    crate::project::save(&file, h.project()).unwrap();
    let mut saved = crate::project::open(&file).unwrap().cuts.unwrap();
    assert!(profile.matches(&saved.job.settings));
    current.apply(&mut saved.job.settings);
    h.set_cuts(saved).unwrap();
    h.undo();
    assert_eq!(h.project().cuts.as_ref().unwrap().job, job);
    reopened.commit(vec![]).unwrap();
    assert!(read(&path).unwrap().is_empty());
}
#[test]
fn merge_preserves_existing_ids_and_skips_exact_duplicates() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("blades.json");
    let input = tmp.path().join("web.json");
    let mut b = Blades::load(Some(path.clone()));
    b.commit(vec![blade("a", "Table", 3.)]).unwrap();
    fs::write(&input,r#"{"version":1,"type":"cutcraft-tool-library","profiles":[{"id":"a","name":"Track","kerf":1.5},{"id":"b","name":"Table","kerf":3}]}"#).unwrap();
    b.import(&input).unwrap();
    b.import(&input).unwrap();
    assert_eq!(b.profiles.len(), 2);
    assert_eq!(b.profiles[0], blade("a", "Table", 3.));
    assert_ne!(b.profiles[1].id, "a");
    assert_eq!(read(&path).unwrap(), b.profiles);
    let raw = fs::read(&path).unwrap();
    for bad in [
        b"{}".to_vec(),
        vec![b' '; LIMIT + 1],
        encode(&[blade("c", "One", 1.), blade("c", "Two", 2.)]).unwrap(),
    ] {
        fs::write(&input, bad).unwrap();
        assert!(b.import(&input).is_err());
        assert_eq!(fs::read(&path).unwrap(), raw);
    }
}
#[test]
fn invalid_library_or_stale_writer_cannot_replace_saved_data() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("blades.json");
    let mut first = Blades::load(Some(path.clone()));
    let mut second = Blades::load(Some(path.clone()));
    first.commit(vec![blade("one", "First", 1.)]).unwrap();
    assert!(second.commit(vec![blade("two", "Second", 2.)]).is_err());
    assert_eq!(read(&path).unwrap(), first.profiles);
    fs::write(&path, "corrupt").unwrap();
    let mut third = Blades::load(Some(path.clone()));
    assert!(third.commit(vec![]).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "corrupt");
    for b in [
        blade("a", " ", 1.),
        blade("", "B", 1.),
        blade("a", "B", 0.),
        blade("a", "B", 50.1),
    ] {
        assert!(validate(vec![b]).is_err());
    }
    assert!(validate((0..101).map(|i| blade(&i.to_string(), "A", 1.)).collect()).is_err());
}
#[test]
fn profile_dialog_applies_saved_kerf() {
    use egui_kittest::{Harness, kittest::Queryable};
    let dir = tempfile::tempdir().unwrap();
    let mut h = Harness::new_ui_state(
        |ui, (b, j): &mut (Blades, Job)| b.dialog(ui.ctx(), j),
        (Blades::preview(dir.path(), true).unwrap(), Job::cabinet()),
    );
    h.run();
    h.get_all_by_label("Use").nth(1).unwrap().click();
    h.run();
    let (b, j) = h.state();
    assert!(b.draft.is_none());
    assert_eq!(j.settings.kerf, 3.175);
    assert_eq!(j.settings.blade_profile_id.as_deref(), Some("table"));
}

#[test]
fn library_transfer_preserves_project_links_for_identical_blades() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("library.json");
    let rows = vec![blade("saw1", "Thin", 1.6), blade("saw2", "Thin", 1.6)];
    fs::write(&source, encode(&rows).unwrap()).unwrap();
    let mut b = Blades::load(Some(dir.path().join("destination.json")));
    b.import(&source).unwrap();
    b.import(&source).unwrap();
    assert_eq!(b.profiles, rows);
}
