use super::*;
use crate::{cuts, labels, project};
use serde_json::json;

fn example(name: &str) -> Value {
    json!({"name":name,"date":123,"favorite":false,"layout":{"profile":"gf","width":420,"depth":294,"height":4,"bins":[
        {"x":1,"y":2,"w":3,"d":1,"text":"A+B"}]},
        "tools":{"#bins":"?width=3&depth=1","#gridclick":"?plate_size=420%2C294"}})
}
fn transfer(p: Value) -> String {
    json!({"format":"makerworkbox/project/1","project":p}).to_string()
}
fn backup() -> Value {
    let mut data = json!({});
    for key in KEYS {
        data[key] = Value::Null
    }
    data[PROJECTS] = json!(json!([example("First"), example("Second")]).to_string());
    json!({"format":"makerworkbox/1","data":data})
}

fn roundtrip(p: &Project) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("new.mwb");
    project::save(&path, p).unwrap();
    assert_eq!(&project::open(&path).unwrap(), p);
}

#[test]
fn project_file_and_link_agree_and_ignore_browser_queue() {
    let mut web = example("M3 · 基板");
    web["queueId"] = json!("untrusted");
    web["tools"]["#cases"] = json!("?width=3");
    let url = format!(
        "https://makerworkbox.com/#design={}",
        web.to_string()
            .as_bytes()
            .iter()
            .map(|b| format!("%{b:02X}"))
            .collect::<String>()
    );
    let (p, notes) = import_at(&transfer(web), 0).unwrap();
    assert_eq!(names(&url).unwrap(), ["M3 · 基板"]);
    assert_eq!(import_at(&url, 0).unwrap().0, p);
    assert!(p.jobs.is_empty());
    assert_eq!(p.layout.tiles[0].name, "A+B");
    assert_eq!(p.layout.tiles[0].bin.width, 3);
    assert_eq!(p.bin.width, 3);
    assert_eq!(p.baseplate.size, [420., 294.]);
    assert!(notes.iter().any(|s| s.contains("case design")));
    roundtrip(&p);
}

#[test]
fn choose_project_without_losing_shared_libraries() {
    let mut b = backup();
    let data = &mut b["data"];
    data[LAYOUT] = json!(example("Live")["layout"].to_string());
    data["makerworkbox.labels.v1"] = json!(
        json!({"labels":[labels::Label::sample()],"defaults":labels::Defaults::default()})
            .to_string()
    );
    data["cutcraft.projects.v1"] = json!(
        json!([
            {"id":"1","project":cuts::Job::cabinet()},
            {"id":"2","project":cuts::Job::frame()},
            {"id":"3","project":cuts::Job::frame()}
        ])
        .to_string()
    );
    let input = b.to_string();
    assert_eq!(
        names(&input).unwrap(),
        ["First", "Second", "Current web layout"]
    );
    assert!(import_at(&input, 3).is_err());
    let (p, notes) = import_at(&input, 1).unwrap();
    assert!(notes[0].contains("Second"));
    assert!(
        notes
            .iter()
            .any(|s| s.contains("Skipped cut plan “Workshop frame”"))
    );
    assert_eq!(p.labels, vec![labels::Label::sample()]);
    assert_eq!(p.cuts.as_ref().unwrap().job, cuts::Job::cabinet());
    assert_eq!(p.other_cuts.as_ref().unwrap().job, cuts::Job::frame());
    roundtrip(&p);
}

#[test]
fn hf_sections_and_both_bin_tools() {
    let mut web = example("HF");
    web["layout"] = json!({"profile":"high","width":10,"depth":4,"height":4,"bins":[
        {"x":0,"y":0,"w":2,"d":1,"text":"","section":"right","custom":{"gap":3}}]});
    web["tools"]["#storehouse"] = json!("?profile=high&width=3&depth=2&label=none&across=1&gap=2");
    let p = import_at(&transfer(web), 0).unwrap().0;
    assert!(p.other_bin.is_some());
    assert_eq!(p.bin.hf.as_ref().unwrap().gap_y, 2.0);
    assert_eq!(p.bin.columns, 2);
    assert_eq!(p.layout.tiles[0].section, crate::layout::Section::Right);
    let hf = p.layout.tiles[0].bin.hf.as_ref().unwrap();
    assert_eq!((hf.gap, hf.gap_y), (3.0, 0.75));
    roundtrip(&p);
}

