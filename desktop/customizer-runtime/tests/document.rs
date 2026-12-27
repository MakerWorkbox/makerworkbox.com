use customizer_runtime::{Document, Literal::*, Overrides, Widget, export};
use scad_engine::{Format, Geometry, Outcome};
use std::{
    collections::BTreeMap,
    fs,
    sync::atomic::{AtomicUsize, Ordering},
};

const ENTRY: &str = "design/main.scad";
fn fixture() -> BTreeMap<std::string::String, Vec<u8>> {
    [
        (
            ENTRY,
            r#"
// include <ignored.scad>
use <../lib/shape.scad>
/* [Size] */
// Width of the solid
width = 2; // [1:0.5:8]
show = true;
height = 1; // [1:Short,3:Tall]
scale_xy = [1,1]; // 0.25
label = ""; // 40
style = "A"; // [A:Alpha,B:Beta]
/* [Hidden] */
internal = 1;
echo(label);
if (show) part(width * scale_xy[0], scale_xy[1], height);
"#,
        ),
        (
            "lib/shape.scad",
            "include <dims.scad>\nmodule part(w,d,h) { cube([w,d,h*ratio]); }",
        ),
        ("lib/dims.scad", "ratio=1;"),
    ]
    .into_iter()
    .map(|(p, s)| (p.into(), s.as_bytes().to_vec()))
    .collect()
}

fn single(source: &str) -> Result<Document, std::string::String> {
    Document::from_files(
        ENTRY,
        BTreeMap::from([(ENTRY.into(), source.as_bytes().to_vec())]),
    )
}

fn assert_block(outcome: &Outcome, width: f64) {
    let Some(Geometry::Solid(mesh)) = outcome.rendered.geometry.as_deref() else {
        panic!("expected solid")
    };
    assert_eq!(mesh.bounds().unwrap().size(), [width, 1., 1.]);
    assert!((mesh.volume() - width).abs() < 1e-8);
    assert!(mesh.is_closed());
    assert_eq!(mesh.components().len(), 1);
}

#[test]
fn local_entry_only_controls_closed_solid_export_and_reconnect() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    for (path, bytes) in fixture() {
        let file = root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    }
    fs::write(root.join("unrelated.scad"), "broken").unwrap();
    let doc = Document::open(root, ENTRY).unwrap();
    assert_eq!(doc.entry(), ENTRY);
    assert_eq!(doc.lock().files.len(), 3);
    let params = doc.parameters();
    assert_eq!(
        params.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        ["width", "show", "height", "scale_xy", "label", "style"]
    );
    assert_eq!(params[0].group, "Size");
    assert_eq!(params[0].description, "Width of the solid");
    assert_eq!(
        params[0].widget,
        Widget::Range {
            min: Some(1.),
            max: 8.,
            step: Some(0.5)
        }
    );
    assert_block(&doc.render(&Overrides::new(), true, &|| false).unwrap(), 2.);
    let values = Overrides::from([("width".into(), Number(4.))]);
    let json = doc.save(&values).unwrap();
    assert!(!json.contains(&root.to_string_lossy().replace('\\', "\\\\")));
    assert!(!json.contains("cube("));
    let (fresh, saved) = Document::reopen(root, &json).unwrap();
    assert_eq!(saved, values);
    let final_result = fresh.render(&saved, false, &|| false).unwrap();
    assert_block(&final_result, 4.);
    assert_eq!(
        export(&final_result, Format::StlBinary).unwrap().len(),
        84 + 50 * 12
    );
    assert!(
        export(&final_result, Format::ThreeMf)
            .unwrap()
            .starts_with(b"PK")
    );
    assert!(export(&final_result, Format::Svg).is_err());
    let nested = root.join("lib/dims.scad");
    fs::write(&nested, "ratio=2;").unwrap();
    assert!(
        Document::reopen(root, &json)
            .unwrap_err()
            .contains("lib/dims.scad")
    );
    fs::remove_file(nested).unwrap();
    let err = Document::reopen(root, &json).unwrap_err();
    assert!(
        err.contains("lib/shape.scad") && err.contains("lib/dims.scad"),
        "{err}"
    );
    assert_block(&doc.render(&saved, false, &|| false).unwrap(), 4.);
}

