use super::{MAX_POINTS, Point, svg};
use customizer_runtime::{Document, Overrides};
use manifold3d::{Manifold, MeshGL64};
use scad_engine::{Geometry, Mesh, Shape};
use std::path::Path;

const SINGLE: &str =
    "Choose a SCAD model with one closed outline and no holes when viewed from above.";

/// Import a snapshot of the final render at the file's defaults. Z never sets pocket depth.
pub(super) fn import(
    path: &Path,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<(Vec<Point>, f64, f64), String> {
    let root = path.parent().ok_or("Choose a local SCAD file.")?;
    let entry = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("Invalid file name.")?;
    let doc = Document::open(root, entry)?;
    let outcome = doc.render(&Overrides::new(), false, cancelled)?;
    let footprint;
    let shape = match outcome.rendered.geometry.as_deref().ok_or(SINGLE)? {
        Geometry::Flat(shape) => shape,
        Geometry::Solid(mesh) => {
            footprint = project(mesh)?;
            &footprint
        }
    };
    let [outline] = shape.outlines.as_slice() else {
        return Err(SINGLE.into());
    };
    normalize(outline)
}

// Match projection(cut=false) in scad-geom, including the nonzero union of
// overlapping shadows from objects at different heights.
fn project(mesh: &Mesh) -> Result<Shape, String> {
    const CLOSED: &str = "Use a closed solid or a flat SCAD outline for the pocket.";
    // Bound additional work after the engine's timed render. Projection itself
    // has no cancellation callback.
    if mesh.triangles.len() > 1_000_000 || mesh.vertices.len() > 1_000_000 {
        return Err("Simplify the solid or supply a 2D SCAD outline.".into());
    }
    let vertices = mesh.vertices.as_flattened();
    if !vertices.iter().all(|v| v.is_finite()) {
        return Err(CLOSED.into());
    }
    let indices: Vec<u64> = mesh
        .triangles
        .as_flattened()
        .iter()
        .copied()
        .map(u64::from)
        .collect();
    let raw = MeshGL64::new(vertices, 3, &indices).map_err(|_| CLOSED)?;
    let solid = Manifold::from_meshgl64(&raw).map_err(|_| CLOSED)?;
    solid.status().map_err(|_| CLOSED)?;
    Ok(Shape::from_nonzero(&solid.project()))
}

fn normalize(outline: &[Point]) -> Result<(Vec<Point>, f64, f64), String> {
    if outline.len() > MAX_POINTS {
        return Err(format!(
            "Simplify the SCAD outline to {MAX_POINTS} points or fewer."
        ));
    }
    let mut points = outline.to_vec();
    let mut size = [0.; 2];
    for axis in 0..2 {
        let min = points.iter().map(|p| p[axis]).fold(f64::INFINITY, f64::min);
        let max = points
            .iter()
            .map(|p| p[axis])
            .fold(f64::NEG_INFINITY, f64::max);
        let span = max - min;
        if !(0.1..=1000.).contains(&span) {
            return Err("Use a footprint between 0.1 and 1,000 mm on each axis.".into());
        }
        size[axis] = span;
        for p in &mut points {
            p[axis] = (p[axis] - min) / span - 0.5;
        }
    }
    svg::validate(&points)?;
    Ok((points, size[0], size[1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from_source(source: &str) -> Result<(Vec<Point>, f64, f64), String> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Tool shape.scad");
        std::fs::write(&path, source).unwrap();
        import(&path, &|| false)
    }

    #[test]
    fn imports_flat_outline_in_mm_with_positive_y_and_local_dependencies() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("profile.scad"),
            "module tip(w) { polygon([[0,0],[w,0],[0,10]]); }",
        )
        .unwrap();
        let path = dir.path().join("tool.scad");
        std::fs::write(&path, "use <profile.scad>\nw=24; translate([-8,3]) tip(w);").unwrap();
        let (points, w, h) = import(&path, &|| false).unwrap();
        assert_eq!((w, h), (24., 10.));
        assert_eq!(points.len(), 3);
        assert!(points.contains(&[-0.5, 0.5]));
        assert!(points.contains(&[0.5, -0.5]));
    }

    #[test]
    fn projects_concave_shadow_across_heights_without_slicing_or_taking_a_hull() {
        let (points, w, h) =
            from_source("translate([0,0,5]) cube([20,4,2]); translate([0,0,12]) cube([5,12,1]);")
                .unwrap();
        assert_eq!((w, h), (20., 12.));
        assert!(
            points
                .iter()
                .any(|[x, y]| (*x + 0.25).abs() < 1e-6 && (*y + 1. / 6.).abs() < 1e-6)
        );
    }

    #[test]
    fn rejects_holes_and_disconnected_parts() {
        for source in [
            "difference(){ square(20); translate([2,2]) square(4); }",
            "cube(2); translate([10,0,0]) cube(3);",
            "difference(){ cube(20); translate([2,2,-1]) cube([5,5,22]); }",
        ] {
            assert_eq!(from_source(source).unwrap_err(), SINGLE);
        }
    }

    #[test]
    fn rejects_unsafe_missing_or_oversized_inputs() {
        for source in [
            "include <../outside.scad>\nsquare(10);",
            "square(10); import(\"missing.stl\");",
            "square([1,1001]);",
            "circle(r=20,$fn=600);",
        ] {
            assert!(from_source(source).is_err(), "{source}");
        }
    }
}
