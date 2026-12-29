---
name: makerworkbox-develop
description: Implement or debug Maker Workbox Desktop features in the Rust suite, shared SCAD controls, egui editor, wgpu viewport, project history, or fabrication workbenches. Use for migration and control parity changes, including work spanning both repositories.
---

# Develop Maker Workbox Desktop

Use the suite checkout that contains `desktop/Cargo.toml` and `docs/plans/makerworkbox-desktop-prd.md`. From the suite root, run the following read-only check with Python 3.11 or later. For a personal installation, resolve the script relative to this skill's directory.

```powershell
python .agents/skills/makerworkbox-develop/scripts/checkout.py .
```

Pass `--scad <path>` to compare an independent SCAD source checkout. Check the reported branch, local changes, committed gitlink, index, and checked-out revision. A staged pin can legitimately differ from HEAD during integration. If the submodule is empty, check the pin's availability before initializing it. Preserve local work.

## Choose the owner

Read the relevant requirement in `docs/plans/makerworkbox-desktop-prd.md` and the corresponding stage in `docs/plans/makerworkbox-desktop-implementation.md`. Verify current behavior in source. Plans describe the target.

| Change | Start here |
| --- | --- |
| Shell, navigation, file commands, smoke fixtures | `desktop/src/main.rs`, `shell.rs`, `sidebar.rs` |
| Portable state, undo, agent edits, jobs | `desktop/src/project.rs`, `agent.rs`, `scad_agent.rs`, `preview.rs` |
| Bins, layouts, printers, plates | `desktop/src/bin.rs`, `hf.rs`, `layout.rs`, `printer.rs`, `baseplate.rs`, `queue.rs`, `queue/export.rs` |
| Labels and cutting plans | `desktop/src/labels/`, `labels.rs`, `cuts/`, `cuts.rs` |
| Reusable controls, theme, camera, GPU | SCAD `crates/workbox-ui`, `workbox-viewport`, `workbox-viewport-gpu` |
| Compass, inspection, editor, commands | SCAD `crates/workbox-cad-ui`, `workbox-scad-ui` |

Resolve sibling filenames in the same directory. Compare the live product's equivalent action with `apps/dashboard`, `apps/generators/src`, `apps/labels/app`, or `apps/cut-optimizer`. For SCAD, use `docs/plans/scad-control-parity.md` and the pinned `app/src/ui` and `app/src/commands.ts`. Include standalone desktop host actions and embedded web actions. Record missing controls before changing their arrangement.

## Implement the change

1. Reproduce a defect with the smallest project or interaction that fails. For a feature, state the expected input, state change, and observable output.
2. Keep the suite UI in Rust. Reuse shared widgets and `SolidView`. Preserve the site's hierarchy, density, labels, shortcuts, focus order, disabled states, and theme. Check camera motion independently of geometry updates.
3. Route GUI and MCP edits through the same domain validation. Reject stale revisions. Group a gesture into one undo action. Keep camera state out of design history. Protect unsaved text and queued geometry snapshots.
4. Run expensive geometry off the UI thread. Cancel obsolete jobs, discard stale results, and allow current exports only when the requested revision is ready. Reuse mesh buffers during camera motion.
5. For a file change, update the reader, writer, version selection, validation, recovery behavior, and fixtures together. Check earlier projects and reject unsupported versions without changing the original.
6. For shared changes, edit an independent SCAD source worktree. Test and commit there first. Make the reviewed commit available locally to the clean suite submodule, check it out detached, then stage the gitlink. Review any intentional lockfile changes. Run the checkout check again. Keep the standalone Tauri package, data, signing keys, and updater separate.
7. Run focused tests, then verify the resulting workflow. Use `$makerworkbox-test` and `$makerworkbox-verify` when available. Report the affected controls, changed behavior, evidence, and remaining parity gaps.

Use the repository's review and commit instructions. Keep builds and evidence local unless the user authorizes publication.