#[test]
fn snapshot_preserves_typed_choices_vectors_and_escaped_data() {
    let doc = Document::from_files(ENTRY, fixture()).unwrap();
    let values = Overrides::from([
        ("width".into(), Number(4.5)),
        ("height".into(), Number(3.)),
        ("show".into(), Bool(true)),
        ("scale_xy".into(), Vector(vec![2., 1.])),
        ("style".into(), String("B".into())),
        ("label".into(), String("\"; cube(100); //\\\t\n".into())),
    ]);
    let json = doc.save(&values).unwrap();
    let (copy, saved) = Document::reopen_files(fixture(), &json).unwrap();
    assert_eq!(saved, values);
    assert_eq!(copy.lock(), doc.lock());
    let result = copy.render(&saved, true, &|| false).unwrap();
    let Some(Geometry::Solid(mesh)) = result.rendered.geometry.as_deref() else {
        panic!()
    };
    assert_eq!(mesh.bounds().unwrap().size(), [9., 1., 3.]);
    for (key, replacement) in [
        ("version", serde_json::json!(2)),
        ("overrides", serde_json::json!({"width":"sqrt(4)"})),
        ("overrides", serde_json::json!({"width":10})),
        ("overrides", serde_json::json!({"scale_xy":[1,"2"]})),
    ] {
        let mut design: serde_json::Value = serde_json::from_str(&json).unwrap();
        design[key] = replacement;
        assert!(Document::reopen_files(fixture(), &design.to_string()).is_err());
    }
}

#[test]
fn rejects_unknown_fields_invalid_annotations_and_non_literal_values() {
    let doc = Document::from_files(ENTRY, fixture()).unwrap();
    for (field, value) in [
        ("width", Number(8.5)),
        ("width", Number(3.25)),
        ("width", Number(f64::NAN)),
        ("show", Number(1.)),
        ("height", Number(2.)),
        ("height", String("3".into())),
        ("style", String("C".into())),
        ("scale_xy", Vector(vec![1., f64::INFINITY])),
        ("scale_xy", Vector(vec![1.])),
        ("scale_xy", Vector(vec![1., 0.1])),
        ("label", String("x".repeat(41))),
        ("internal", Number(2.)),
        ("ratio", Number(2.)),
    ] {
        let values = Overrides::from([(field.into(), value)]);
        assert!(doc.validate(&values).is_err(), "{values:?}");
        assert!(doc.save(&values).is_err());
        assert!(doc.render(&values, true, &|| false).is_err());
    }
    assert!(single("n=1;\nn=2;").is_err());
    assert!(single("n=2; // [1:0:4]").is_err());
    assert!(single("n=1+2;").unwrap().parameters().is_empty());
}

#[test]
fn refuses_escapes_cycles_missing_or_malformed_assets_and_partial_solids() {
    for source in [
        "include <../../out.scad>",
        "include <../design/main.scad>",
        "include <x.exe>",
        "use <https://invalid/nonlocal.scad>",
        "cube(1); import(\"bad.stl\");",
    ] {
        assert!(single(source).is_err(), "{source}");
    }
    let doc = single("part=\"missing.stl\"; cube(1); import(part);").unwrap();
    assert!(
        doc.render(&Overrides::new(), false, &|| false)
            .err()
            .unwrap()
            .contains("missing.stl")
    );
    let doc = Document::from_files(
        ENTRY,
        BTreeMap::from([
            (ENTRY.into(), b"cube(1); import(\"bad.stl\");".to_vec()),
            ("design/bad.stl".into(), vec![0; 7]),
        ]),
    )
    .unwrap();
    assert!(doc.render(&Overrides::new(), false, &|| false).is_err());
    let doc = single("cube(1); assert(false);").unwrap();
    assert!(doc.render(&Overrides::new(), false, &|| false).is_err());
}

