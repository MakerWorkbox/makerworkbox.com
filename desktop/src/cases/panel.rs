use super::*;
use scad_engine::{Color, Mesh};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pause {
    pub layer: f64,
    pub after: u32,
}
impl Pause {
    pub fn trigger(self) -> f64 {
        // PausePrint runs before printing the layer whose top is at this Z.
        (f64::from(self.after + 1) * self.layer * 100_000.).round() / 100_000.
    }
}
impl Design {
    fn layers(&self, mm: f64) -> u32 {
        (mm / self.layer - 1e-8).ceil() as u32
    }
    fn seat_layers(&self) -> u32 {
        self.layers(if self.stack { 6.6 } else { 0.6 })
    }
    pub(super) fn seat(&self) -> f64 {
        f64::from(self.seat_layers()) * self.layer
    }
    pub(super) fn insertion(&self) -> Pause {
        Pause {
            layer: self.layer,
            after: self.seat_layers() + self.layers(self.sheet + 0.1),
        }
    }
    pub(crate) fn pause_for(&self, part: Part) -> Option<Pause> {
        (self.window && part == Part::Lid).then(|| self.insertion())
    }
    pub(crate) fn panel_svg(&self) -> String {
        let x = 42 * u16::from(self.width) - 14;
        let y = 42 * u16::from(self.depth) - 14;
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{x}mm" height="{y}mm" viewBox="0 0 {x} {y}"><rect width="{x}" height="{y}" rx="3" fill="none" stroke="black" stroke-width="0.01"/></svg>"#
        )
    }

    // The acrylic is a separate preview mesh. Joining it in SCAD inherits the
    // lid's opaque color and could accidentally make the insert printable.
    pub(super) fn sheet_mesh(
        &self,
        part: Part,
        angle: u8,
        [bottom, top, axis, tolerance]: [f64; 4],
    ) -> Mesh {
        let half_x = 21. * f64::from(self.width) - 7.;
        let half_y = 21. * f64::from(self.depth) - 7.;
        let mut z = self.seat() + self.sheet / 2.;
        let mut y = 0.;
        let mut tilt = 0.;
        if part == Part::Closed {
            z = bottom + top + tolerance - z;
        } else if part.assembly() {
            tilt = -f64::from(angle).to_radians();
            let (s, c) = tilt.sin_cos();
            y = axis + tolerance - axis * c - (top - z) * s;
            z = bottom - axis * s + (top - z) * c;
            if part == Part::Exploded {
                z += (f64::from(self.bottom) * 7.).max(40.);
            }
        }
        let (s, c) = tilt.sin_cos();
        let mut m = Mesh::default();
        for dz in [-self.sheet / 2., self.sheet / 2.] {
            for (k, (sx, sy)) in [(1., 1.), (-1., 1.), (-1., -1.), (1., -1.)]
                .into_iter()
                .enumerate()
            {
                for step in 0..=12 {
                    let a = (k as f64 + f64::from(step) / 12.) * std::f64::consts::FRAC_PI_2;
                    let x = sx * (half_x - 3.) + 3. * a.cos();
                    let dy = sy * (half_y - 3.) + 3. * a.sin();
                    m.vertices
                        .push([x, y + dy * c - dz * s, z + dy * s + dz * c]);
                }
            }
        }
        let n = m.vertices.len() as u32 / 2;
        for i in 0..n {
            let j = (i + 1) % n;
            m.triangles.extend([[i, j, j + n], [i, j + n, i + n]]);
            if i > 0 && j != 0 {
                m.triangles.extend([[0, j, i], [n, i + n, j + n]]);
            }
        }
        m.colors = vec![Color::from_components([0.23, 0.78, 0.89, 0.32]); m.triangles.len()];
        m
    }
}
