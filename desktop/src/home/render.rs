//! Run cargo test launcher_meshes -- --ignored, then render.py in Blender.
use crate::{
    baseplate::Baseplate,
    bin::{Bin, Label},
    cases, cuts, hf, labels,
    layout::Layout,
    sbc,
};
use scad_engine::{Engine, Geometry};
use std::{fs, sync::Arc};

#[test]
#[ignore = "regenerates the launcher meshes using the local SBC library"]
fn launcher_meshes() -> Result<(), String> {
    fs::create_dir_all("target/launcher").unwrap();
    let save = |name: &str, g: Arc<Geometry>| {
        let Geometry::Solid(m) = g.as_ref() else {
            panic!()
        };
        let colors: Vec<_> = m.colors.iter().map(|c| c.0).collect();
        let data = serde_json::to_vec(&(&m.vertices, &m.triangles, colors)).unwrap();
        fs::write(format!("target/launcher/{name}.json"), data).unwrap();
    };
    let mut e = Engine::default();
    let c = || false;
    let mut hf = hf::Case::Medium.bin();
    hf.width = 2;
    hf.depth = 2;
    hf.columns = 2;
    hf.finish.label = Label::Snap;
    hf.hf.as_mut().unwrap().distribution = hf::Distribution::Columns;
    save("hf", hf.render(&mut e, &c)?);
    save(
        "bins",
        Bin {
            width: 3,
            depth: 2,
            columns: 3,
            ..Bin::default()
        }
        .render(&mut e, &c)?,
    );
    let b = Baseplate {
        size: [211., 169.],
        ..Default::default()
    };
    save("plates", b.render(b.plan([256., 256.])?, None, &c)?);
    save("planner", Layout::example().render(&mut e, &c)?);
    let mut label = scad_engine::Mesh::default();
    for part in labels::Label::sample().render(&mut e, &c)? {
        label.append(&part);
    }
    save("labels", Arc::new(Geometry::Solid(label)));
    save(
        "case",
        cases::Design::default().render(&mut e, cases::Part::Closed, 0, true, &c)?,
    );
    let sbc: sbc::Design = serde_json::from_str(r#"{"board":0,"part":3,"layers":[]}"#).unwrap();
    save(
        "sbc",
        sbc.render(
            &mut e,
            &sbc::local_library().ok_or("Provide MWB_SBC_ARCHIVE")??,
            &c,
        )?,
    );
    let doc = crate::customizer::Design::sample_document()?;
    save(
        "bracket",
        doc.render(&Default::default(), false, &c)?
            .rendered
            .geometry
            .unwrap(),
    );
    fs::write(
        "target/launcher/cuts.json",
        cuts::sample_sheet().to_string(),
    )
    .unwrap();
    Ok(())
}
