# Maker Workbox app structure and generator plan

Proposed plan for Maker Workbox. No release or license change is implied.

## Product decision

Use four primary workspaces. Choose the workspace by the task someone wants to complete. Choose the rendering engine separately.

| App selector | Primary task | What opens |
| --- | --- | --- |
| SCAD Editor | Write or modify source | Existing editor and project browser |
| Customizer | Configure and print a model | Model gallery, recent designs, open URL or local folder |
| Planner | Arrange bins in a physical space | HF case templates and Gridfinity baseplate or drawer layouts |
| Labels | Design and batch-print labels | Visual library, logo picker, text layout, and plate preview |

Keep Cut optimizer reachable from Home and preserve its existing deep link. Keep printer, project, queue, theme, and About outside the app list. Use one registry for desktop and mobile. Keep model shortcuts on Home and in Customizer. Opening a model must never add a global tab.

On desktop, group file and project actions in **File**. Put **Home**, **Print queue**, and **Cut optimizer** in a separate row below the four workspaces in the suite's workspace picker. The standalone editor shows its name without a dropdown. Omit the separate save icon, source badge, utility dropdown, and filename from the visible title bar. Keep the filename in the operating system's window title and show an indicator for unsaved changes.

Use Home to choose a workspace or check the active project. Use the Customizer gallery to open models. Keep panel toggles together and reserve the viewport for model information, inspection, and geometry tools. Group project printer selection, export formats, and queue actions on the right side of model toolbars. Add parts from the tool that shows the design. Manage queued parts and plates in Print queue.

**Why Labels stands alone.** A custom image field can display an icon in a parameter form. It cannot by itself handle a searchable visual library, artwork placement, typography, row overrides, and plate selection. Keep that work in Labels. Reuse its visual picker and single-label preview in a compact **Make matching label** panel in Customizer and Planner. Offer **Open in Labels** for advanced editing with a return target. Both surfaces edit the same record and use the same renderer.

### One Customizer, several control types

| Model | Controls | Geometry |
| --- | --- | --- |
| HF bins | Generated from a deliberately authored parameter list | Referenced Maker Workbox SCAD source |
| Gridfinity bins | Dedicated footprint and feature controls inside Customizer | First-party geometry |
| Baseplates | Existing split, stack, and multi-plate controls inside Customizer | Keep the redesigned Rust generator |
| Rugged case and SBC case | Guided bindings with access to all editable parameters | Referenced SCAD documents |
| Other SCAD models | Automatic controls from the entry file | User-selected source |

Use a single viewport, toolbar, history, export flow, and model switcher. A model can supply a dedicated control panel without owning its own page. Prefer automatic controls, then a small guided view, then a dedicated panel only when the interaction requires it. Native designs need no synthetic SCAD parameter list. A user can still open Gridfinity Extended as a separate external document.

Preserve `#bins`, `#storehouse`, `#gridclick`, `#cases`, and `#enclosures` as aliases to their exact Customizer models. Keep `#cad`, `#planner`, `#labels`, and `#kerfpath` working. Preserve each draft, camera, and return target independently. Test old direct paths, project links, and embedded frame messages before changing navigation.

## Technology decision and Rust migration