#[test]
fn hf_walls_and_floors_match_the_website() {
    let hf = |options: Value, custom: Value| {
        let mut web = example("Walls");
        web["layout"] = json!({"profile":"high","width":10,"depth":4,"height":4,"options":options,
            "bins":[{"x":0,"y":0,"w":2,"d":1,"text":"","custom":custom}]});
        import_at(&transfer(web), 0).map(|(p, notes)| {
            assert!(
                !notes
                    .iter()
                    .any(|n| n.contains("floorThickness") || n.contains("hfWall"))
            );
            roundtrip(&p);
            let h = p.layout.tiles[0].bin.hf.unwrap();
            (h.wall, h.floor())
        })
    };
    let options = |wall: Option<f64>| {
        let mut o = json!({"label":"named","position":"center","tape":9,"scoop":0});
        if let Some(wall) = wall {
            o["hfWall"] = json!(wall);
        }
        o
    };
    for (wall, custom, expected) in [
        (Some(0.8), json!({}), (0.8, 1.2)),
        (Some(1.2), json!({}), (1.2, 1.2)),
        (Some(0.8), json!({"wall":1.6}), (1.6, 1.2)),
        (Some(1.2), json!({"wall":0.8,"floorThickness":2}), (0.8, 2.)),
        (None, json!({}), (1.2, 1.2)),
        (None, json!({"wall":1.6}), (1.6, 1.6)),
        (None, json!({"wall":0.8}), (0.8, 1.2)),
    ] {
        assert_eq!(
            hf(options(wall), custom.clone()).unwrap(),
            expected,
            "{wall:?} {custom}"
        );
    }
    assert!(hf(options(Some(1.)), json!({})).is_err());
    assert!(hf(options(None), json!({"floorThickness":0.8})).is_err());
    let mut empty = options(None);
    empty["hfWall"] = Value::Null;
    assert!(hf(empty, json!({})).is_err());

    for (link, expected) in [
        ("?profile=high&wall=0.8", (0.8, 1.2)),
        ("?profile=high&wall=1.6", (1.6, 1.6)),
        ("?profile=high&wall=1.6&floorThickness=1.2", (1.6, 1.2)),
    ] {
        let mut web = example("Link");
        web["tools"] = json!({"#storehouse":link});
        let p = import_at(&transfer(web), 0).unwrap().0;
        let h = p.bin.hf.unwrap();
        assert_eq!((h.wall, h.floor()), expected, "{link}");
        roundtrip(&p);
    }
}

#[test]
fn rotated_tool_preserves_the_two_finger_grips() {
    let mut web = example("Tools");
    web["layout"]["bins"][0] = json!({"x":0,"y":0,"w":2,"d":3,"text":"Tool","tool":{
        "width":100,"length":22,"shape":"capsule","depth":12,"clearance":0.5,"turn":1,"grips":true
    }});
    let p = import_at(&transfer(web), 0).unwrap().0;
    let pockets = &p.layout.tiles[0].bin.tools.as_ref().unwrap().pockets;
    assert_eq!(pockets.len(), 3);
    assert_eq!(pockets[0].angle, -90.);
    assert_eq!([pockets[1].x, pockets[2].x], [-11., 11.]);
    roundtrip(&p);
}

#[test]
fn browser_with_only_labels_gets_an_empty_drawer() {
    let mut b = backup();
    b["data"][PROJECTS] = Value::Null;
    b["data"]["makerworkbox.labels.v1"] = json!(json!([labels::Label::sample()]).to_string());
    let p = import_at(&b.to_string(), 0).unwrap().0;
    assert_eq!(p.labels, vec![labels::Label::sample()]);
    assert!(p.layout.tiles.is_empty());
    roundtrip(&p);
}

