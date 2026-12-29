---
name: makerworkbox-verify
description: Verify Maker Workbox Desktop against its web and standalone SCAD references, inspect real GPU captures and fabrication exports, and audit PRD acceptance or release readiness. Use for evidence of product behavior beyond unit tests.
---

# Verify Maker Workbox Desktop

Start with the changed action or release requirement. Read `docs/plans/makerworkbox-desktop-prd.md`, `makerworkbox-desktop-implementation.md`, and, for SCAD, `scad-control-parity.md` in that directory. Keep the original acceptance criteria even when the preview implements only part of a workflow.

## Capture a real fixture

Build the current debug binary with the testing skill or `cargo build --locked` from `desktop` after setting up the native toolchain. The helper uses the local default Cargo target directory. Run from the suite root with Python 3.11+, PowerShell 7.2+, and a graphical session. Resolve the script relative to this skill for personal installations.

```powershell
$verify = '.agents/skills/makerworkbox-verify/scripts/verify.py'
python $verify labels
python $verify emboss --compact
python $verify plates --compact --light
python $verify socket-test-fit --compact
python $verify vertical-socket-test-fit --light
python $verify socket-negative
python $verify vertical-socket-negative
python $verify label-spacer --compact
python $verify grid --compact --light
python $verify queue
python $verify section
```

Run one relevant fixture at a time. Each launch uses a fresh path in `desktop/target`. The app creates the directory. The sibling log identifies the suite revision, working tree, SCAD pin checkout, binary hash, and flags. Keep the console output with the log. Confirm build provenance separately if the worktree is dirty. Use synthetic data.

For an accessory round trip, append `--orca "C:\Program Files\OrcaSlicer\orca-slicer.exe"` if that local installation is available. The optional check re-exports the fixture without printing. It applies both component and build transforms before checking dimensions, bed height and triangle count. Inspect `orca.log` and `orca/checked.3mf` in the fixture folder if it fails. The CLI has a 30-second timeout.

| Fixture | Automated evidence | Inspect separately |
| --- | --- | --- |
| `bins`, `hf` | Existing project and independent 3MF checks in `desktop/verify-bin.ps1` | Camera, accurate measurements, label fit |
| `queue` | Eight-bin fixture, mesh, plate transforms and parts ZIP through both existing PowerShell verifiers | Reopen in a slicer, inspect plate order and material settings. Pass local re-exports to `desktop/verify-plates.ps1 -Folder <folder> -RoundTrip <paths>`. |
| `labels`, `grid` | Saved M3 label, mesh indices and bounds, face-down inlay height, palette and extruder metadata | Text, symbol, dialog focus, overrides and undo. The grid fixture includes an unsaved draft. |
| `emboss` | Saved flush design, temporary embossed surface, one material and matching STL and 3MF triangle coordinates | Check the raised details and 1.4 mm thickness. |
| `plates` | Three copies across two plates, 6.5 mm spacing and material assignments | Confirm plate 2 shows one copy. Check Previous, Next and the disabled end states. |
| `socket-test-fit`, `socket-negative`, `vertical-socket-test-fit`, `vertical-socket-negative`, `label-spacer` | Version 11 settings, expected 1 U dimensions, matching STL and 3MF triangles, paired mesh edges and bed height | Change the width and shim thickness. Confirm undo, redo and reopening. Open a saved file in a slicer and compare the size after re-export. Physical fit requires a printed sample. |
| `cuts`, `linear` | Saved job and plan agreement, part quantities, stock bounds, overlap and kerf | Feasible cut order, waste, grain and blade settings |
| `layout`, `baseplates` | Screenshot and project readability, plus HF case tiles for layout | Drawer measurements, segment boundaries and queue handoff |
| `scad`, `section`, `parts`, `files`, `check` | Screenshot and the app's fixture readiness checks | Control-by-control comparison, geometry, camera and editing behavior |

For other fixtures, trace the flags and readiness conditions in `desktop/src/main.rs`. SCAD captures use `bin.png` even when no bin project is written. Keep smoke and MCP launches separate. The helper limits the app to 45 seconds and each PowerShell verifier to 120 seconds. Follow the implementation plan's 10-minute platform smoke budget and single diagnostic retry. Preserve failed artifacts. Distinguish a product defect, harness defect, missing evidence, and access blocker.

## Compare behavior

1. Open the PNG. Compare light and dark mode, compact and wide windows, and display scaling with the same project in the reference host. Look for clipped labels, missing glyphs, overlap, unexpected focus, grouping, and disabled states. A valid image header alone proves none of these.
2. For SCAD, compare standalone desktop, standalone web, embedded web, and the suite. Record each control's placement, shortcut, state, effect, and recovery after cancel, undo, and restart. Keep a row open if a host is unavailable.
3. Replay orbit, pan, eased zoom around the pointer, Home, Reverse, Ground grid, View options, picking, and measurement in the affected tools. Check orientation, clipping, part identity, and dimensions within 0.01 mm. Verify the result after a real geometry change. Separate camera motion from reevaluation.
4. Independently reopen saved projects and exports. Check material slots, units, counts, transforms, clearances, and printer limits. For MCP, compare the same edit and undo with manual input, then test stale requests, disconnect, and capture scope.

## Report acceptance

For each claim, record the requirement, platform, fixture, revisions, expected result, observed result, evidence path, and status. Use **passed**, **failed**, or **unverified**. Explain the smallest missing check. Keep raw logs local and redact personal paths before sharing.

For release work, cover every D1–D9 scenario and the platform matrix in the PRD. Include fresh-profile offline use, network traces with connectivity available and blocked, second-machine portability, interrupted saves, independent app upgrades and rollback, and installed builds. Follow the plan's release performance protocol with fixed hardware, five cold starts, and three 30-second traces. Keep untested platforms open. Local verification does not authorize publishing, deploying, or changing update feeds.
