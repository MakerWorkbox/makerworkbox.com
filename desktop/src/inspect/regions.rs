//! Classify visible surfaces in the bin's own coordinates, independent of the camera.
use crate::bin::{Bin, Label, Lip, Wall};
use scad_engine::{Bounds, Mesh};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Dimensions,
    Interior,
    Shelf(Option<usize>),
    Base,
}

impl Target {
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Dimensions => "Dimensions",
            Self::Interior => "Interior",
            Self::Shelf(_) => "Label shelf",
            Self::Base => "Base and rim",
        }
    }
}

pub(super) struct Regions<'a> {
    bin: &'a Bin,
    bounds: Bounds,
    sockets: Vec<[f64; 3]>,
}

impl<'a> Regions<'a> {
    pub(super) fn new(bin: &'a Bin, mesh: &Mesh) -> Option<Self> {
        let bounds = mesh.bounds()?;
        let sockets = if bin.finish.label == Label::Snap {
            crate::labels::installed::slots(mesh, bin)
        } else {
            vec![]
        };
        Some(Self {
            bin,
            bounds,
            sockets,
        })
    }

    pub(super) fn at(&self, p: [f64; 3]) -> Target {
        let b = self.bin;
        if b.shape.is_some() {
            return Target::Dimensions;
        }
        let axis = b.finish.axis();
        let along = b.hf.map_or(f64::from(b.finish.units), |h| {
            f64::from(h.snap_tenths) / 10.
        });
        // Socket floors also identify installed label inserts, which are absent
        // from the bare export mesh. Preserve the sidebar's front-left order.
        if let Some(i) = self.sockets.iter().position(|c| {
            (p[axis] - c[axis]).abs() <= 21. * along - 2.
                && (p[1 - axis] - c[1 - axis]).abs() <= 6.5
                && (p[2] - c[2]).abs() < 3.
        }) {
            return Target::Shelf(Some(i));
        }

        let Bounds { min, max } = self.bounds;
        let inset = [0, 1].map(|i| (p[i] - min[i]).min(max[i] - p[i]));
        let edge = inset[0].min(inset[1]);
        let top = max[2] - p[2];
        let bottom = p[2] - min[2];
        if b.hf.is_none()
            && (bottom < 4.75 || (b.finish.lip != Lip::None && top < 4.4 && edge < 2.8))
        {
            return Target::Base;
        }
        if b.finish.label != Label::None && top < 11. && edge > 1. {
            let depth = match b.finish.wall() {
                Wall::Back => max[1] - p[1],
                Wall::Front => p[1] - min[1],
                Wall::Left => p[0] - min[0],
                Wall::Right => max[0] - p[0],
            };
            let reach = match b.finish.label {
                Label::Snap => 16.5,
                _ => {
                    b.hf.and_then(|h| h.tape_width)
                        .unwrap_or(f64::from(b.finish.tape))
                        + 5.
                }
            };
            if depth <= reach
                && (b.finish.label == Label::Adhesive
                    || self.sockets.is_empty()
                    || self
                        .sockets
                        .iter()
                        .any(|c| (p[axis] - c[axis]).abs() <= 21. * along))
            {
                return Target::Shelf(None);
            }
        }
        let wall = b.hf.map_or(1.9, |h| {
            h.wall + h.reinforcement + top * h.draft.to_radians().tan()
        });
        if edge <= wall || bottom < 0.1 {
            Target::Dimensions
        } else {
            Target::Interior
        }
    }

    pub(super) fn faces(&self, mesh: &Mesh, target: Target) -> Vec<u32> {
        mesh.triangles
            .iter()
            .enumerate()
            .filter_map(|(i, triangle)| {
                let [a, b, c] = mesh.corners(*triangle);
                let center = [0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3.);
                let region = self.at(center);
                (region == target
                    || matches!((target, region), (Target::Shelf(None), Target::Shelf(_))))
                .then_some(i as u32)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floor_divider_wall_lip_and_feet_use_model_space() {
        let bin = Bin {
            columns: 2,
            ..Bin::default()
        };
        let regions = Regions {
            bin: &bin,
            bounds: Bounds {
                min: [10., 20., 3.],
                max: [93.5, 145.5, 34.8],
            },
            sockets: vec![],
        };
        for (p, expected) in [
            ([25., 50., 10.], Target::Interior),
            ([51.75, 65., 27.], Target::Interior),
            ([10., 56., 16.], Target::Dimensions),
            ([11., 56., 34.], Target::Base),
            ([40., 40., 3.], Target::Base),
        ] {
            assert_eq!(regions.at(p), expected);
        }
    }

    #[test]
    fn generated_sockets_open_the_matching_label_slot() {
        let mut bin = Bin::web_preset();
        bin.columns = 2;
        bin.finish.per_slot = true;
        let geometry = bin
            .render(&mut scad_engine::Engine::default(), &|| false)
            .unwrap();
        let scad_engine::Geometry::Solid(mesh) = geometry.as_ref() else {
            panic!()
        };
        let regions = Regions::new(&bin, mesh).unwrap();
        assert_eq!(regions.sockets.len(), 2);
        for (i, &point) in regions.sockets.iter().enumerate() {
            let target = Target::Shelf(Some(i));
            assert_eq!(regions.at(point), target);
            assert!(!regions.faces(mesh, target).is_empty());
        }
    }
}
