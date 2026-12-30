# Maker Workbox review fixes

Use these checks when changing HF templates, queue material mapping, or the Cut Optimizer layout.

## Preserve the HF design

1. Open an older HF layout that stores a 1.6 mm wall and omits floor thickness. Resolve the original floor before applying defaults or individual edits. Keep any explicit floor value.
2. Change the wall to 0.8 mm, return to the planner, and reload. Verify that the floor remains 1.6 mm.
3. Open the bin in SCAD from the designer and the planner. Both paths must use the same construction marker and render the bin with its settings. Keep the solid-body option available for tool pockets.

## Preserve printable material assignments

1. Pack a flush label with a white body and white markings. Check for two distinct material indices and two matching extruder assignments.
2. Pack the same plate twice. Reuse the two slots across copies. The [3MF Core Specification](https://raw.githubusercontent.com/3MFConsortium/spec_core/master/3MF%20Core%20Specification.md) defines display color for rendering. Equal colors alone cannot establish that two source slots are interchangeable.

## Check the small-screen editor

1. Open Cut Optimizer in the dashboard at 375 × 667 CSS pixels. Keep the first part name fully visible above the navigation bar. Use a [Playwright intersection ratio](https://playwright.dev/docs/api/class-locatorassertions#locator-assertions-to-be-in-viewport) of 1.
2. Optimize a layout, select a part, and return to its input. Add a row at 390 pixels wide and check keyboard focus and horizontal fit.

## Verify desktop exports

1. Run the desktop and shared Rust checks with the pinned SCAD revision.
2. Run the queue fixture with the 256 × 256 mm single-material printer. Check five instances on the first plate and three on the second. Compare the active-page export with the first plate and validate the flattened preview mesh separately.
3. Confirm that the parts ZIP contains both copy counts. Keep the application's default printer independent of this fixture.
