---
name: makerworkbox-test
description: Write and run regression, interaction, geometry, and MCP tests for Maker Workbox Desktop and its shared Rust SCAD crates. Use for reproducible failures, targeted Cargo checks, and cross-repository integration tests.
---

# Test Maker Workbox Desktop

Run from the suite root with PowerShell 7.2 or later. Use the pinned SCAD submodule. For changes in a separate SCAD source checkout, pass its path with `-ScadRoot`. The Desktop checks always compile against the suite pin.

```powershell
$test = '.agents/skills/makerworkbox-test/scripts/test.ps1'
pwsh -NoProfile -File $test -Suite Desktop -Filter labels:: -Offline
pwsh -NoProfile -File $test -Suite All -Offline
```

Keep the three skills together. The runner calls the development skill's checkout check with Python 3.11 or later. For a personal installation, resolve the script relative to this skill. Pass `-Root` when running elsewhere. Use `-Offline` for cached Cargo dependencies. Manifold can also need locally cached CMake sources. An offline Cargo run alone gives no evidence about runtime network traffic.

If Manifold reports only `cmake build failed`, locate the active Manifold build directory containing `CMakeCache.txt` under `desktop/target`. Run `cmake --build <directory> --config Release` once in the same toolchain environment to expose the underlying error. On Windows, MSB4184 with denied SDK registry access requires a build environment that can read the installed SDK metadata.

- `-Filter` runs only matching tests in one suite. A filter with no passing test fails. Read the log to confirm that the intended test ran.
- Without a filter, `Desktop` checks formatting, locked tests, Clippy, the dashboard printer catalog, and a locked debug build. `Shared` checks formatting, locked tests, and Clippy for the five SCAD-owned UI and viewport crates. `All` runs both. Review ignored tests separately.
- The runner uses each checkout's own Windows build environment. It writes command logs under a fresh `desktop/target/skill-tests-*` directory and limits each command to 900 seconds by default. Use `-TimeoutSeconds` for a tighter bound. Inspect a failing log before retrying. Avoid rerunning a failed native dependency build until its prerequisite changes.

## Choose a test that can detect the failure

| Risk | Exercise and assert |
| --- | --- |
| Control parity | Use `egui_kittest` with accessible names. See `desktop/src/labels/grid.rs`. Send input, advance frames, and check the committed value, focus, cancel path, and undo. |
| Stale jobs | Start a render, edit again, and finish the old request last. Verify the displayed revision, export eligibility, and recovery after a failed render. |
| Project files | Use a temporary folder. Save, reopen, and compare the full design. Cover malformed and future versions, duplicate IDs, interrupted writes, dirty files, and a changed destination. |
| Geometry and printing | Compare dimensions, orientation, quantities, bounds, material slots, and clearances with known fixtures. Include an invalid fit and a printer change. Check queue copies after the original changes. |
| Shared SCAD | Exercise the affected crate in its owner checkout and through the suite pin. Check render cancellation, source locations, selection, and keyboard and pointer actions across hosts. Run the owning engine tests separately for engine changes. |

For stdio integration, run the applicable command from `desktop` after a successful debug build. Each starts a real window and has a 30-second harness timeout. Use a local graphical session.

```powershell
node verify-mcp.mjs
node verify-mcp.mjs --cuts
node verify-mcp.mjs --scad
```

The SCAD client starts `mcp <folder>` in a temporary project. Bins and Cuts use `--mcp`. Inspect the assertions in `verify-mcp.mjs` before attributing coverage to a tool.

For web changes, inspect the suite's `package.json`, build prerequisites, and generated assets. Choose `npm run test:labels`, `npm run test:browser`, or `npm test` as applicable. Record the actual build tested. Keep native, WASM, browser, and installed-product results distinct.

Report the failing case, fix, tests actually exercised, and unresolved failures or skips. Use the verification skill for rendered artifacts and end-to-end acceptance.
