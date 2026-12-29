# Customizer baseline

Use this inventory to compare changes in the [Customizer plan](scad-customizer.md). The website source baseline is `12f36c1`. The desktop preview (`feature/rust-desktop`, HEAD `b5a3f77`) and [SCAD shared UI](https://github.com/MakerWorkbox/makerworkbox-scad/tree/0fd8db3f027e3fef7848f8cef189a5b8ee4b8409) (HEAD `0fd8db3`) are separate working checkouts. Their contents can differ from shipped builds.

**Stage 0 remains open.** The measurements below cover one design in an older local build. The fixture matrix records existing behavior to retest. It doesn't establish physical fit, contributor rights, or release readiness.

## Routes and fixtures

### Additional Customizer checks before rollout

Keep the following cases open until the native and browser hosts pass them. Use a copy of the original project for migration checks.

- In the bracket fixture, enter a width of 53 with the annotation `[24:2:96]`. Verify that manual entry, slider steps, save, and render follow the same contract. Test unit comments, boolean choices, and defaults between steps in third-party files.
- Render a file with an unknown variable, then a file with a missing font. Surface warnings beside the result. Compare text geometry across machines with different installed fonts and in a browser worker. Verify worker termination on a stalled render.
- Fail a design save during preview and verify that the error remains visible. Save successfully after a render failure and verify that the render diagnostic stays visible.
- Check pinned links with encoded spaces and Unicode. Reject encoded traversal. Cancel while a large dependency is downloading and verify that acquisition stops.
- Reconnect a checkout with changed line endings and explain the digest mismatch. Test recovering compatible settings in a separate copy after a source or engine change. Preserve the original lock.

### Website routes

The [dashboard](../../apps/dashboard/index.html) keeps frames mounted by URL. Test each direct URL, its hash, and switching away and back with unsaved changes. Use [generator tests](../../apps/generators/tests/) as the starting point.

| Hash | Direct entry or host | Fixture and expected behavior | Existing evidence to rerun |
| --- | --- | --- | --- |
| `#bins` | `/bins/` | 2 × 1 × 4 U, one compartment, back wall, normal lip, 1 U fill socket. Check the 36.3 × 11.3 mm socket and 25.71 mm shelf floor. | `geometry.test.js` |
| `#storehouse` | `/bins/storehouse.html` | Medium 93928, 39.85 × 54.75 mm rim. Heights are 49.25 mm for high and 46.25 mm for short. Large 93927 uses 94 mm. Treat these as design assumptions. | `storehouse.spec.js`, [profiles](../../apps/generators/src/storehouse.js) |
| `#gridclick` | `/gridclick/` | 84 × 84 mm PETG stack, 50 × 100 mm bed, two 1 × 2 segments. Compare preview, export and queue. Exercise alternate grids, `?engine=scad` and editor handoff separately. | `gridclick-reference.json`, `gridclick-full.spec.js` |
| `#cases` | `/bins/cases/` | 3 × 2 case, clips, window and stack options. Check 10 versus 8.4 mm clip centers, paused print, planned bins and linked case query. | `release.spec.js`, `cases.spec.js`, `interiors.spec.js` |
| `#enclosures` | `/bins/enclosures/` | Restore Pi Zero 2 W with 12 mm rise and right opening. Queue the lid. Reject assembly as a printable part. Check platter volume against both halves. | `enclosures.spec.js`, [board tests](../../tools/boards.test.mjs) |
| `#labels` | `/labels/` | Check flush inlays, checked rows, plate backup and repeated GF, HF and case handoffs through `makerworkbox.handoff` in session storage. | `labels.spec.js`, [handoff](../../apps/dashboard/handoff.js) |
| `#planner` | Dashboard dialog | At 375 × 812 px, edit a 168 mm plan, cancel reset, reset and undo. Retain a whole-cell plan for migration and check both HF front regions. | `mixed-planner.spec.js`, `planner.spec.js` |
| `#cad` | `/cad/`, embedded as `/cad/?embed=site` | Exercise same-origin ready, theme, actions, pending reply and queue messages. Keep the template draft separate and retain rugged-case attribution. | `cad.spec.js`, [frame bridge](../../apps/dashboard/cad.js) |
| `#kerfpath` | `/cut-optimizer/` | Open from Home, edit, switch tools, return and restore saved projects and blades. | `cut-editor.spec.js`, `dashboard.spec.js` |

### Preserve saved work

- [Website projects](../../apps/dashboard/projects.js) store name, date, favorite, layout and tool strings for the first five hashes above. Capture reads the frame query or the enclosure or baseplate serializer. Keep each string within the existing 5,000-character limit when testing old imports. Check `makerworkbox.projects.v1`, `makerworkbox.layout.v1`, presets, printers, theme, labels, plate, cuts and blades.
- The `makerworkbox/1` backup strips local queue IDs and counts. [Queue snapshots](../../apps/dashboard/queue-store.js) keep binary jobs in IndexedDB `makerworkbox-queues`, store `queues`. Check local project restore separately from portable backup restore. The SCAD web host uses its own `makerworkbox-scad` database for projects, files and libraries.
- The native suite preview reads `.mwb` versions 1–14. Preserve fixtures for labels (10), accessories (11), cases (12), interiors (13) and fitted nameplates (14). Inspect `desktop/src/project.rs` on the desktop branch. Keep standalone SCAD project folders separate from both suite formats.

## Provenance and packaging

The following entries summarize [website declarations](../../README.md#licenses-and-source), [generator notices](../../apps/generators/notices/NOTICE.txt) and [label notices](../../apps/labels/NOTICE). Reconcile these records with contributor history and actual distribution files before changing any license scope.

| Scope | Recorded origin and terms | Where to inspect |
| --- | --- | --- |
| Website and native preview | EEParker's original website contributions, AGPL-3.0-or-later. The native preview declares the same license in its Cargo manifest. | Dashboard, Worker, Cut Optimizer, Rust planner, build scripts, manifests and lockfiles. Check React, Lucide, Three.js and fflate notices separately. |
| Bins and HF | Ostat's Gridfinity Extended `94d5a3e`, GPL v3, includes Justin Lin's LGPL v3 routines. The [HF model](../../apps/generators/src/storehouse.scad) explicitly cites the upstream retention profile. | [Build](../../apps/generators/build.mjs) checks the cup blob and copies it and the generator source. Review the HF socket separately from the profile math. |
| Baseplates | GridFlock by Jonas Konrad `21163a5` (MIT option), Kenneth Hodson's Rebuilt `910e22d` (MIT), Ryan Colyer's Threads (CC0), modified stack and seat code. Manifold declares Apache-2.0. | [Renderer](../../apps/generators/gridclick/render.js) uses Rust and Manifold only when `original_grid` is true and the request isn't `scad`. Check the editor's GridFlock handoff and `gridclick/model.zip` even when the default preview uses Rust. |
| Rugged cases | smkent (bulbasaur0) `75d44f2`, CC BY-SA 4.0, with modifications to seals, lids, windows and stacking. Rebuilt `0b7bf6e` uses MIT. | Inspect [model adaptations](../../apps/generators/src/cases/case-model.js), libraries, illustration and printable metadata. |
| SBC | Edward A. Kisiel's Builder and Framework, GPL-3.0-or-later per [packager](../../apps/sbc/package.mjs). | The [host](../../apps/generators/src/enclosures/model.js) defines five boards and constructs a program. The packager copies SCAD, CFG, DXF and licenses, adds a second cooler path and records both revisions in `SOURCES.txt`. |
| Labels | Dave Finkelstein's planner and EEParker's changes, MIT. Cullen J Webb's model `bd451b6` with ndevenish and ostat, MIT. | Check the [runtime adaptation](../../apps/labels/app/engine/render.js), upstream license, icons, decoded fonts and generated `labels/licenses.txt`. |
| SCAD | [Editor and engine](https://github.com/MakerWorkbox/makerworkbox-scad/blob/0fd8db3f027e3fef7848f8cef189a5b8ee4b8409/docs/licences.md) declare AGPL-3.0-or-later. The sample collection declares CC0 and credits 30 OpenSCAD examples from `7372355` plus three original projects. | Review library and font notices, sample dependencies and [site edits to examples](../../tools/scad-examples.mjs). Keep the historical v0.1.2 notices available. |

The native preview embeds both bin sources in `desktop/src/bin.rs`, case files in `cases.rs`, Cullenect in `labels/render.rs` and a font ZIP in `labels/fonts.rs`. Its manifest links SCAD engine, MCP and shared UI crates. Inspect compiled resources independently of the website. Standalone SCAD's Tauri configuration uses `com.machinecreators.makerworkbox-scad`, `app/dist-desktop`, NSIS, AppImage, app and DMG targets, and a signed GitHub Releases updater. Keep its identity, keys, data and feed separate from the suite. Installer contents and rollback remain unverified here.

## Inspect a local website build

Run these commands from the website root with Python 3.12 or later. The optional audit uses the standard library. Its tests generate all fixtures locally. Save the JSON outside the scanned directory.

```powershell
python -B tools/customizer-inventory.test.py
python -B tools/customizer-inventory.py dist > customizer-inventory.json
```

Each row records a relative path array, byte count, SHA-256 and text hints. Each extra path element identifies a nested archive member. The scanner reads ZIP and 3MF members without extraction. It limits nesting to six archive levels, 50,000 files, 96 MiB per file and 512 MiB total including expanded members. Use trusted local outputs only. Inspect installers and other formats separately. Names also appear in notices, and transformed code can evade literal matching. Compare hashes with a reviewed allowlist and inspect generated scripts, source maps and binaries before signing off.

### Legacy comparison sample

The existing local `dist/bins/about.html` identified website `3d7ab6912c25913bafb078cf6ffbc598df78765f` and SCAD `2fffe2effbc8036243126f9c860b7f5d34aaa63f`. These are embedded links, without independent build attestation. Website revision `12f36c1` pins the same SCAD commit in `apps/cad/source` and the same Builder commit listed below in `apps/sbc/source`. The scan counted 410 files (33,897,733 bytes) and 231 additional archive members.

| Location | Files or members | SCAD files |
| --- | ---: | ---: |
| Loose files | 410 | 43 (33 editor, 9 bins, 1 labels) |
| `bins/enclosures/boards.zip` | 94 | 75 |
| `bins/sources/workshop.zip` | 105 | 30 |
| `gridclick/model.zip` | 23 | 19 |
| Two GridClick sample 3MF files | 9 | 0 |

The sample's board archive records Builder `f2d30c4cf1445dd433df64a7e227613c10fc5a6a` and Framework `64d1d48bb469f93eed2c2c59d5366614d7167796`. Three loose files matched the baseline source bytes.

| Sample path | SHA-256 |
| --- | --- |
| `bins/lib/bin.scad` | `fcfa9b16df5c4b11f25d2dc1fe02b5d5e020269f7c10bcea2d2b67f90f59e48b` |
| `bins/storehouse.scad` | `d5137ba274bd3840aa933f78fb67b42a5fa5241b523c63ef2f055fcb888a88e0` |
| `labels/engine/scad/Cullenect.scad` | `9fe38fea86b5e99457e637a155aacb168b581aa72502c1c81901ddd408a95c68` |

The sample site's 408-entry precache manifest included all three archives, both 3MFs and these three loose models. [Assembly](../../tools/assemble.mjs) calls [offline generation](../../tools/offline.mjs) after copying outputs. Also check the [source archive](../../apps/generators/tools/licenses.mjs), which includes vendor files, and the separate CAD manifest. Capture actual clean-install requests, old cache reuse and offline restarts before closing this gate.

### Local timing sample

Run `node tools/customizer-benchmark.mjs dist` against a trusted legacy build. The command executes that build's JavaScript. It loads the local engine and model once and repeats the same 2 × 1 × 4 U bin on the same engine. Repeated calls can hit caches.

On Windows with an AMD Ryzen 9 7900X3D and Node 24.19.0, initial imports, model read and engine setup took 21.8 ms. First render took 241.1 ms and reached in-memory 3MF in 286.9 ms excluding setup. Across ten warm runs, render time ranged from 6.8 to 8.3 ms and time through packaging ranged from 21.0 to 32.6 ms. Each mesh had 5,192 triangles. Each 3MF contained 58,660 bytes. Peak process RSS was 123,352 KiB.

Repeat on the target revision across the fixture matrix. Record ten independent cold starts per design, acquisition, browser download readiness, mesh volume, manifold and component checks, colors, orientation, slicer results and measured fit. The local timing sample covers none of the network or browser steps.
