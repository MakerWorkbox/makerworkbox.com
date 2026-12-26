# First-party generators and a reference-based SCAD Customizer

Proposed plan for Maker Workbox. No release or license change is implied.

## Product decision

Keep the tools people use together every day as first-party workbenches. Build one Customizer for parametric models maintained elsewhere. A new SCAD model should require a link, not a new application, build step, or copy of its code.

| App selector | What opens | Model ownership |
| --- | --- | --- |
| Planner | Drawer and case layouts with return-to-layout editing | First-party |
| Bins | Gridfinity and HF-compatible tabs with independent drafts | First-party geometry for both |
| Baseplates | Existing split, stack, and multi-plate workflow | Keep the redesigned Rust generator |
| Labels | Library, quick edit, preview, and plate output | New first-party planner and geometry |
| Customizer | Featured models, recent references, open URL or local folder | External SCAD documents |
| Cut optimizer | Existing optimizer | Unchanged |
| SCAD | Full source editor | Separate editor and engine licensing review |

Keep printer, project, queue, theme, and About actions outside the app list. Use one registry for home, desktop, mobile, command navigation, and route aliases. Keep **Rugged case** and **SBC case** visible as featured Customizer shortcuts with source and author links. Keep custom models out of the global toolbar. On small screens, collapse overflow into a labeled app picker before right-side buttons shrink.

Preserve `#bins`, `#storehouse`, `#gridclick`, and `#labels`. Route `#cases` and `#enclosures` to their featured documents. Keep each draft, camera, and return target separate. Resolve old direct paths, project links, and embedded frame messages before changing the visible navigation. Do not redirect a saved case into a blank gallery.

## Boundaries

1. **First-party tools** own the design data and generation logic. They must work from a cold offline install without fetching a model, compiling a third-party script, or invoking the SCAD editor. Share dimensions, fit profiles, text placement, and export components where appropriate.
2. **The host** owns navigation, controls, history, printer profiles, camera, progress, validation, project storage, and export. It accepts either a first-party design or a referenced document. It never executes remote UI code.
3. **The Customizer** opens a SCAD document as input to a general-purpose engine. The entry file defines the parameter list. No required manifest, generated model ZIP, copied board database, inline SCAD wrapper, build-time download, or application-side source patch.
4. **Model authors** own source, dependencies, modeling decisions, and any alternative parameterized entry files. An enhanced rugged case can live in a separately maintained source repository with its own notices and history. Referencing that repository does not remove its distribution obligations.
5. **The engine** has its own version and license. Separate model loading from engine selection. A bundled AGPL engine or editor still needs review even if every model is external.

### What changes in this checkout

| Current integration | Target |
| --- | --- |
| [Generator build](../../apps/generators/build.mjs) and [SCAD worker](../../apps/generators/src/worker.js) | Remove the Gridfinity Extended dependency and all model-copy steps after native parity. Keep application workers and reusable geometry utilities. |
| [Baseplate renderer](../../apps/generators/gridclick/render.js) | Keep Rust and Manifold. Inventory all routes that bypass the fast path, including alternate grids and explicit SCAD mode. Replace needed capabilities independently or open a named external reference. |
| [Label rendering](../../apps/labels/app/engine/render.js) and [notices](../../apps/labels/NOTICE) | Replace the planner and model path. Preserve data compatibility and all notices for retained assets. |
| [Case model](../../apps/generators/src/cases/case-model.js) | Move model-specific modifications into parameterized external source. Keep assembly navigation, planner, and queue integrations as host capabilities. |
| [Enclosure model](../../apps/generators/src/enclosures/model.js) and [board packaging](../../apps/sbc/package.mjs) | Replace the fixed board list, generated wrapper, and boards archive with referenced source and its pinned framework. |
| [Assembly](../../tools/assemble.mjs), [source distribution](../../apps/generators/tools/licenses.mjs), [offline build](../../tools/offline.mjs) | Inspect the final contents of all outputs, including nested archives, editor samples, caches, and source downloads. Remove external generator content from new distributions without dropping required notices or corresponding source for remaining code. |

## First-party design work

### Bins

Define a versioned bin design independent of SCAD variable names. Include footprint, system, dimensions, taper, rim, wall, floor, grid feet, stacking, dividers, scoops, sockets, shelf alignment, clearances, and color regions. Use a shared fit specification for labels and sockets. Document how internal units map to millimeters.

