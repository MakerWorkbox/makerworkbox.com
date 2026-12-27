use super::{MAX_POINTS, Point};
use resvg::usvg::{self, tiny_skia_path::PathSegment};

const SINGLE: &str = "Choose an SVG with one closed outline and no holes, images, clips or text.";
const INVALID: &str = "Use a closed outline without crossings or overlapping edges.";

pub(super) fn parse(text: &str) -> Result<(Vec<Point>, f64, f64), String> {
    let doc = usvg::roxmltree::Document::parse(text).map_err(|e| e.to_string())?;
    let mut count = 0;
    for node in doc.descendants().filter(|n| n.is_element()) {
        if node.ancestors().take(33).count() > 32 || node.attributes().any(|a| a.name() == "href") {
            return Err(SINGLE.into());
        }
        match node.tag_name().name() {
            "svg" if node == doc.root_element() => (),
            "g" | "title" | "desc" | "metadata" | "defs" => (),
            "rect" | "path" | "circle" | "ellipse" | "polygon" | "polyline" => count += 1,
            _ => return Err(SINGLE.into()),
        }
    }
    if count != 1 {
        return Err(SINGLE.into());
    }
    let opts = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    };
    let tree = usvg::Tree::from_xmltree(&doc, &opts).map_err(|e| e.to_string())?;
    let mut group = tree.root();
    let path = loop {
        if group.clip_path().is_some() || group.mask().is_some() || !group.filters().is_empty() {
            return Err(SINGLE.into());
        }
        match group.children() {
            [usvg::Node::Group(g)] => group = g,
            [usvg::Node::Path(p)] if p.is_visible() => break p,
            _ => return Err(SINGLE.into()),
        }
    };
    let map = |mut p: usvg::tiny_skia_path::Point| {
        path.abs_transform().map_point(&mut p);
        [p.x as f64 * 25.4 / 96., -f64::from(p.y) * 25.4 / 96.]
    };
    let mut out = Vec::new();
    let mut closed = false;
    for segment in path.data().segments() {
        if closed {
            return Err(SINGLE.into());
        }
        let last = out.last().copied().unwrap_or_default();
        match segment {
            PathSegment::MoveTo(p) if out.is_empty() => out.push(map(p)),
            PathSegment::MoveTo(_) => return Err(SINGLE.into()),
            PathSegment::LineTo(p) => out.push(map(p)),
            PathSegment::QuadTo(q, p) => {
                let (q, p) = (map(q), map(p));
                let control = |[x, y]: Point| [(x + 2. * q[0]) / 3., (y + 2. * q[1]) / 3.];
                flatten(&mut out, [last, control(last), control(p), p], 0)?;
            }
            PathSegment::CubicTo(a, b, p) => flatten(&mut out, [last, map(a), map(b), map(p)], 0)?,
            PathSegment::Close => closed = true,
        }
        if out.len() > MAX_POINTS + 1 {
            return Err(complex());
        }
    }
    out.dedup();
    if out.last() == out.first() {
        out.pop();
    } else if !closed {
        return Err(SINGLE.into());
    }
    let mut dimensions = [0.; 2];
    for axis in 0..2 {
        let min = out.iter().map(|p| p[axis]).fold(f64::INFINITY, f64::min);
        let max = out
            .iter()
            .map(|p| p[axis])
            .fold(f64::NEG_INFINITY, f64::max);
        let span = max - min;
        if !(0.1..=1000.).contains(&span) {
            return Err("Use an SVG between 0.1 and 1,000 mm on each axis.".into());
        }
        dimensions[axis] = span;
        for p in &mut out {
            p[axis] = (p[axis] - min) / span - 0.5;
        }
    }
    validate(&out)?;
    Ok((out, dimensions[0], dimensions[1]))
}

fn complex() -> String {
    format!("Simplify the SVG to {MAX_POINTS} points or fewer.")
}