#[test]
fn reject_invalid_versions_links_grids_and_library_entries() {
    for input in [
        "#design=%",
        "#design=%FF",
        "file:///test#design={}",
        "{}",
        r#"{"format":"makerworkbox/2"}"#,
    ] {
        assert!(names(input).is_err())
    }
    assert!(names(&"x".repeat(MAX + 1)).is_err());
    let mut web = example("A");
    let tile = web["layout"]["bins"][0].clone();
    web["layout"]["bins"].as_array_mut().unwrap().push(tile);
    assert!(names(&transfer(web)).is_err());
    let mut b = backup();
    b["data"][PROJECTS] = Value::Null;
    b["data"]["makerworkbox.labels.v1"] = json!(r#"{"labels":[{}]}"#);
    assert!(names(&b.to_string()).is_err());
    b["data"]["makerworkbox.labels.v1"] = json!("42");
    assert!(names(&b.to_string()).is_err());
    let mut b = backup();
    b["data"]["unknown"] = Value::Null;
    assert!(names(&b.to_string()).is_err());
    let mut b = backup();
    b["data"].as_object_mut().unwrap().remove(PRESETS);
    assert!(names(&b.to_string()).is_ok());
}

#[test]
#[ignore = "Set MWB_WEB_EXPORT to a downloaded dashboard JSON file or design link text file"]
fn dashboard_export_reopens_as_native_project() {
    let input = std::fs::read_to_string(std::env::var_os("MWB_WEB_EXPORT").unwrap()).unwrap();
    let names = names(&input).unwrap();
    assert!(!names.is_empty());
    for index in 0..names.len() {
        let (p, _) = import_at(&input, index).unwrap();
        roundtrip(&p);
    }
}

#[test]
fn bad_rows_do_not_displace_valid_designs() {
    let mut b = backup();
    let data = &mut b["data"];
    let mut invalid = example("Out of bounds");
    invalid["layout"]["bins"][0]["x"] = json!(25);
    let mut bad_tool = example("Broken bin");
    bad_tool["tools"]["#bins"] = json!("?width=12");
    data[PROJECTS] = json!(json!([invalid, bad_tool, example("Safe")]).to_string());
    data[LAYOUT] = json!("invalid");
    data["makerworkbox.labels.v1"] = json!(
        json!({"defaults":{"surface":"bad"},"labels":[
            {"id":"m3-lock-nut","name":"Bad label"},labels::Label::sample()
        ]})
        .to_string()
    );
    data["cutcraft.projects.v1"] =
        json!(json!([
        {"id":"same","project":{"name":"Bad plan"}},{"id":"same","project":cuts::Job::cabinet()}
    ]).to_string());
    data["makerworkbox.printers.v1"] = json!(
        json!({"active":"good","profiles":[
            {"id":"bad","name":"Bad printer"},
            {"id":"good","name":"Printer","width":200,"depth":210,"layer":0.2,"nozzle":0.4}
        ]})
        .to_string()
    );
    let input = b.to_string();
    assert_eq!(names(&input).unwrap(), ["Safe"]);
    let (p, notes) = import_at(&input, 0).unwrap();
    let text = notes.join(" ");
    for skipped in [
        "Out of bounds",
        "Broken bin",
        "current web layout",
        "Bad label",
        "label defaults",
        "Bad plan",
        "Bad printer",
    ] {
        assert!(text.contains(skipped), "{text}");
    }
    assert_eq!(p.labels, vec![labels::Label::sample()]);
    assert_eq!(p.cuts.as_ref().unwrap().job, cuts::Job::cabinet());
    assert_eq!(p.printer.as_ref().unwrap().name, "Printer");
    roundtrip(&p);
    b["data"][PROJECTS] = json!(json!([invalid]).to_string());
    assert!(names(&b.to_string()).unwrap_err().contains("Out of bounds"));
}

#[test]
fn fractional_tape_and_legacy_lip_are_disclosed() {
    for (q, tape) in [("ledge=3.5", 4), ("ledge=custom&customTape=15.5", 16)] {
        let mut web = example("Adhesive");
        web["tools"]["#bins"] = json!(format!("?style=adhesive&lip=reduced_double&{q}"));
        let (p, notes) = import_at(&transfer(web), 0).unwrap();
        assert_eq!(p.bin.finish.tape, tape);
        assert_eq!(p.bin.finish.lip, crate::bin::Lip::Reduced);
        assert!(notes.iter().any(|s| s.contains("double reduced")));
        assert!(
            notes
                .iter()
                .any(|s| s.contains("nearest whole width") && s.contains(&format!("{tape} mm")))
        );
        roundtrip(&p);
    }
}

#[test]
fn inactive_form_fields_do_not_mask_real_omissions() {
    let mut web = example("Stock");
    let form = "?width=2&depth=1&height=4&paint=plain&bodyColor=%23ffffff&accent=%232854bf&band=3&columns=1&rows=1&style=cullenect&ledge=9&customTape=15&units=1&wall=back&position=fill&lip=reduced&clip=disabled&sideX=1&sideY=1&topHeight=2&topWidth=10";
    web["tools"]["#bins"] = json!(form);
    let (_, notes) = import_at(&transfer(web.clone()), 0).unwrap();
    assert!(!notes.iter().any(|s| s.contains("Skipped")), "{notes:?}");
    web["tools"]["#bins"] = json!(format!(
        "{}&unknown=private-text",
        form.replace("clip=disabled", "clip=both")
    ));
    let (_, notes) = import_at(&transfer(web), 0).unwrap();
    let text = notes.join(" ");
    assert!(text.contains("clip=both") && text.contains("unknown"));
    assert!(!text.contains("private-text"));
}
