//! Preview-only drawer and case context. The layout dimensions describe the
//! inside of the tray. The low rim and grip illustrate clearance, not tooling.
use super::*;
use scad_engine::Color;

const RIM: Color = Color(0x435566ff);
const FLOOR: Color = Color(0x526473ff);
const CELL: Color = Color(0x8193a1ff);
const HALF: Color = Color(0x619c9aff);
const WALL: f64 = 3.;

impl Layout {
    pub fn render_context(
        &self,
        engine: &mut Engine,
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Result<Arc<Geometry>, String> {
        if cancel() {
            return Err("Canceled".into());
        }
        let mut result = self.render(engine, cancel)?;
        let Geometry::Solid(scene) = Arc::make_mut(&mut result) else {
            return Err("Expected a solid layout.".into());
        };
        let [w, d] = self.area();
        let regions = self.regions();
        let main_depth = if self.case.is_some() {
            regions[0].size()[1]
        } else {
            d
        };
        // Cut the sides down so even short bins remain visible from the front.
        let height = self
            .case
            .map_or(f64::from(self.height) * 7., |c| c.preset().height);
        let rim = (height * 0.35).min(20.);
        let mut tray = Tray {
            scene,
            width: w,
            depth: d,
        };
        tray.block([0., 0., w, main_depth], [-3., -0.6], FLOOR);
        tray.block([-WALL, -WALL, w + 2. * WALL, WALL], [-3., rim], RIM);
        for x in [-WALL, w] {
            tray.block([x, 0., WALL, d], [-3., rim], RIM);
        }
        if regions.len() == 1 {
            tray.block([-WALL, d, w + 2. * WALL, WALL], [-3., rim], RIM);
        } else {
            let wing = regions[1].size()[0];
            let reach = d - main_depth;
            let gap = w - 2. * wing;
            for x in [0., w - wing] {
                tray.block([x, main_depth, wing, reach], [-3., -0.6], FLOOR);
                tray.block([x - WALL, d, wing + 2. * WALL, WALL], [-3., rim], RIM);
            }
            tray.block([wing, main_depth, gap, WALL], [-3., rim], RIM);
            for x in [wing, w - wing - WALL] {
                tray.block([x, main_depth + WALL, WALL, reach - WALL], [-3., rim], RIM);
            }
            // Keep the space between the rotated front sections open under the handle.
            tray.block([wing + WALL, d - 13., gap - 2. * WALL, 16.], [0., 9.], RIM);
        }
        for region in regions {
            let [north, east, south, west] = self.half_edges;
            let spans = |axis: usize, before: bool, after: bool| {
                before
                    .then_some(21.)
                    .into_iter()
                    .chain(std::iter::repeat_n(
                        region.pitch[axis],
                        usize::from(region.cells[axis]),
                    ))
                    .chain(after.then_some(21.))
            };
            let mut y = region.origin[1] - if north { 21. } else { 0. };
            for h in spans(1, north, south) {
                if cancel() {
                    return Err("Canceled".into());
                }
                let mut x = region.origin[0] - if west { 21. } else { 0. };
                for width in spans(0, west, east) {
                    let color = if width == 21. || h == 21. { HALF } else { CELL };
                    tray.block([x + 0.6, y + 0.6, width - 1.2, h - 1.2], [-0.6, 0.], color);
                    x += width;
                }
                y += h;
            }
        }
        if tray.scene.triangles.len() > 4_000_000 {
            return Err("Too many triangles to preview this layout.".into());
        }
        Ok(result)
    }
}

struct Tray<'a> {
    scene: &'a mut Mesh,
    width: f64,
    depth: f64,
}
impl Tray<'_> {
    // Planner coordinates start at the back left. The mesh is centered, with +Y toward the back.
    fn block(&mut self, [x, y, w, d]: [f64; 4], z: [f64; 2], color: Color) {
        let left = x - self.width / 2.;
        let back = self.depth / 2. - y;
        let base = self.scene.vertices.len() as u32;
        for h in z {
            self.scene.vertices.extend([
                [left, back - d, h],
                [left + w, back - d, h],
                [left + w, back, h],
                [left, back, h],
            ]);
        }
        for [a, b, c, d] in [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ] {
            self.scene.triangles.extend([
                [base + a, base + b, base + c],
                [base + a, base + c, base + d],
            ]);
            self.scene.colors.extend([color; 2]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preview(plan: &Layout) -> Mesh {
        let g = plan
            .render_context(&mut Engine::default(), &|| false)
            .unwrap();
        let Geometry::Solid(mesh) = g.as_ref() else {
            panic!()
        };
        assert_eq!(mesh.colors.len(), mesh.triangles.len());
        mesh.clone()
    }

    #[test]
    fn empty_drawer_includes_reserved_cells_and_unused_space() {
        let plan = Layout {
            width: 152.,
            depth: 126.,
            half_edges: [true, false, true, true],
            ..Default::default()
        };
        let mesh = preview(&plan);
        assert_eq!(mesh.bounds().unwrap().size()[..2], [158., 132.]);
        assert_eq!(mesh.colors.iter().filter(|&&c| c == CELL).count(), 6 * 12);
        assert_eq!(mesh.colors.iter().filter(|&&c| c == HALF).count(), 10 * 12);
        assert!(
            plan.render_context(&mut Engine::default(), &|| true)
                .is_err()
        );
    }

    #[test]
    fn hf_has_two_rotated_wings_and_open_grip() {
        for case in [Case::Large, Case::Medium, Case::Legacy] {
            let plan = Layout::for_case(case);
            let mesh = preview(&plan);
            let [w, d] = plan.area();
            assert_eq!(mesh.colors.iter().filter(|&&c| c == CELL).count(), 48 * 12);
            let center = [0., -d / 2. + case.preset().pitch_x];
            assert!(!mesh.vertices.as_chunks::<8>().0.iter().any(|b| {
                (b[0][0]..b[2][0]).contains(&center[0]) && (b[0][1]..b[2][1]).contains(&center[1])
            }));
            let bounds = mesh.bounds().unwrap();
            assert!((bounds.size()[0] - w - 6.).abs() < 1e-6);
            assert!((bounds.size()[1] - d - 6.).abs() < 1e-6);
        }
    }

    #[test]
    fn context_preserves_bin_coordinates_and_print_jobs() {
        let mut plan = Layout::hf_example();
        plan.tiles
            .retain(|t| t.section == Section::Left && t.x == 0);
        let bins = plan.render(&mut Engine::default(), &|| false).unwrap();
        let Geometry::Solid(bins) = bins.as_ref() else {
            panic!()
        };
        let mesh = preview(&plan);
        let tile = scad_engine::Bounds::of(mesh.vertices.iter().copied().take(bins.vertices.len()))
            .unwrap();
        let expected = bins.bounds().unwrap();
        assert_eq!(tile.min, expected.min);
        assert_eq!(tile.max, expected.max);
        assert!(mesh.colors.starts_with(&bins.colors));
        assert_eq!(plan.jobs(&[]).unwrap().len(), 1);
    }
}
