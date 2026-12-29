//! Prototype for testing a single 1 U label and its receiver. Units are millimetres.
use manifold3d::{CrossSection, JoinType, Manifold};

pub const PROFILE_ID: &str = "makerworkbox.label-fit.1u.v1-prototype";
pub const COUPON_FLOOR: f64 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    Gridfinity { half_units: u16 },
    Hf,
    Case,
}

#[derive(Debug, PartialEq, Eq)]
pub enum FitError {
    UnsupportedProfile,
    UnsupportedSize,
    InvalidSolid(&'static str),
}

pub struct Parts {
    /// Blank label. The back is at z=0 and the face points towards +Z.
    pub label: Manifold,
    /// Subtract with z=0 at the pocket floor. All parts are centred in XY.
    pub cutter: Manifold,
    /// Print on z=0. Seat the label by translating it up by COUPON_FLOOR.
    pub coupon: Manifold,
}

// Keep one dimensional definition for both sides. See README.md for measurements.
struct Profile {
    width: f64,
    height: f64,
    depth: f64,
    radius: f64,
    foot_depth: f64,
    groove_depth: f64,
    groove_pitch: f64,
    foot_gap: f64,
    waist_gap: f64,
    waist_inset: f64,
    clearance: f64,
    rail_projection: f64,
    rail_depth: f64,
    eject_radius: f64,
}

const ONE_U: Profile = Profile {
    width: 36.0,
    height: 11.0,
    depth: 1.2,
    radius: 0.5,
    foot_depth: 0.2,
    groove_depth: 0.8,
    groove_pitch: 12.13,
    foot_gap: 0.95,
    waist_gap: 1.95,
    waist_inset: 0.2,
    clearance: 0.15,
    rail_projection: 0.2,
    rail_depth: 0.4,
    eject_radius: 2.5,
};

fn rounded(width: f64, height: f64, radius: f64) -> CrossSection {
    CrossSection::square(width - 2.0 * radius, height - 2.0 * radius, true).offset(
        radius,
        JoinType::Round,
        2.0,
        48,
    )
}

impl Profile {
    // Four independent pads transmit load to the continuous face. End pads
    // terminate at the perimeter instead of extending a full groove pitch.
    fn pads(&self, gap: f64, inset: f64, depth: f64) -> Manifold {
        let end = self.width / 2.0 - inset;
        let p = self.groove_pitch;
        let half = gap / 2.0;
        let spans = [
            (-end, -p - half),
            (-p + half, -half),
            (half, p - half),
            (p + half, end),
        ];
        let mut pads = CrossSection::empty();
        for (left, right) in spans {
            let pad = rounded(right - left, self.height - 2.0 * inset, self.radius);
            pads = pads.union(&pad.translate((left + right) / 2.0, 0.0));
        }
        pads.extrude(depth)
    }

    fn label(&self) -> Manifold {
        let face = rounded(self.width, self.height, self.radius)
            .extrude(self.depth - self.groove_depth)
            .translate(0.0, 0.0, self.groove_depth);
        let waist = self
            .pads(
                self.waist_gap,
                self.waist_inset,
                self.groove_depth - self.foot_depth,
            )
            .translate(0.0, 0.0, self.foot_depth);
        let feet = self.pads(self.foot_gap, 0.0, self.foot_depth);
        face.union(&waist).union(&feet)
    }

    fn cutter(&self) -> Manifold {
        let w = self.width + 2.0 * self.clearance;
        let h = self.height + 2.0 * self.clearance;
        let mut cavity = rounded(w, h, self.radius).extrude(self.depth);
        // Removing each long strip from the negative leaves a continuous
        // rail in the host. The rail catches the feet below the waist.
        for sign in [-1.0, 1.0] {
            let strip = Manifold::cube(w + 2.0, self.rail_projection * 2.0, self.rail_depth, true)
                .translate(0.0, sign * h / 2.0, self.foot_depth + self.rail_depth / 2.0);
            cavity = cavity.difference(&strip);
        }
        cavity
    }

    fn coupon(&self, cutter: &Manifold) -> Manifold {
        let thickness = COUPON_FLOOR + self.depth;
        let stock = Manifold::cube(self.width + 4.0, self.height + 4.0, thickness, true).translate(
            0.0,
            0.0,
            thickness / 2.0,
        );
        // Press against a pad, away from the thin face over a groove.
        let eject = CrossSection::circle(self.eject_radius, 48)
            .extrude(thickness)
            .translate(self.groove_pitch / 2.0, 0.0, 0.0);
        stock
            .difference(&cutter.translate(0.0, 0.0, COUPON_FLOOR))
            .difference(&eject)
    }
}

/// Generate a test pair only for an explicit profile and matching size.
/// No revision fallback or scaling is supported.
pub fn generate(profile_id: &str, size: Size) -> Result<Parts, FitError> {
    if profile_id != PROFILE_ID {
        return Err(FitError::UnsupportedProfile);
    }
    if !matches!(size, Size::Gridfinity { half_units: 2 }) {
        return Err(FitError::UnsupportedSize);
    }
    let label = ONE_U.label();
    let cutter = ONE_U.cutter();
    let coupon = ONE_U.coupon(&cutter);
    for (name, part) in [("label", &label), ("cutter", &cutter), ("coupon", &coupon)] {
        if part.status().is_err() || part.is_empty() || part.decompose().len() != 1 {
            return Err(FitError::InvalidSolid(name));
        }
    }
    Ok(Parts {
        label,
        cutter,
        coupon,
    })
}
