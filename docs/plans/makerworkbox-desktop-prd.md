# Maker Workbox Desktop product requirements

**Status** — Proposed for product and engineering review. See the [implementation plan](makerworkbox-desktop-implementation.md) for the UI decision and release gates.

## Product promise

Open a project in the shop with the network disconnected. Design parts, check their fit, and prepare print files. If you connect an agent, watch it work in the same window, adjust the result yourself, and undo either kind of edit.

The [web suite](../../README.md) already supports offline caching after an online visit. Its slicer transfers require connectivity. The desktop product must work from a fresh offline installation and keep editable projects under the maker's control. A maker who never enables an agent gets the complete design workflow.

## First usable workflow

1. Install on a disconnected Windows x64 machine. Open a new project and choose a local folder.
2. Connect a local Model Context Protocol (MCP) client to that project. Ask it to create a Gridfinity bin two cells wide and three cells deep.
3. Watch the bin designer open, the controls change, and the mesh appear. Request a preview image and compare it with the viewport.
4. Change the width to three cells manually. Ask the agent for the current dimensions. It must read the new width. Undo once to restore the two-cell bin.
5. Save, quit, reopen, and export a local 3MF. Inspect the dimensions in a slicer. Repeat the design and export without MCP.

This workflow qualifies the preview. The suite release requires every workbench below.

## Required outcomes

| ID | Maker need | Acceptance condition |
| --- | --- | --- |
| D1 | Work offline from the first launch | Install from local media with an empty app profile. Open every included workbench, render, save, reopen, and export without an account, cached site, development server, or download. |
| D2 | Keep work private | Under default settings, the app, its embedded content, and bundled helpers initiate zero external requests, including failed attempts. Test with connectivity available and blocked. |
| D3 | Keep editable designs | Copy a saved project to a second offline machine. Recover parameters, included assets, layout, selected printer settings, and queued parts. Identify missing references by name and offer relinking. Never silently substitute defaults. |
| D4 | Share control with an agent | GUI and MCP edits produce the same validation, history, and output. Show the active tool, source of the edit, pending work, and errors. One undo reverses one committed action. Reject stale edits without losing intervening work. |
| D5 | Control access | Start with MCP off. Let the user grant project access, inspect the connection, stop work, and disconnect. Reject requests outside the grant. A screenshot contains only the permitted workbench view. |
| D6 | Recover from failure | On interruption during save, retain a complete previous or new version. Offer recovery for unsaved edits. Warn before replacing dirty work. Reject corrupt or newer unsupported formats without modifying them. |
| D7 | Prepare fabrication files | Preserve quantities, material assignments, printer limits, and plate placement across restart. Export locally and optionally open a chosen local slicer. If it is missing, keep the file and show its location. |
| D8 | Keep the desktop apps independent | Install, upgrade, and remove the suite alongside standalone Maker Workbox SCAD. Preserve both apps' projects and preferences. Neither app handles the other's updates. |
| D9 | Use one 3D viewport across tools | Share the viewport implementation between desktop and web. Replay the same camera, pick, and measurement sequence in Bins, Labels, and SCAD. Verify matching selections, dimensions, orientation, and agent captures. Preserve tool-specific inspection and editing controls. |

## Suite coverage

Each row requires a manual workflow and equivalent agent operations for the listed design tasks. Both paths must support inspection, error reporting, and saving the result. File grants and connectivity decisions stay with the user.

| Workbench | Representative release scenario |
| --- | --- |
| Layout planner, Gridfinity bins, HF bins, and GridClick baseplates | Fit bins and plates to a measured drawer. Change a cell assignment, check fit, and queue the finished parts. |
| Cases and tool inserts | Calibrate a local photo against a known measurement. Combine a traced tool pocket and parts compartments. Reopen and verify scale, lid, and body. |
| Board enclosures | Select a bundled board, adjust clearances, and verify the openings after export. |
| Labels | Edit text and symbols, check fit with bundled fonts, and queue a multicolor plate. |
| SCAD | Edit local source with included libraries, inspect errors, render, and send a model to the queue. Resolve external edits without discarding dirty text. |
| Cut optimizer | Enter stock, blade allowance, and parts. Save and reopen the optimized cutting plan and verify quantities and waste. |
| Printer profiles and print queue | Combine compatible jobs, flag incompatible settings, repack plates, and export a multi-plate 3MF. Identify queued parts that predate a design edit. |

## Trust and data boundaries

- Bundle fonts, examples, catalogs, geometry engines, and help needed for core work. Disable analytics, automatic updates, remote imports, and cloud transfers by default. Provide offline installation and upgrades.
- If crash reporting ships, require separate opt-in, show the data before sending, and support revocation. Exclude designs, photos, paths, and prompts. Keep diagnostics local otherwise.
- Explain at connection time that a separately installed agent or slicer can send data elsewhere. Granting access to a project can disclose its contents to that client. Local MCP transport alone cannot guarantee private inference.
- Import an existing web backup into a new project after showing what it contains. Report omissions such as browser-only queue blobs. Never overwrite browser data or invent unavailable parts.

## Release boundaries

Prove Windows x64 first. Qualify Linux x64 and both Mac architectures separately before advertising support. Retain the web product and standalone SCAD. Exclude mobile, hosted accounts, cloud synchronization, bundled AI inference, direct printer operation, and unattended machine control from this release.

Measure success with reproducible local fixtures and user walkthroughs. Require D1–D9, every suite scenario, and the [performance and portability checks](makerworkbox-desktop-implementation.md#compare-the-ui-options) for each supported platform. A successful build alone does not qualify a platform.