Build the suite and standalone SCAD application in Rust. Use [SolidCraft's documented stack](https://docs.solidcraft.io/introduction.html) as the technical reference. Keep Maker Workbox's own information architecture, visual language, shortcuts, and accessibility requirements. Evaluate the migration by working features and output parity.

| Layer | Implementation target |
| --- | --- |
| Interactive UI | Share Rust egui widgets, editor controls, theme, workspace registry, and application shell across hosts. Use eframe for window and event integration. |
| Graphics | Render the CAD scene and UI with wgpu. Keep geometry, picking, camera motion, compass, and grid behavior in the shared Rust viewport. Test native GPU backends and WebGPU. Prove a WebGL2 fallback on supported browsers before depending on it. |
| Application | Implement commands, validation, history, job scheduling, persistence schemas, migration, and exports in Rust. Route UI, CLI, and MCP actions through the same commands. Keep engine crates independent of egui and window handles. |
| Native hosts | Build separate Rust executables for the suite and SCAD. Share crates and release them independently. Keep app IDs, preferences, files, signing keys, and update feeds separate. Replace Tauri and React in standalone SCAD after parity. |
| Web and mobile web | Compile the shared Rust application to WebAssembly. Isolate browser startup, storage, file permissions, workers, and offline installation in platform adapters. Limit any necessary JavaScript to host bindings. Remove duplicate TypeScript application logic as each workflow passes. |

The native spike already uses egui, eframe, and wgpu. Start with its shared SCAD and CAD crates. Separate native dialogs, filesystem access, process execution, and threads from portable code before enabling the browser target. Keep rendering and file acquisition off the UI thread. Test cancellation and stale-result rejection on each host.

### Rust acceptance gates

1. **Inventory at stage 0.** Map each existing control, shortcut, file format, command, and platform integration to its Rust owner and parity test. Record non-Rust runtime dependencies, including the C++ kernel behind manifold3d. Track application code, third-party libraries, and platform bindings separately.
2. **Prove portability at stage 1.** Run the same original SCAD fixture on native and browser builds. Edit a parameter, orbit, ease zoom, save, reopen, and export. Compare effective values, dimensions, topology, and warnings. Measure startup, frame time, memory, and input latency against the baseline. Exercise browser fallback and loss of GPU access.
3. **Share the UI at stage 2.** Run the four-workspace suite and standalone editor from the same Rust controls. Verify editor tooling, file actions, undo, redo, view style, base grid, reverse, home, settings, and system, dark, and light themes. Test keyboard focus, screen-reader names, touch, high DPI, and layouts from 375 px through desktop. Compare consecutive rendered frames at rest and during camera motion.
4. **Migrate by workflow at stages 3 and 4.** Use the same Rust model and command tests for desktop, browser, and automation. Require project round trips, preview and export equivalence, offline behavior, and recovery after cancellation before changing a default. Keep the previous implementation available for comparison.
5. **Retire legacy code at stages 5 and 6.** Check dependency graphs and shipped files for remaining React, Tauri, and JavaScript application paths. Replace non-Rust computational kernels only after benchmark, manifold, tolerance, and slicer comparisons pass. Record any remaining foreign dependencies explicitly. A Rust UI alone cannot satisfy the full Rust implementation gate. Retain a tested rollback build and preserve existing user data.

## Boundaries

1. **First-party geometry** for Gridfinity bins, Baseplates, and Labels works from a cold offline install without fetching a model or launching the SCAD editor. HF bins use our own separately referenced SCAD source and need a local copy for offline use. Planner can always edit saved layouts offline and indicates when an uncached generator is needed for output.
2. **The host** owns navigation, history, printer profiles, camera, progress, validation, project storage, and export. Model adapters expose fields, validation, preview, printable parts, and supported actions. Only trusted application code can supply UI components. A referenced model cannot load a remote plugin.
3. **The SCAD adapter** opens a document as input to a general-purpose engine. The entry file defines the parameter list. No required manifest, generated model ZIP, copied board database, inline SCAD wrapper, build-time download, or application-side source patch.
4. **Model authors** own source, dependencies, modeling decisions, and any alternative parameterized entry files. An enhanced rugged case can live in a separately maintained source repository with its own notices and history. Referencing that repository does not remove its distribution obligations.
5. **The engine** has its own version and license. Separate model loading from engine selection. A bundled AGPL engine or editor still needs review even if every model is external.

### What changes in this checkout

| Current integration | Target |
| --- | --- |
| [Generator build](../../apps/generators/build.mjs) and [SCAD worker](../../apps/generators/src/worker.js) | Remove the Gridfinity Extended dependency and all model-copy steps after native parity. Keep application workers and reusable geometry utilities. |
| [Baseplate renderer](../../apps/generators/gridclick/render.js) | Keep Rust and Manifold. Inventory all routes that bypass the fast path, including alternate grids and explicit SCAD mode. Replace needed capabilities independently or open a named external reference. |
| [Label rendering](../../apps/labels/app/engine/render.js) and [notices](../../apps/labels/NOTICE) | Retain visual workflows and replace the model with an independently implemented compatible label and socket pair. Preserve data compatibility and all notices for retained assets. |
| [Case model](../../apps/generators/src/cases/case-model.js) | Move model-specific modifications into parameterized external source. Keep assembly navigation, planner, and queue integrations as host capabilities. |
| [Enclosure model](../../apps/generators/src/enclosures/model.js) and [board packaging](../../apps/sbc/package.mjs) | Replace the fixed board list, generated wrapper, and boards archive with referenced source and its pinned framework. |
| [Assembly](../../tools/assemble.mjs), [source distribution](../../apps/generators/tools/licenses.mjs), [offline build](../../tools/offline.mjs) | Inspect the final contents of all outputs, including nested archives, editor samples, caches, and source downloads. Remove external generator content from new distributions without dropping required notices or corresponding source for remaining code. |

## Planner and bin design

### Start with the physical base

Replace the whole-cell assumption in [layout](../../apps/dashboard/layout.js) with a versioned base definition. Store the system, profile revision, available regions, transforms, keep-outs, dimensions, and supported bin interfaces. Keep drawing, hit testing, auto-arrangement, collision checks, preview, CSV, and export on the same coordinates.

- **HF.** Start with the actual molded case floor for the selected SKU and revision. Model the medium 10 × 4 field and two outside-aligned 2 × 2 front sections rotated 90 degrees. Verify section origins, dividers, and unusable spaces against a physical case. Give the large 93927 its own measured layout. Never infer front sections just because the grid is 10 × 4. Distinguish a factory floor from a printable plate. Do not generate an extra baseplate for a factory case.
- **Gridfinity.** Start from an existing plate design or drawer dimensions. Store positions and spans as integer half-cell ticks. One tick is 21 mm, two ticks are 42 mm. Convert old whole-cell coordinates by doubling them exactly once. Keep vertical height units separate. A 1.5 U span occupies three ticks. Validate actual mating feet and plate sockets independently of the visual snap grid. A partial edge, solid filler, or standard full-cell socket does not automatically support a half-size foot.
- **Placement.** Draw or drag a bin, resize by touch or keyboard, rotate, and edit it in Customizer. Lock the selected base profile and available envelope during handoff. Apply changes atomically after checking fit. Cancel preserves the original. Keep global defaults, individual overrides, tool pockets, reset, undo, and return-to-case working.
- **Output.** Let users select bins, matching labels, and an optional printable Gridfinity baseplate separately. Show incompatible placements before queueing. Verify a mixed layout with adjacent half-size and full-size bins, an unsupported half-offset, both HF front regions, and an old saved plan.

### HF bins through SCAD parameters

The current [HF source](../../apps/generators/src/storehouse.scad) exposes internal values such as shelf centers. The [JavaScript helper](../../apps/generators/src/storehouse.js) computes the actual fit. Moving only the SCAD file would leave users editing implementation details.

1. Move the original profile and sizing logic into a separately versioned Maker Workbox SCAD entry. Expose grouped controls for case revision, cell counts, walls, dividers, scoops, shelf, and label fit. Compute offsets and derived dimensions internally. Hide intermediate values. Keep fit checks in the model so opening the same source in SCAD produces the same result.
2. Keep new medium as default and flag old medium. Preserve three walls by default, optional two walls, outer rim, flat base, and lid clearance. Represent the case profile by stable ID shared with Planner. Validate against one-cell, two-wide, and full-row fixtures. Record the existing dimensions as hypotheses until physical fit is confirmed.
3. Compare generic controls with the current workflow. Add a footprint picker bound to the same two inputs if needed. Keep color regions and label handoff as tested capabilities. Do not rebuild a separate HF page.

### Gridfinity bins inside Customizer

Use a dedicated panel backed by a versioned design independent of SCAD variable names. Put footprint, height, and compartment layout first. Show stacking, scoops, label sockets, magnet options, and color regions only where applicable. Offer advanced settings in collapsible groups. Keep one design state for Planner, direct edits, and exports.

Implement geometry from independently documented dimensions and fit requirements. Cover half sizes, reduced lip default, divider clearance, base chamfers, label surround, and per-compartment details. Check mating with real plates, stacked bins, and case interiors. Benchmark Rust/WASM before choosing the implementation. Document the origin of dimensions and fixtures. Do not translate upstream code line by line.

### Baseplates

Keep the redesigned geometry and its performance. Verify the Rust route for every offered option, including partial and solid edges, unusual bed sizes, stack separation, connectors, quantities, and multiple plates. Ensure preview, download, and queue agree on segment count, placement, and materials. Remove the legacy GridFlock source archive and fallback only after a supported replacement or an explicit legacy import path exists. Never silently change an existing plate.

### Labels and a new Cullenect-compatible implementation

Keep the dedicated visual workspace. Independently reimplement the label and mating socket geometry. Do not fork, embed, patch, or translate the existing Cullenect SCAD model for the new generator. The [planner license](../../apps/labels/LICENSE) and [model license](../../apps/labels/scad/LICENSE.upstream) identify MIT terms. Separate the geometry rewrite from decisions about which UI components to retain. Keep applicable notices for reused work.

1. **Document fit.** Measure reference labels, socket gauges, and printed parts. Record the provenance of each dimension and distinguish measured values from assumptions. Define a baseline compatible profile and a list of requested fixes. For each fix, capture a failing example, intended result, and compatibility impact before changing geometry. Keep any incompatible improvements in a separately named profile.
2. **Own the geometry.** Build one editable, versioned fit definition for the body, underside grooves, snap features, insertion clearance, retention, and removal. Generate both positive labels and negative socket cutters from it. Include test coupons. Share the profile ID with bins, case labels, and Planner. Test legacy labels in new sockets and new labels in legacy sockets, as well as new-to-new fit. Check nominal 36 × 11 mm 1 U, fractional widths, HF, and case-specific sizes. Block unsupported combinations.
   For HF, expose the matching socket cutter as a versioned Maker Workbox SCAD library beside the HF model. Pin its revision and compare section dimensions and test coupons against the native cutter. The host must never splice source into the model. Refuse automatic label matching if the two fit versions disagree.

3. **Keep visual editing.** Show searchable logo thumbnails, recent artwork, font samples, alignment, scale, spacing, and a live face preview. Preserve bulk paste, quick edit, quantities, defaults, overrides, ordering, single/all previews, checked subsets, bed fitting, and backup. Use stable artwork IDs and store user artwork locally. Flag missing art during restore. Review logo and font licenses separately.
4. **Print the same design.** Use the same text and artwork outlines for preview and export. Test enclosed glyphs, clipping, fine details, two text fields, and orientation. Generate flush bodies with separate nonoverlapping inlays, recessed cuts, and embossed solids. Validate STL and multipart 3MF in OrcaSlicer and Bambu Studio without replacing printer defaults.
5. **Preserve libraries.** Migrate a copy of the old data, verify row counts, quantities, artwork references, fit, and surface styles, and retain the original for rollback. Test Planner → matching label → Labels → return without losing the selected bin or duplicating rows.

First-party tools need an honest **Edit in SCAD** contract. Offer editable generated source only when an independently authored exporter exists. Otherwise offer an explicitly labeled mesh import where supported, or disable the action with a reason. Do not substitute a different upstream model.

## Customizer experience for referenced SCAD models

Open a featured model, paste a repository file link, or select a local folder and entry file. Show the source, resolved revision, license link if known, requested origins, and estimated file count when available. A pasted or shared link cannot start an unapproved network fetch. Local files never trigger remote dependency resolution without permission.

Show controls on the left and the common 3D viewport on the right. Reuse the compass, projection, lighting, ground plane, theme, progress, cancel, printer, and download controls. On phones, switch between controls and preview without rerendering. Preserve focus, scroll position, and unfinished numeric input across updates.

### Evidence from the current engine

A local smoke test with `apps/cad/dist/engine` ran `analyze` on each entry file without loading its dependencies. These counts measure discovered inputs, not successful renders or complete feature coverage.

| Entry | Inputs | Implication |
| --- | ---: | --- |
| Rugged case | 24 | Part selection is already an option list. |
| SBC Case Builder | 259 | Search, sections, and a guided view are essential. |
| Gridfinity Extended | 157 | Useful stress test for generic controls, separate from the dedicated Gridfinity panel. |
| Storehouse | 24 | A plain number alone does not express a measured fit profile. |
| Cullenect | 31 | Individual settings cannot replace library and plate workflows. |

A separate cube test returned a range of 1–8, omitted a hidden variable, and rendered a closed 4 × 1 × 1 solid after overriding width from 2 to 4. Reproduce this with the pinned engine in CI before relying on the local build. See the [analyzer](../../apps/cad/source/crates/scad-syntax/src/customizer.rs) and [service](../../apps/cad/source/crates/scad-service/src/lib.rs).

### One parameter list, two views

- **All parameters** uses source order, groups, descriptions, typed defaults, and annotations. Map booleans to switches, options to typed choices, bounded numbers to sliders with numeric entry, steps to steppers, strings to text fields, and numeric vectors to grouped inputs. Respect hidden sections, maximum lengths, and precision. Never infer millimeters from every number.
- **Guided** uses optional, trusted host presentation rules. Bind an existing footprint picker to two named fields or a part picker to an existing enum. Rules may group, rename for display, or highlight fields. They cannot copy model code, redefine defaults or ranges, or create a second parameter store. All editable inputs remain discoverable.
- Validate semantic bindings against the analyzed names, types, and available choices. If a binding fails, show the generic view and explain which enhanced action is unavailable. Detect duplicate names and unsupported expressions. Never evaluate a source expression as JavaScript. Allow source editing when no editable inputs exist.
- Search by name, description, and group. Offer changed-only filtering, reset field/group/all, and undo per completed gesture. Render source text as plain text. Use the same validation for UI, presets, shared links, and future MCP requests.

## Reference and execution contract

Store a small catalog entry, not a copy of the model. For example, this is a candidate reference to the current SBC source pin. Validate public retrieval and all dependencies before promoting it.

```json
{
  "id": "sbc-case-builder",
  "title": "SBC Case Builder",
  "repository": "https://github.com/hominoids/SBC_Case_Builder",
  "revision": "f2d30c4cf1445dd433df64a7e227613c10fc5a6a",
  "entry": "sbc_case_builder.scad",
  "presentation": "enclosure"
}
```

| Record | Stored data |
| --- | --- |
| Reference | Provider, repository or local handle, entry path, requested revision, optional attribution and presentation ID |
| Resolution lock | Resolved commit, nested dependency commits, normalized paths, file digests, engine version, parameter schema digest |
| Design | Schema version, reference and lock ID, typed overrides, output choice, optional host integration state. Store previous defaults for update comparisons locally. |
| Session | Selection, camera, in-progress inputs, return token, cancellation ID. Never put these in shared designs. |
| Print job | Finished immutable geometry, assigned materials, printer snapshot, and provenance. Never rebuild an existing queued artifact from a moving branch. |

### Resolve files

1. Start with GitHub public repository links and local directories. Resolve tags and branches once. Pin each dependency to its actual revision. For raw HTTPS inputs without revision support, lock the bytes by digest and require explicit approval for changes.
2. Fetch the selected entry directly from the provider. Analyze its controls before loading the whole graph. Resolve relative `include` and `use` paths, nested repositories, configured library roots, and required assets such as CFG, DXF, STL, PNG, and fonts. Use syntax-aware discovery and bounded missing-file retries for runtime paths. Report the referring file and missing path.
3. Preserve relative directory structure in an isolated virtual filesystem. Normalize paths within permitted roots. Refuse traversal outside roots, symlink escapes, executable extensions, private network targets from shared URLs, credential-bearing URLs, and unapproved cross-origin redirects. Use credential-free requests. Do not add an unrestricted Worker proxy or put provider tokens in the browser.
4. Start the pilot with limits of 500 files, 50 MiB decoded input, 32 dependency levels, and a 90-second render timeout. Measure the actual SBC tree before setting release limits. Detect cycles, cap retries, cancel outstanding requests, and terminate runaway workers. Offer local folder selection on CORS errors, rate limits, inaccessible repositories, or unsupported providers.
5. Keep downloaded files in memory by default. Offer **Keep on this device** for a specific revision with size, removal, and provenance. Store verified files separately from the site's service-worker cache. Offline app installation alone must never download featured models. In local-only desktop mode, require an existing local copy and make zero background requests.

### Render and export

Analyze once per source revision. Convert validated literal values to the engine's `overrides` pairs using a dedicated SCAD literal serializer. Reject arbitrary expressions, nonfinite numbers, or malformed vectors. Do not interpolate raw user strings into generated programs. Use an isolated worker per active job, debounce edits, cancel stale jobs, and accept results only for the current design revision.

Cache results by resolution lock, engine build, canonical values, selected part, quality, and relevant font or asset hashes. Separate preview and final output. Mark outdated previews and block stale downloads. Report acquisition, analysis, evaluation, meshing, and export times separately. Fail closed on missing geometry imports even if the engine returns a valid partial solid.

Generic models get appropriate geometry export for their actual output. Enable multipart, assembly, label, pause, and planner actions only with tested bindings for that revision. **Edit in SCAD** opens an explicit user copy with the resolved files and values. Source changes create a local fork. Reanalyze and show a parameter diff before returning to Customizer. Never overwrite an upstream source or silently discard unsupported controls.

### Featured model acceptance

**Rugged case.** Compare stock upstream with the current modifications. Publish any required external source only after permission and license review. Expose part selection, lid style, stacking clips, latches, hinge angle, window, and label dimensions as parameters in the model source. Keep view-only options separate from printable parts. Verify 1 × 1, 2 × 2, and large cases, planned bin seating, open/closed/exploded views, acrylic drawing scale, pause height, and the complete queue. A generic upstream reference cannot claim these enhancements without tests.

**SBC case.** Resolve the framework gitlink at the builder's pinned commit. Test `sbc_models.cfg`, SCAD libraries, and heatsink DXF paths from their original locations. Derive board options from actual supported model inputs. If a board index or stack logic is missing, provide a parameterized entry upstream or in a separately maintained model repository. Never embed a board table in the host. Test a height-only accessory and a port-bearing stack. Verify Pi 4 with PoE and HDMI capture, and Pi 5 with NVMe/PoE against measured parts before offering those presets. Flag unverified clearance and orientation.

## Saved projects and updates

- Version the project format. Back up old state, migrate into new keys, and test restoration without overwriting the original. Convert known legacy parameters by explicit mapping. Preserve unknown fields and block lossy migration until reviewed. Keep printer profiles, presets, queued files, and all layout associations.
- Store references and overrides in portable designs. Keep source bytes, local paths, credentials, and session tokens out of links and default backups. For local projects, prompt for reconnection and verify digests. Explain which external files a backup will need. Retain an existing printable artifact when its source is unavailable.
- Pin existing projects indefinitely. Offer **Check for updates** with changed dependencies, fields, defaults, ranges, and removed options. Preview the proposed migration on a duplicate. Preserve old effective settings when possible. Require confirmation for changed output or unresolved values. Roll back by selecting the previous lock and design.
- Never substitute the latest model on a missing revision. Offer a verified local folder, reconnect, or open a copy for migration. Show unavailable states for offline first use, revoked access, and removed repositories.
- Share the same design and render contracts with desktop and MCP. Return source revision, warnings, preview image, and artifact metadata so agent-generated designs remain inspectable in the GUI. Keep desktop networking opt-in.

## Delivery sequence and release gates

| Stage | Work | Exit evidence |
| --- | --- | --- |
| 0. Baseline | Record current routes, saved designs, geometry, release artifacts, provenance, and cold/warm timing. | Fixture matrix and ownership inventory for both repositories. No external model is required to build the new test harness. |
| 1. Vertical slice | Open an original test document locally and a pinned public document directly. Analyze, change parameters, preview, export, save, and reopen. | No model-specific form or server proxy. Prove dependencies, typed overrides, cancellation, and offline failure behavior. |
| 2. Host and navigation | Introduce the four-app registry, common viewport, generic controls, and HF pilot behind a development flag. | Every alias and return flow works on desktop and phone in both themes. No external requests on home. |
| 3. Native workflows | Complete Baseplates coverage, half-cell and HF layouts, dedicated Gridfinity controls, and compatible label and socket geometry. | Test native tools offline from a clean install and HF with a saved copy. Pass migration, cross-fit, and slicer tests. |
| 4. External workflows | Migrate rugged cases, then SBC. Verify guided bindings, dependency resolution, and updates. | Existing projects reopen or show a specific migration issue. No silent geometry or queue changes. |
| 5. Remove packaging | Delete obsolete model copies, build steps, model submodules, generated wrappers, ZIPs, and cache entries from the current application tree. | Clean checkout builds without generator repositories. Scan built, installed, and offline artifacts recursively. No reference-only model content ships. |
| 6. License and release review | Audit actual shipping files, engine, fonts, editor, assets, installers, and notices. Test rollback and publish migration notes. | Separate approval for each repository's license scope and release. Retain old release source and notices. |

Stages 3 and 4 can proceed independently after the shared contract stabilizes. Keep the old version available for comparison during development. Roll back a failed rollout to the last known release with its original notices and storage format. Do not quietly restore model bundles to the new distribution.

### Verification matrix

- **Controls** — Range, step, enums with numeric values, vectors, escaped strings, hidden groups, invalid annotations, stale guided bindings, keyboard and touch. Check 375 px, tablet, and wide layouts.
- **Geometry** — Compare measured dimensions, volume, manifold status, component counts, color IDs, clearances, and print orientation. Use physical gauges for fit. Screenshot similarity alone cannot pass a mechanical test.
- **Performance** — Record hardware, engine revision, cold acquisition, warm render, peak memory, and time to downloadable 3MF. Benchmark at least ten runs per representative design. Target under 10 seconds for routine first-party exports on the reference machine. Report larger jobs separately.
- **Network and storage** — Test a clean install, offline restart, missing files, wrong digests, stale revisions, rate limits, and a nested dependency update. Inspect requests and caches. Assert no model bytes in the site package, initial precache, or default project backup.
- **Distribution** — Extend [suite tests](../../tools/suite.test.mjs) and [board tests](../../tools/boards.test.mjs). Compare a shipped-file allowlist with known model hashes and archive contents. Check development fixtures, editor examples, generated JS strings, source maps, and desktop resources. Preserve source access for every previously shipped build that requires it.

## License transition without replacing GitHub repositories

Keep both repositories, commit history, release tags, and existing download links. Historical grants remain valid. Use a normal reviewed commit for any future change. A new repository or a different root license cannot resolve missing rights.

1. Inventory contributors, incorporated code, model modifications, assets, generated binaries, and dependency terms separately for the website and SCAD. Record the evidence for each proposed license scope.
2. Identify material the project owner controls, material already permitted under compatible terms with notices, and material requiring consent, replacement, or continued separate licensing. Check derivatives even after deleting the original files.
3. Assess the actual relationship between host, engine, editor, and external models. Runtime fetching alone does not determine whether they are independent works. Resolve uncertain combinations before advertising an MIT or Apache distribution.
4. Preserve prior source availability and notices. Record the last release under the old terms and the first release under the new terms. Update applicable license files, SPDX identifiers, package metadata, About, source links, and release notes together. Never rewrite old tags to imply a retroactive change.
5. If only the host qualifies, describe exactly which components are permissively licensed. Leave unresolved components under their existing licenses. The architecture work can proceed independently of relicensing.

Review references include [GitHub's licensing guidance](https://opensource.guide/legal/), [GPLv3](https://opensource.org/license/gpl-3.0), and [AGPLv3](https://opensource.org/license/agpl-3-0).
