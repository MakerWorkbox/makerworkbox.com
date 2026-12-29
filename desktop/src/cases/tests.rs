use super::*;
use crate::project;
use scad_engine::Format;
use std::io::{Cursor, Read};
#[test]
fn case_geometry() {
    let mut engine = Engine::default();
    let d = Design::default();
    let mut volumes = Vec::new();
    for part in [Part::Base, Part::Open, Part::Closed, Part::Exploded] {
        let (g, bom, _) = d
            .generate(&mut engine, Some(part), 120, true, &|| false)
            .unwrap();
        let Geometry::Solid(m) = g.as_ref() else {
            panic!()
        };
        let [x, y, z] = m.bounds().unwrap().size();
        assert!((x - 269.).abs() < 0.01);
        if part == Part::Base {
            assert!((y - 245.4).abs() < 0.01 && (z - 35.5).abs() < 0.01);
            assert_eq!(bom, "6 M3x30");
            let stl = d
                .encode(
                    part,
                    &g,
                    Format::StlBinary,
                    &crate::baseplate::default_printer(),
                )
                .unwrap();
            assert!(stl.starts_with(b"smkent"));
        } else {
            assert!(
                d.encode(
                    part,
                    &g,
                    Format::ThreeMf,
                    &crate::baseplate::default_printer()
                )
                .is_err()
            );
            volumes.push((z, m.volume()));
        }
    }
    assert!(volumes[0].0 > volumes[1].0 + 180.);
    assert!((volumes[2].0 - volumes[0].0 - 40.).abs() < 0.01);
    assert!(volumes.iter().all(|(_, v)| (v - volumes[0].1).abs() < 1.));
}
#[test]
fn case_kit() {
    for d in [
        Design::default(),
        Design {
            width: 3,
            depth: 3,
            stack: true,
            clips: true,
            ..Default::default()
        },
        Design {
            window: true,
            ..Default::default()
        },
        Design {
            bottom: 7,
            lid: 3,
            handle: true,
            clips: true,
            stack: true,
            third: true,
            latch: "draw".into(),
            ..Default::default()
        },
    ] {
        let mut kit = zip::ZipArchive::new(Cursor::new(
            d.kit(&crate::baseplate::default_printer()).unwrap(),
        ))
        .unwrap();
        let mut list = String::new();
        kit.by_name("Parts.txt")
            .unwrap()
            .read_to_string(&mut list)
            .unwrap();
        assert!(list.contains("CC BY-SA 4.0"));
        assert_eq!(kit.len(), d.parts().len() + 1 + usize::from(d.window));
        if d.window {
            assert!(list.contains("layer 12 "));
            assert!(kit.by_name("panel.svg").is_ok());
        }
        for (p, n) in d.parts() {
            assert!(list.contains(&format!("{n} × {}", p.title())));
            let mut bytes = vec![];
            kit.by_name(&format!("{}.3mf", p.key()))
                .unwrap()
                .read_to_end(&mut bytes)
                .unwrap();
            let mut part = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
            let mut xml = String::new();
            part.by_name("3D/3dmodel.model")
                .unwrap()
                .read_to_string(&mut xml)
                .unwrap();
            let pause = part.by_name("Metadata/custom_gcode_per_layer.xml");
            if p == Part::Lid && d.window {
                let mut text = String::new();
                pause.unwrap().read_to_string(&mut text).unwrap();
                assert!(text.contains(r#"<plate_info id="1"/><layer top_z="2.6" type="1""#));
            } else {
                assert!(pause.is_err());
            }
            assert!(xml.contains("CC BY-SA 4.0") && xml.contains("<triangle "));
        }
    }
}
#[test]
fn case_history() {
    let mut h = project::History::default();
    h.set_rugged(Design::default(), None).unwrap();
    let mut d = Design {
        width: 8,
        ..Default::default()
    };
    h.set_rugged(d.clone(), None).unwrap();
    d.width = 9;
    h.set_rugged(d.clone(), Some(h.revision())).unwrap();
    h.undo();
    assert_eq!(h.project().rugged, Some(Design::default()));
    h.redo();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("case.mwb");
    project::save(&path, h.project()).unwrap();
    assert_eq!(project::open(&path).unwrap().rugged, Some(d));
    let mut json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    json["version"] = json!(11);
    std::fs::write(&path, json.to_string()).unwrap();
    assert!(project::open(&path).is_err());
}
#[test]
fn case_controls_change_solids() {
    let mut engine = Engine::default();
    let mut volume = |d: &Design, p, angle, hardware| {
        let g = d
            .render(&mut engine, p, angle, hardware, &|| false)
            .unwrap();
        let Geometry::Solid(m) = g.as_ref() else {
            panic!()
        };
        (m.volume(), m.bounds().unwrap().size()[2])
    };
    let mut d = Design::default();
    let open = volume(&d, Part::Open, 120, true);
    assert!(volume(&d, Part::Open, 120, false).0 < open.0 - 1000.);
    let partial = volume(&d, Part::Open, 45, true);
    assert!((partial.0 - open.0).abs() < 1. && partial.1 < open.1);
    let lid = volume(&d, Part::Lid, 0, true);
    d.window = true;
    let clear = volume(&d, Part::Lid, 0, true);
    assert!(clear.0 < lid.0);
    d.bars = false;
    assert!(volume(&d, Part::Lid, 0, true).0 < clear.0);
    d.stack = true;
    let stacked = volume(&d, Part::Lid, 0, true);
    d.hold_bins = false;
    assert!(volume(&d, Part::Lid, 0, true).0 < stacked.0);
}
#[test]
fn sheet_follows_hinge_and_stays_out_of_print() {
    let d = Design::fixture(true);
    let hinge = [35., 20., 123., 0.2];
    let sheet = d.sheet_mesh(Part::Lid, 0, hinge);
    assert!(sheet.is_closed());
    assert!((sheet.bounds().unwrap().min[2] - 0.6).abs() < 1e-8);
    let [w, h, t] = sheet.bounds().unwrap().size();
    assert_eq!([w, h], [238., 196.]);
    assert!((t - d.sheet).abs() < 1e-8);
    let closed = d.sheet_mesh(Part::Closed, 0, hinge);
    assert!((closed.bounds().unwrap().max[2] - 54.6).abs() < 1e-8);
    let mut engine = Engine::default();
    for p in [Part::Lid, Part::Open, Part::Exploded, Part::Closed] {
        let g = d.render(&mut engine, p, 90, true, &|| false).unwrap();
        let Geometry::Solid(m) = g.as_ref() else {
            panic!()
        };
        assert_eq!(
            m.colors.iter().filter(|&&c| c == sheet.colors[0]).count(),
            if p.assembly() {
                sheet.triangles.len()
            } else {
                0
            }
        );
        if p == Part::Lid {
            let stl = d
                .encode(
                    p,
                    &g,
                    Format::StlBinary,
                    &crate::baseplate::default_printer(),
                )
                .unwrap();
            assert_eq!(
                stl.len(),
                84 + p.print_mesh(&g).unwrap().triangles.len() * 50
            );
        }
    }
    let open = d.sheet_mesh(Part::Open, 90, hinge);
    let lifted = d.sheet_mesh(Part::Exploded, 90, hinge);
    for (a, b) in open.vertices.iter().zip(lifted.vertices) {
        assert!((b[2] - a[2] - 40.).abs() < 1e-8);
    }
}

#[test]
fn queued_case_survives_edits_and_exports_only_the_selected_pause() {
    use crate::queue::{Batch, Bed, Job};
    let mut h = project::History::default();
    let d = Design::fixture(true);
    h.set_rugged(d.clone(), None).unwrap();
    h.queue_case().unwrap();
    assert_eq!(h.project().jobs.iter().map(Job::copies).sum::<u16>(), 5);
    h.undo();
    assert!(h.project().jobs.is_empty());
    h.redo();
    h.set_rugged(Design::default(), None).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("queue.mwb");
    project::save(&file, h.project()).unwrap();
    let p = project::open(&file).unwrap();
    assert_eq!(p.jobs, d.queue_parts());
    let batch = Batch::build(
        &mut Engine::default(),
        p.jobs.clone(),
        Bed::new(p.printer.as_ref()),
        &|| false,
    )
    .unwrap();
    assert_eq!(batch.count(), 2);
    for i in 0..=2 {
        let path = dir.path().join(format!("plate-{i}.3mf"));
        if i == 2 {
            batch.export(&p, &path, None).unwrap();
        } else {
            batch.export_page(&p, i, &path).unwrap();
        }
        let mut archive = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
        let pause = archive.by_name("Metadata/custom_gcode_per_layer.xml");
        if i == 0 {
            assert!(pause.is_err());
            continue;
        }
        let mut text = String::new();
        pause.unwrap().read_to_string(&mut text).unwrap();
        assert_eq!(text.matches("<layer ").count(), 1);
        assert!(text.contains(&format!(r#"<plate_info id="{i}"/><layer top_z="2.6""#)));
    }
}

#[test]
fn independent_lids_can_have_different_layers() {
    use crate::queue::{self, Batch, Bed, Job};
    let lid = |layer| Job::Case {
        case: Box::new(Design {
            layer,
            ..Design::fixture(true)
        }),
        part: Part::Lid,
        copies: 1,
    };
    let p = project::Project {
        jobs: vec![lid(0.2), lid(0.16)],
        ..Default::default()
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lids.zip");
    assert!(
        Batch::build(
            &mut Engine::default(),
            p.jobs.clone(),
            Bed::new(None),
            &|| false
        )
        .is_err()
    );
    queue::export::parts(&p, &path, None).unwrap();
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    for (index, layer) in [(1, "0.2"), (2, "0.16")] {
        let mut data = vec![];
        zip.by_name(&format!("{index:03} - 1x Case Lid.3mf"))
            .unwrap()
            .read_to_end(&mut data)
            .unwrap();
        let mut project = zip::ZipArchive::new(Cursor::new(data)).unwrap();
        let settings: serde_json::Value =
            serde_json::from_reader(project.by_name("Metadata/project_settings.config").unwrap())
                .unwrap();
        assert_eq!(settings["layer_height"], layer);
        assert_eq!(settings["initial_layer_print_height"], layer);
    }
    let mut h = project::History::default();
    h.queue_baseplate(Some(1), true).unwrap();
    let mut mixed = h.project().clone();
    mixed.jobs.push(lid(0.16));
    mixed.printer.as_mut().unwrap().layer = 0.2;
    let Job::GridClick { gridclick, .. } = &mut mixed.jobs[0] else {
        panic!()
    };
    gridclick.peel = Some(0.16);
    assert!(queue::export::parts(&mixed, &dir.path().join("mixed.zip"), None).is_err());
}