// Subdivide in physical units. The deviation of the two control points from
// the equivalent straight cubic bounds the error along the whole segment.
fn flatten(out: &mut Vec<Point>, [a, b, c, d]: [Point; 4], level: u8) -> Result<(), String> {
    if out.len() > MAX_POINTS || level > 16 {
        return Err(complex());
    }
    if (0..2).all(|k| {
        (3. * b[k] - 2. * a[k] - d[k]).abs() <= 0.09 && (3. * c[k] - a[k] - 2. * d[k]).abs() <= 0.09
    }) {
        out.push(d);
        return Ok(());
    }
    let mid = |p: Point, q: Point| [(p[0] + q[0]) / 2., (p[1] + q[1]) / 2.];
    let (ab, bc, cd) = (mid(a, b), mid(b, c), mid(c, d));
    let (left, right) = (mid(ab, bc), mid(bc, cd));
    let center = mid(left, right);
    flatten(out, [a, ab, left, center], level + 1)?;
    flatten(out, [center, right, cd, d], level + 1)
}

fn cross(a: Point, b: Point, c: Point) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

pub(super) fn validate(points: &[Point]) -> Result<(), String> {
    let n = points.len();
    if !(3..=MAX_POINTS).contains(&n) || points.iter().flatten().any(|v| !(-0.5..=0.5).contains(v))
    {
        return Err(INVALID.into());
    }
    let mut area = 0.;
    for i in 0..n {
        let (a, b, next) = (points[i], points[(i + 1) % n], points[(i + 2) % n]);
        area += cross([0., 0.], a, b);
        if a == b
            || (cross(a, b, next).abs() < 1e-12
                && (a[0] - b[0]) * (next[0] - b[0]) + (a[1] - b[1]) * (next[1] - b[1]) > 0.)
        {
            return Err(INVALID.into());
        }
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let (c, d) = (points[j], points[(j + 1) % n]);
            if (0..2).all(|k| a[k].min(b[k]) <= c[k].max(d[k]) && c[k].min(d[k]) <= a[k].max(b[k]))
                && cross(a, b, c) * cross(a, b, d) <= 0.
                && cross(c, d, a) * cross(c, d, b) <= 0.
            {
                return Err(INVALID.into());
            }
        }
    }
    if area.abs() < 1e-8 {
        return Err(INVALID.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outline(body: &str) -> Result<(Vec<Point>, f64, f64), String> {
        parse(&format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="50mm" viewBox="0 0 100 50">{body}</svg>"#
        ))
    }

    #[test]
    fn maps_units_group_transforms_and_svg_y_axis() {
        let (points, w, h) =
            outline(r#"<g transform="translate(4,5) scale(2)"><path d="M1 1 L11 1 L1 6 Z"/></g>"#)
                .unwrap();
        assert!((w - 20.).abs() < 0.001 && (h - 10.).abs() < 0.001);
        assert_eq!(points, [[-0.5, 0.5], [0.5, 0.5], [-0.5, -0.5]]);
    }

    #[test]
    fn flattens_curves_only_to_numbers() {
        let (points, w, h) = outline(r#"<circle cx="30" cy="20" r="10"/>"#).unwrap();
        assert!(points.len() >= 16);
        assert!((w - 20.).abs() < 0.001 && (h - 20.).abs() < 0.001);
    }

    #[test]
    fn rejects_open_compound_crossing_external_and_excessive_paths() {
        for body in [
            r#"<path d="M0 0 L10 0 L5 8"/>"#,
            r#"<path d="M0 0 L10 0 L5 8 Z M1 1 L2 1 L3 2 Z"/>"#,
            r#"<polygon points="0,0 10,10 0,10 20,0"/>"#,
            r#"<rect width="8" height="8"/><image href="file:///other.svg"/>"#,
            r#"<rect width="8" height="8"/><script/>"#,
        ] {
            assert!(outline(body).is_err(), "{body}");
        }
        assert!(validate(&vec![[0., 0.]; MAX_POINTS + 1]).is_err());
    }
}
