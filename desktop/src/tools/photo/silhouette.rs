// Match the planner's click-to-select workflow. Sample the background near
// the border, then follow only the outside of the selected island.
use super::{Point, RgbImage};

fn foreground(image: &RgbImage, threshold: u8) -> Vec<u8> {
    let (w, h) = image.dimensions();
    let mut samples = [Vec::new(), Vec::new(), Vec::new()];
    for i in 0..100 {
        let u = 70 + 86 * i / 10;
        for (x, y) in [(u, 35), (u, 965), (35, u), (965, u)] {
            let pixel = image.get_pixel(x * w / 1000, y * h / 1000);
            for (values, c) in samples.iter_mut().zip(pixel.0) {
                values.push(c);
            }
        }
    }
    let background = samples.map(|mut s| i32::from(*s.select_nth_unstable(200).1));
    let limit = 3 * i32::from(threshold).pow(2);
    image
        .pixels()
        .map(|pixel| {
            let distance: i32 = pixel
                .0
                .into_iter()
                .zip(background)
                .map(|(a, b)| (i32::from(a) - b).pow(2))
                .sum();
            u8::from(distance > limit)
        })
        .collect()
}

const COMPLEX: &str = "The edge is too complex. Adjust the threshold or trace by hand.";

pub(super) fn trace(image: &RgbImage, [x, y]: Point, threshold: u8) -> Result<Vec<Point>, String> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let mut mask = foreground(image, threshold);
    let start = (x as usize).min(w - 1) + (y as usize).min(h - 1) * w;
    if mask[start] == 0 {
        return Err("Click a contrasting area of the tool or lower the threshold.".into());
    }
    // Refuse clipped silhouettes. This also gives the perimeter walk a
    // one-pixel border on every side, including at concave corners.
    let mut island = vec![start];
    mask[start] = 2;
    let mut top = start;
    let mut i = 0;
    while i < island.len() {
        let k = island[i];
        i += 1;
        top = top.min(k);
        if k % w == 0 || k % w == w - 1 || k < w || k >= w * (h - 1) {
            return Err("The outline reaches the edge. Increase the threshold or leave a margin around the tool.".into());
        }
        for neighbor in [k - 1, k + 1, k - w, k + w] {
            if mask[neighbor] == 1 {
                mask[neighbor] = 2;
                island.push(neighbor);
            }
        }
    }
    if island.len() < 100 {
        return Err("The selected area is too small. Click another point or trace by hand.".into());
    }
    let mut path = Vec::new();
    let mut pos = top;
    let mut dir = 0;
    loop {
        path.push([(pos % w) as f64, (pos / w) as f64]);
        pos = [pos + 1, pos + w, pos - 1, pos - w][dir];
        if pos == top {
            break;
        }
        if path.len() > 32000 {
            return Err(COMPLEX.into());
        }
        // Clockwise, keeping the island on the right at diagonal contacts.
        let right = [pos, pos - 1, pos - 1 - w, pos - w];
        dir = [(dir + 1) % 4, dir, (dir + 3) % 4]
            .into_iter()
            .find(|&d| mask[right[d]] == 2 && mask[right[(d + 3) % 4]] != 2)
            .ok_or(COMPLEX)?;
    }
    path.push(path[0]);
    for tolerance in [1., 2., 4.] {
        if let Some(points) = simplify(&path, tolerance) {
            return Ok(points);
        }
    }
    Err(COMPLEX.into())
}

// Iterative Douglas-Peucker with an early exit on noisy outlines.
fn simplify(path: &[Point], tolerance: f64) -> Option<Vec<Point>> {
    let mut out = Vec::new();
    let mut stack = vec![(0, path.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        let [x, y] = path[a];
        let (dx, dy) = (path[b][0] - x, path[b][1] - y);
        let mut best = tolerance * tolerance;
        let mut split = None;
        for (i, &[u, v]) in path.iter().enumerate().take(b).skip(a + 1) {
            let (u, v) = (u - x, v - y);
            let t = ((u * dx + v * dy) / (dx * dx + dy * dy).max(1.)).clamp(0., 1.);
            let distance = (u - t * dx).powi(2) + (v - t * dy).powi(2);
            if distance > best {
                best = distance;
                split = Some(i);
            }
        }
        if let Some(i) = split {
            stack.extend([(i, b), (a, i)]);
        } else {
            out.push(path[a]);
        }
        if out.len() + stack.len() > 180 {
            return None;
        }
    }
    (out.len() >= 3).then_some(out)
}
