//! Optional black-box checks. The local reference exports are never embedded.
use makerworkbox_label_fit::{COUPON_FLOOR, PROFILE_ID, Size, generate};
use manifold3d::Manifold;
use std::{collections::HashMap, env, fs, path::PathBuf};

// Weld identical vertices from trusted binary STL fixtures. Preserve winding.
fn reference(file: &str) -> Manifold {
    let dir = PathBuf::from(env::var_os("LABEL_FIT_REFERENCES").expect("set LABEL_FIT_REFERENCES"));
    let bytes = fs::read(dir.join(file)).unwrap();
    let count = u32::from_le_bytes(bytes[80..84].try_into().unwrap());
    assert_eq!(bytes.len(), 84 + count as usize * 50);
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut lookup = HashMap::new();
    for triangle in bytes[84..].as_chunks::<50>().0 {
        for point in triangle[12..48].as_chunks::<12>().0 {
            let index = lookup.entry(point).or_insert_with(|| {
                let index = (vertices.len() / 3) as u32;
                for value in point.as_chunks::<4>().0 {
                    vertices.push(f32::from_le_bytes(*value));
                }
                index
            });
            indices.push(*index);
        }
    }
    Manifold::from_mesh_f32(&vertices, 3, &indices).unwrap()
}

#[test]
#[ignore = "requires the two local STL exports listed in README.md"]
fn legacy_cross_fit() {
    let parts = generate(PROFILE_ID, Size::Gridfinity { half_units: 2 }).unwrap();
    let label = reference("labels-emboss-test/label.stl").translate(-18.0, -5.5, 0.0);
    let gauge =
        reference("verify-socket-test-fit-3f558626ad/accessory.stl").translate(-18.15, -5.65, -1.0);
    let coupon = parts.coupon.translate(0.0, 0.0, -COUPON_FLOOR);
    for (name, positive, receiver) in [
        ("legacy in legacy", &label, &gauge),
        ("legacy in new", &label, &coupon),
        ("new in legacy", &parts.label, &gauge),
    ] {
        let overlap = |z| {
            let intersection = positive.translate(0.0, 0.0, z).intersection(receiver);
            intersection.status().unwrap();
            intersection.volume()
        };
        let seated = overlap(0.0);
        let lifted = overlap(0.3);
        println!("{name}: seated {seated:.8}, lifted {lifted:.8} mm^3");
        assert!(seated.abs() < 0.001);
        assert!((0.60..0.61).contains(&lifted));
    }
}
