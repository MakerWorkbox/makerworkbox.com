# Maker Workbox Desktop implementation plan

**Decision** — Build the complete desktop interface in Rust. Share controls and the 3D viewport with Maker Workbox SCAD. Use the [product requirements](makerworkbox-desktop-prd.md) as the release checklist. This plan describes proposed work. No prototype result is assumed.

## Compare the UI options

The suite at `713db6b` assembles persistent frames in [the dashboard](../../apps/dashboard/index.html). [Bins](../../apps/generators/src/viewer.js) and [Labels](../../apps/labels/app/src/components/ModelViewer.tsx) already share [navigation and canvas setup](../../apps/generators/src/viewport.js). SCAD has separate picking, sections, measurements, and editing tools. Preserve the shared behavior and merge these capabilities behind one scene API.

| Option | Advantage | Cost and decision |
| --- | --- | --- |
| Keep Tauri and the current web UI | Fastest path to existing forms, CodeMirror, and export parity | Maintains browser storage and frame coordination unless replaced. [System webviews](https://v2.tauri.app/reference/webview-versions/) vary by platform. Keep as a reference during migration. |
| Embed a native viewport alongside web forms | Can isolate rendering gains while retaining mature controls | Adds focus, scaling, clipping, overlay, screenshot, and lifetime coordination across two rendering surfaces. Avoid shipping this intermediate architecture. |
| Share Rust UI and rendering across native and WASM | One input model, scene, command history, and capture path. Native engines can pass mesh buffers directly to rendering. | Requires porting text editing, accessibility, layout, and browser integrations. Select this path and migrate by complete workflows. |

A Rust rewrite alone cannot make SCAD evaluation faster. Profile evaluation, tessellation, mesh transfer, GPU upload, and presentation independently. A form-heavy tool may gain little speed. Its benefit is reusing validation, undo, accessibility, and agent behavior across products. Track duplicated code and platform exceptions alongside timings.

Use [egui](https://github.com/emilk/egui) with eframe, following the kVARon engineering workspace pattern of shared native and WASM views, target-specific adapters, and one command dispatcher. Test [wgpu](https://wgpu.rs/) for depth-tested meshes and picking. kVARon's native renderer configuration alone provides no evidence of CAD performance. Compare a second backend if driver compatibility fails. Keep the Rust UI goal fixed.

### Evidence required before scaling up

1. Capture matching fixtures in the existing and Rust views. Use a simple bin, a multicolor label plate, and a complex case or SCAD assembly. Record mesh counts, model parameters, camera, viewport pixels, display scaling, GPU, driver, backend, and build revision.
2. Replay identical prerecorded meshes to isolate presentation. Then regenerate each design end to end. Run five cold starts and three 30-second orbit and selection traces per fixture in release builds. Record median startup, peak memory, p95 frame time, selection latency, and time to first correct mesh.
3. Start with proposed targets of 16.7 ms p95 for the bin, 33.3 ms for the assembly at 1920 × 1080, and 100 ms from selection to highlight on the reference PC. Freeze the fixture and machine before comparison. Investigate regressions over 10% against the reference. Report raw results and any missed target.
4. Compare stable part IDs, bounds within 0.01 mm, measured distances, material groups, and camera orientation. Check clipping, compass, perspective and orthographic views, mirrored transforms, high DPI, and graphics device recovery. Inspect images for visual errors separately from numeric checks.
5. Cap each platform smoke run at 10 minutes and one diagnostic retry. Preserve logs, traces, fixtures, and captures. Classify failures as product, harness, missing evidence, or access issues. Keep unaffected work moving. Never treat an unavailable GPU as a pass.

## Ownership and dependency direction

Create the following reusable crates in the **makerworkbox-scad** Cargo workspace. The suite consumes the same revision through [the CAD submodule](../../apps/cad/README.md). Develop upstream on a branch, test both consumers, then advance the pin to a reachable commit. Never edit the vendored checkout to add features.

| Proposed crate | Public responsibility | Keep out |
| --- | --- | --- |
| `workbox-ui` | egui theme, focus behavior, unit fields, validated numeric input, toolbar buttons, property rows, errors, and accessible labels | File access, SCAD evaluator, tool-specific defaults |
| `workbox-viewport` | Scene IDs, millimeter coordinates, Z-up camera, projection, fit, selection, picking, measurement, and section math | Window handles, filesystem, GPU objects |
| `workbox-viewport-gpu` | Mesh buffers, depth, material groups, outlines, picking resources, and capture for the same rendered frame | Generator settings and project history |
| `workbox-cad-ui` | Compose controls and viewport into compass, view modes, inspector, transform gizmos, and SCAD editing panels | Application identity, update policy, and suite routing |

The suite owns project commands, workbench composition, printer profiles, and queue policy. Both hosts depend on the reusable crates. The SCAD workspace must build without the suite. Use one egui version across dependencies. Start with modules inside these boundaries and extract additional crates only for a demonstrated consumer. Keep domain types independent of egui, serialize versioned data instead of widget state, and isolate native dependencies behind target configuration.

Use immutable mesh snapshots with stable part IDs and revision numbers. Reuse GPU buffers on camera changes. Keep large payloads out of JSON. Run expensive work off the UI thread, bound pending jobs, and discard stale completions. Preserve the last valid preview with a visible stale indicator after errors. Block export or capture as current until the requested revision is ready.

## Delivery sequence

### 0. Freeze behavior and establish builds

- Inventory routes, keyboard shortcuts, tool settings, file formats, and export options from [assembly](../../tools/assemble.mjs) and each workbench. Map each to a fixture and a Rust owner. Record gaps before removing any old path.
- Capture baseline projects, images, and exports. Include failures, Unicode filenames, and a project with external resources. Use sample data only.
- Build an isolated Rust workspace for the suite. Keep the existing site build and standalone SCAD release jobs operational. Add native tests and a WASM compile check to both workspaces.

**Exit** — A clean checkout can run the fixture suite. The baseline identifies the exact SCAD revision, engine, and dependencies.

### 1. Prove shared controls and rendering in two hosts

**Desktop shell.** Run `--smoke <new-folder> --workspaces --compare-frame` in the suite. Repeat with `--settings` and `--resize-scad` in separate folders. Check all eight entries, the active workspace, File actions, and theme icons at both window sizes. Use the wide window for the slider replay. Confirm that a 90 mm width produces a 93.2 mm outer width without cropping. Zoom or pan manually and check that edits preserve the camera until Home or Fit. In the SCAD checkout, run `cargo run --locked -p makerworkbox-scad-native -- --smoke <new-folder>` and compare the toolbar, inspector, and model with the suite SCAD view. Check window dragging, double-click maximize, restore, edge resizing and close cancellation with unsaved changes on each platform.

- Implement one accessible dimension field with draft, commit, cancel, and validation. Bind it to a SCAD control and a bin property. Exercise keyboard navigation, invalid input, undo, and scaling.
- Render the same indexed mesh in a standalone SCAD Rust view and the suite. Add orbit, pan, zoom, fit, projection, picking, measurement, and capture. Use the same crates in a WASM harness.
- Run the comparison above. Test a real edit that changes geometry while the camera stays fixed. Verify one shared dependency graph and no copied widget or shader sources.

**Exit** — Both hosts and the browser harness pass the shared input and viewport fixtures. Record backend issues before migrating more panels. D9 starts here.

### 2. Deliver the offline bin workflow

- Build native navigation, file dialogs, project history, preferences, and status reporting. Package local assets. Replace the bin form and worker orchestration with Rust controls and a cancellable engine adapter. Compare against [generator behavior](../../apps/generators/README.md).
- Define a versioned project manifest with relative asset names, typed tool settings, printer snapshot, queue metadata, and content digests. Stage complete writes beside the destination, validate, then replace atomically. Recover interrupted writes and retain the original on migration failure.
- Process GUI and MCP actions through one reducer. Carry project ID, expected revision, command ID, and typed arguments. Validate before mutation. Deduplicate retries. Commit one undo entry per gesture or transaction. Undo creates a new revision. Keep camera motion separate from design history.
- Connect an opt-in stdio helper to the running app through user-scoped local IPC. Bind the session to an explicit project grant. Validate paths through links and junctions. Reject arbitrary execution and unapproved overwrites. Revoke access on disconnect or project switch.
- Exercise create, inspect, edit, undo, render status, capture, save, reopen, and export. Return a job ID for deferred work. Tag results with revision and report conflicts. Capture the displayed viewport after presentation. Test disconnect during render and a manual edit during an agent request.

**Exit** — Pass the PRD's first workflow twice from clean state, once with MCP and once manually. Reopen the 3MF independently and compare dimensions, units, and part count. D1–D7 apply to this slice.

### 3. Migrate the SCAD workbench

- Reuse the engine, language services, and project logic. Port editing, diagnostics, completions, find and replace, indentation, undo, library resolution, local watch, and conflict handling. Exercise large documents, IME composition, clipboard, screen readers, and keyboard-only operation.
- Port inspection, sections, transform handles, selection, and modeling operations to the shared panels. Check source edits and viewport changes together. Embed the workbench in the suite and run it independently in SCAD.
- Keep the current editor available in existing products until parity passes. The new desktop suite must have no dependency on CodeMirror, React, a webview, or a running site.

**Exit** — Open, edit, inspect, save, and export the same fixture in both apps. Verify independent histories, application data, and update behavior. D4, D6, D8, D9.

### 4. Complete fabrication workflows

| Order | Deliverable | Evidence |
| --- | --- | --- |
| 4a | Printer settings, [layout](../../apps/dashboard/layout.js), HF bins, baseplates, and queue | Repack a drawer, change printer limits, and restore a multi-plate job after restart. |
| 4b | Cases, calibrated photos, mixed interiors, and board enclosures | Compare scale, pocket depths, clearances, component positions, and exported part bounds. |
| 4c | Labels and shared plate preview | Compare font metrics, overflow warnings, multicolor groups, and queued material slots. |
| 4d | Cut optimizer and remaining tools from inventory | Compare feasible cuts, kerf, quantities, waste, and saved settings. Explain equivalent alternative layouts. |

**4b Windows checkpoint.** Run the desktop binary with `--smoke <new-folder> --cases --compare-frame`. Compare `bin.png` and `next.png` at rest. Repeat with `--case-base` and with `--clear --compact --light` in separate folders. Open `bin.mwb` and check the saved options. Inspect `kit.zip` and compare the base bounds with 269 × 245.4 × 35.5 mm within 0.01 mm. For clear lids, check the translucent insert against the cut outline. Confirm that the printable lid omits the sheet. Open the lid 3MF as a project and verify the pause after layer 12 at 0.2 mm per layer. Repeat with `--cases --clear --case-queue` and inspect `plates.3mf`. The pause belongs only to the lid on plate 2. Exporting that plate alone must remap the pause to plate 1. Reopen the separate files and check the SVG and layer instructions. Verify printer-specific pause behavior with the selected machine profile before printing. Keep cross-platform and physical print checks open.

**Case interiors.** Add `--filled` to the clear case fixture. Compare the bin colors and positions in Cases, `--case-layout`, and `--case-layout --3d`. Check that two 3 × 3 bins and three 2 × 2 bins fill the 6 × 5 grid. Use `--case-queue` with the filled case and verify 13 instances across four plates, including the M3, M4, and M5 labels. Open the saved version 13 project. Lower the base to 3 U and check that both queue paths reject the 4 U bins. Restore 4 U, return to Layout, and confirm that the drawer and case can be edited independently.

**Case nameplates.** Run `--cases --nameplate --edit-plate` and check the fitted 168.2 × 12.3 × 2 mm insert in Labels. Apply it and reopen the version 14 project. Check the surface, centered text, and fastener icon. Resize the case to invalidate the fit, then undo and check the artwork. Run `--cases --nameplate --inspect-plate` for the standalone 3MF and `--cases --nameplate --filled --clear --case-queue` for the kit. Add `--compare-frame` to check consecutive frames at rest. Re-export both projects in OrcaSlicer. Verify that the insert retains extruders 1 and 2, that the kit has 3, 1, 5, and 4 instances on successive plates, and that only the lid pauses before the 2.6 mm layer. Check the purge margin on the multicolor plate.

**Case parts in SCAD.** In Cases, select a printable part under Inspect part. Choose Edit in SCAD and pick a parent folder. Verify that the new project opens at `main.scad` and that edits leave the original case intact. Check the discard prompt with an unsaved SCAD document. Cancel it and confirm the document stays open. Use Labels for fitted artwork. Run `--cases --clear --case-scad --compare-frame` and repeat with `--case-base` in another folder. Only the clear lid should report the panel and insertion pause. Change Width to 5 and Sheet_MM to 2. Check for a 196 × 196 mm panel and a pause after layer 14. Run `--cases --case-scad --inspect-plate --light --compact` for the text label. Check the first parameter group and compare the mesh against Cases.

Port each complete workflow to Rust with matching agent commands. Preserve existing Rust geometry where feasible. For browser parity, mount the shared WASM view per migrated tool, keeping browser storage and downloads in adapters.

[Web backup](../../apps/dashboard/projects.js) strips queue IDs and counts. [Queue storage](../../apps/dashboard/queue-store.js) keeps blobs in IndexedDB. Preview the import, validate versions and sizes, and report unavailable data. Offer a separate explicit web export with blobs for full transfer. Test legacy imports, complete transfers, missing assets, and malicious archive paths.

**Exit** — Every PRD scenario passes on fixture data. A second offline machine can open a portable project and reproduce the queue. D3, D4, D7, D9.

### 5. Qualify distribution

1. Run formatting, Clippy, locked native tests, WASM checks, interaction tests, graphics comparisons, and current web regression tests. Check that production desktop builds contain only Rust UI paths. Review dependencies, bundled licenses, source availability, and notices.
2. Install offline on a fresh Windows x64 profile. Trace process-tree DNS and connections with network available and blocked. Cover startup, every workbench, errors, idle, export, and shutdown. Exclude external client traffic only with process attribution.
3. Test upgrade with dirty files, interrupted saves, rollback to a compatible backup, uninstall, and side-by-side SCAD. Use separate identifiers, data roots, signing keys, and release feeds. Keep updater checks disabled by default.
4. Repeat on Linux x64 and macOS Intel and Apple silicon. Record pass, fail, or unverified per platform and requirement. Keep packages local until release authorization.

**Exit** — Attach fixture revisions, benchmark results, offline traces, screenshots, and install logs to the release record. Retire superseded UI code only after its replacement passes and dependent products have migrated.
