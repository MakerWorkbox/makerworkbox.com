use makerworkbox_label_fit::{COUPON_FLOOR, FitError, PROFILE_ID, Size, generate};
use manifold3d::Manifold;

const UNIT: Size = Size::Gridfinity { half_units: 2 };

fn near(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-6,
        "got {actual}, expected {expected}"
    );
}

fn overlap(a: &Manifold, b: &Manifold) -> f64 {
    let common = a.intersection(b);
    common.status().unwrap();
    common.volume()
}

#[test]
fn no_implicit_scaling_or_revision_fallback() {
    for half_units in [0, 1, 3, 4, u16::MAX] {
        assert!(matches!(
            generate(PROFILE_ID, Size::Gridfinity { half_units }),
            Err(FitError::UnsupportedSize)
        ));
    }
    for size in [Size::Hf, Size::Case] {
        assert!(matches!(
            generate(PROFILE_ID, size),
            Err(FitError::UnsupportedSize)
        ));
    }
    for id in ["", "makerworkbox.label-fit.1u.v2", "latest"] {
        assert!(matches!(
            generate(id, UNIT),
            Err(FitError::UnsupportedProfile)
        ));
    }
}

#[test]
fn single_solids_share_a_centered_datum() {
    let p = generate(PROFILE_ID, UNIT).unwrap();
    for (part, dimensions, volume) in [
        (&p.label, [36.0, 11.0, 1.2], 419.759366),
        (&p.cutter, [36.3, 11.3, 1.2], 486.230854),
        (&p.coupon, [40.0, 15.0, 2.2], 814.190217),
    ] {
        part.status().unwrap();
        assert_eq!(part.decompose().len(), 1);
        let bounds = part.bounding_box().unwrap();
        for (actual, expected) in bounds.dimensions().into_iter().zip(dimensions) {
            near(actual, expected);
        }
        for (actual, expected) in
            bounds
                .min()
                .into_iter()
                .zip([-dimensions[0] / 2.0, -dimensions[1] / 2.0, 0.0])
        {
            near(actual, expected);
        }
        assert!((part.volume() - volume).abs() < 0.001);
    }
}

#[test]
fn grooves_step_out_below_a_continuous_face() {
    let p = generate(PROFILE_ID, UNIT).unwrap();
    let probe = Manifold::cube(0.1, 8.0, 0.1, true);
    for center in [-12.13, 0.0, 12.13] {
        for (z, gap) in [(0.1, 0.95), (0.5, 1.95)] {
            for sign in [-1.0, 1.0] {
                let on_edge = probe.translate(center + sign * gap / 2.0, 0.0, z);
                near(overlap(&p.label, &on_edge), probe.volume() / 2.0);
            }
        }
        near(
            overlap(&p.label, &probe.translate(center, 0.0, 1.0)),
            probe.volume(),
        );
    }
}

#[test]
fn seated_fit_retention_and_ejection() {
    let p = generate(PROFILE_ID, UNIT).unwrap();
    let receiver = p.coupon.translate(0.0, 0.0, -COUPON_FLOOR);
    near(overlap(&p.label, &receiver), 0.0);
    near(overlap(&p.label, &p.cutter), p.label.volume());
    let lifted = overlap(&p.label.translate(0.0, 0.0, 0.3), &receiver);
    println!("new in new: lifted {lifted:.8} mm^3");
    assert!((0.60..0.61).contains(&lifted));
    // The two long rails should catch symmetrically.
    for sign in [-1.0, 1.0] {
        let throat = Manifold::cube(30.0, 0.2, 0.2, true).translate(0.0, sign * 5.45, 0.4);
        near(overlap(&p.cutter, &throat), throat.volume() / 2.0);
    }
    let plunger = Manifold::cylinder(1.1, 2.4, 2.4, 32, false).translate(6.065, 0.0, -COUPON_FLOOR);
    near(overlap(&receiver, &plunger), 0.0);
    near(overlap(&p.label, &plunger), plunger.volume() / 11.0);
}