#[test]
fn bounds_graph_and_honors_cancellation_during_evaluation() {
    let mut files = BTreeMap::new();
    for i in 0..34 {
        files.insert(
            format!("{i}.scad"),
            format!("include <{}.scad>", i + 1).into_bytes(),
        );
    }
    assert!(
        Document::from_files("0.scad", files)
            .unwrap_err()
            .contains("depth")
    );
    let doc = single("for(i=[1:10000]) translate([i,0,0]) cube(1);").unwrap();
    let polls = AtomicUsize::new(0);
    let result = doc.render(&Overrides::new(), true, &|| {
        polls.fetch_add(1, Ordering::Relaxed) >= 3
    });
    assert!(result.err().unwrap().contains("cancelled"));
    assert!(polls.load(Ordering::Relaxed) > 3);
}

#[test]
fn flat_shapes_export_as_drawings() {
    let doc = single("square([3,4]);").unwrap();
    let result = doc.render(&Overrides::new(), false, &|| false).unwrap();
    assert!(!export(&result, Format::Svg).unwrap().is_empty());
    assert!(export(&result, Format::StlBinary).is_err());
}

#[test]
fn rejects_defaults_outside_author_constraints() {
    for bad in [
        "n=9; // [1:8]",
        "n=2.3; // [1:0.5:8]",
        "v=[1,8]; // [1:5]",
        "n=3; // [1:One,2:Two]",
        "s=\"abc\"; // 2",
    ] {
        assert!(single(bad).is_err(), "{bad}");
    }
}

#[test]
fn provider_and_local_loader_discover_the_same_literal_assets() {
    let source = br#"
        // use <ignored.scad>
        path = "include <not-a-file.scad>";
        use <../font.ttf>
        include <../lib/first.scad>
        values = import("width.cfg");
        import(center = true, file = "../part.stl");
        surface(file = "depth.png");
        length = dxf_dim("../sheet.dxf");
    "#;
    let actual = customizer_runtime::dependencies(ENTRY, source).unwrap();
    assert_eq!(
        actual,
        [
            "design/depth.png",
            "design/width.cfg",
            "font.ttf",
            "lib/first.scad",
            "part.stl",
            "sheet.dxf"
        ]
    );
    assert!(customizer_runtime::dependencies(ENTRY, b"include <../../bad.scad>").is_err());
    assert!(customizer_runtime::dependencies(ENTRY, b"use <https://invalid/model.scad>").is_err());
    let mut files = BTreeMap::from([
        (
            ENTRY.into(),
            br#"v=import("width.cfg"); cube([v[0],1,1]);"#.to_vec(),
        ),
        ("design/width.cfg".into(), b"[4]".to_vec()),
    ]);
    let doc = Document::from_files(ENTRY, files.clone()).unwrap();
    assert_block(
        &doc.render(&Overrides::new(), false, &|| false).unwrap(),
        4.,
    );
    files.insert("design/width.cfg".into(), b"broken".to_vec());
    let changed = Document::from_files(ENTRY, files).unwrap();
    assert!(changed.render(&Overrides::new(), false, &|| false).is_err());
}

#[test]
fn limits_entry_graph_and_rejects_changed_engine_or_schema() {
    let mut files = fixture();
    for i in 0..498 {
        files.insert(format!("unused/{i}.scad"), vec![]);
    }
    assert!(Document::from_files(ENTRY, files).is_err());
    let doc = Document::from_files(ENTRY, fixture()).unwrap();
    let json = doc.save(&Overrides::new()).unwrap();
    for key in ["engine", "schema"] {
        let mut design: serde_json::Value = serde_json::from_str(&json).unwrap();
        design["lock"][key] = serde_json::json!("unavailable");
        assert!(Document::reopen_files(fixture(), &design.to_string()).is_err());
    }
}

#[test]
fn rejects_overly_nested_source_and_invalid_fonts() {
    let nested = format!("x={}1{};", "(".repeat(600), ")".repeat(600));
    assert!(single(&nested).is_err());
    let files = BTreeMap::from([
        (ENTRY.into(), b"use <../invalid.ttf> cube(1);".to_vec()),
        ("invalid.ttf".into(), vec![0; 8]),
    ]);
    let doc = Document::from_files(ENTRY, files).unwrap();
    assert!(
        doc.render(&Overrides::new(), false, &|| false)
            .err()
            .unwrap()
            .contains("invalid.ttf")
    );
}
