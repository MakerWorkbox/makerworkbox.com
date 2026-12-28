# 1 U label and socket prototype

Use `generate(PROFILE_ID, Size::Gridfinity { half_units: 2 })` for mechanical tests.
The profile ID is `makerworkbox.label-fit.1u.v1-prototype`. Other revisions,
fractional and larger widths, HF layouts, and cases return errors. The crate
has no host bindings. Keep automatic matching disabled until printed tests pass.

All three returned Manifold solids use millimetres, with the long axis along X
and the origin centered in XY. The blank label faces +Z. To model a receiver,
subtract the cutter with its base at the pocket floor and its top flush with
the host surface. For the supplied coupon, place the label at
`z = COUPON_FLOOR` (1 mm). For printing, separate the label and coupon and
put both bases at z = 0. The coupon has a rear push-out hole. The cutter leaves
removal access to the host designer.

## Mechanical evidence

The [Customizer plan](../../docs/plans/scad-customizer.md) specifies a nominal
36 × 11 mm envelope. The remaining reference measurements come from standalone
binary STL exports in a local desktop build. Their original generator revisions
are unknown. No reference mesh, model source, or third-party geometry code is
required by the generator.

| Fixture relative to the build output | SHA-256 |
|---|---|
| `labels-emboss-test/label.stl` | `a42f93d65bc61bdecbb1ed739a803283af87e2b3e2a3263c60c13d05f6a69363` |
| `verify-socket-negative-87e514cba5/accessory.stl` | `799abe173f0a7d99223acab281b10a07db3e46e8f33bdfdd7199cb8cf267cd0a` |
| `verify-socket-test-fit-3f558626ad/accessory.stl` | `ee5dfdaad541f30d52512ad8c1252b00f9601771270329d0dd528190a62b0167` |

For sections through the label, subtract (18, 5.5, 0) from the exported
coordinates. For the negative and gauge, subtract (18.15, 5.65, 0) and
(18.15, 5.65, 1), respectively. The socket opening defines the gauge center.

| Feature | Evidence in mm |
|---|---|
| Body | Label bounds confirm 36 × 11. The face starts at z = 0.8 and ends at 1.2. The test blank omits the raised artwork that reaches 1.4001. |
| Grooves | X sections at y = 0 show gaps centered at −12.13, 0, and 12.13. They measure 0.95 at z = 0.05 and 1.95 at z = 0.59. |
| Snap feet | The section at x = 4, y = 5.48 spans z = 0 to 0.2 and 0.8 to 1.2. The waist steps in 0.2 on the outer edges. |
| Rounded edges | The label boundary at y = 5.4 reaches x = 17.8. A 0.5 radius fits this section and the observed corner tangencies. Using the same radius on all pads and the pocket is a design assumption. |
| Receiver | Negative bounds measure 36.3 × 11.3 × 1.2. The gauge floor measures 1.0. At x = 4 the throat narrows from 11.3 to 10.9 between z = 0.2 and 0.6. |
| Clearances | The nominal side clearance is 0.15. Each rail projects 0.2, leaving 0.05 of overlap with the foot and 0.15 clearance at the waist. The foot touches the rail axially at rest. |
| Test fixture | A 40 × 15 stock outline, a 5 diameter push-out hole under the inner pad, and 48 segments per circle are prototype choices. |

## Run checks

Use the [desktop build environment](../README.md) and run these commands in
this directory. The initial native kernel build needs network access.

```powershell
cargo test --locked
cargo test --locked --offline
```

For optional cross-fit checks, set `LABEL_FIT_REFERENCES` to the directory
containing the fixture folders above. Verify the hashes before using the
exports. The test reads only the label and positive gauge.

```powershell
cargo test --locked --offline --test references -- --ignored --nocapture
```

The table shows solid intersection volumes in mm³. The lift moves the label
straight up 0.3 mm without flex. Tests allow less than 0.001 mm³ seated overlap
and require 0.60 to 0.61 mm³ lifted overlap for the reference pairs.

| Label | Receiver | Seated | Lifted |
|---|---|---:|---:|
| Legacy | Legacy | 0.000000 | 0.606476 |
| Legacy | Prototype | 0.000000 | 0.606478 |
| Prototype | Legacy | 0.000000 | 0.605981 |
| Prototype | Prototype | 0.000000 | 0.605983 |

These checks establish static clearance and interference at two positions.
They leave insertion, flex, holding force, removal, repeatability, print
orientation, and slicer behavior unverified. Print all four pairings and
record actual measurements before claiming compatibility. No fit corrections
are established. For each proposed change, record a failing example, target
result, and impact on both cross-fit directions. Give incompatible changes a
separate profile ID.