- For Gridfinity, implement geometry from independent dimensions and physical fit requirements. Cover the reduced lip default, optional divider clearance, base chamfers, label surround, and per-compartment details. Check mating with real plates, stacked bins, and case interiors.
- For HF, retain verified original work. Audit the current local implementation before moving it. Preserve new and old profiles, measured taper, outer rim, lid clearance, and wall choices. Keep three walls as the default. Test one cell and accumulated row dimensions independently. Treat unresolved physical tolerances as open measurements.
- Use the existing Rust/WASM geometry stack where benchmarks support it. Do not translate upstream code line by line. Document the origin of each dimension and fixture. Preserve independent legacy exports as test evidence only where permitted.

### Baseplates

Keep the redesigned geometry and its performance. Verify the Rust route for every offered option, including partial and solid edges, unusual bed sizes, stack separation, connectors, quantities, and multiple plates. Ensure preview, download, and queue agree on segment count, placement, and materials. Remove the legacy GridFlock source archive and fallback only after a supported replacement or an explicit legacy import path exists. Never silently change an existing plate.

### Labels

The current [planner license](../../apps/labels/LICENSE) and [Cullenect model license](../../apps/labels/scad/LICENSE.upstream) identify MIT terms. The rewrite establishes independent ownership and removes runtime coupling. It does not establish that the old implementation violated a license.

1. Record a compatibility specification from physical samples, measured sockets, saved design formats, and expected print behavior. Track provenance and review any separate design, branding, or asset rights. If strict clean-room evidence is required, separate the specification and implementation teams before coding.
2. Build an original mesh generator for the label body, underside grooves, snap features, case nameplates, and socket gauges. Share fit profiles with Bins. Test the nominal 36 × 11 mm 1 U interface, fractional widths, HF, Gridfinity, and case-specific sizes. Check retention and removal on actual prints.
3. Use licensed local fonts and icons with a documented glyph-to-outline pipeline. Test holes in letters, missing glyphs, clipping, alignment, and two text fields. Generate flush bodies with separate nonoverlapping inlays, recessed cuts, and embossed solids. Verify the print face and reading direction in both preview and exported geometry.
4. Rebuild the library UI using shared controls. Preserve bulk paste, ordering, quantities, defaults and overrides, checked subsets, single/all preview, plate fitting, slicer links, backup, and bin-to-label handoff. Import old libraries into a separate store, compare counts and values, and retain the original until the user confirms.
5. Validate STL and multipart 3MF in OrcaSlicer and Bambu Studio. Preserve part assignments without overwriting printer or process defaults. Include library migration, repeated labels, and small beds in regression tests.

First-party tools need an honest **Edit in SCAD** contract. Offer editable generated source only when an independently authored exporter exists. Otherwise offer an explicitly labeled mesh import where supported, or disable the action with a reason. Do not substitute a different upstream model.

## Customizer experience

Open a featured model, paste a repository file link, or select a local folder and entry file. Show the source, resolved revision, license link if known, requested origins, and estimated file count when available. A pasted or shared link cannot start an unapproved network fetch. Local files never trigger remote dependency resolution without permission.

Show controls on the left and the common 3D viewport on the right. Reuse the compass, projection, lighting, ground plane, theme, progress, cancel, printer, and download controls. On phones, switch between controls and preview without rerendering. Preserve focus, scroll position, and unfinished numeric input across updates.

### Evidence from the current engine

A local smoke test with `apps/cad/dist/engine` ran `analyze` on each entry file without loading its dependencies. These counts measure discovered inputs, not successful renders or complete feature coverage.

| Entry | Inputs | Implication |
| --- | ---: | --- |
| Rugged case | 24 | Part selection is already an option list. |
| SBC Case Builder | 259 | Search, sections, and a guided view are essential. |
| Gridfinity Extended | 157 | Useful stress test for generic controls, separate from native Bins. |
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
| 2. Host and navigation | Introduce the app registry, common viewport, generic controls, and opt-in Customizer behind a development flag. | Every alias and return flow works on desktop and phone in both themes. No external requests on home. |
| 3. Native workflows | Complete Baseplates fallback coverage, define common socket fixtures, build Labels and Bins independently. | Cold offline tests, old library migration, physical fit checks, and slicer comparisons pass for each tool. |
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
