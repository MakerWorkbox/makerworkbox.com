# SCAD control parity

Use the [SCAD web and desktop sources](../../apps/cad/source/app/src/ui/) and the [command registry](../../apps/cad/source/app/src/commands.ts) at f444bef as the initial baseline. Compare the same project in the standalone desktop app, standalone web app, embedded web editor, and native suite. Include each host's unique actions. Keep the suite's update feed, libraries, data, and signing identity separate.

For each row, run every action with pointer and keyboard where supported. Check labels, order, shortcuts, visibility, disabled states, cancellation, dirty files, undo, output, and restoration after restart. Compare screenshots in both themes at compact and wide sizes. Record evidence before accepting a row. All rows start open.

| Source | Required controls and behavior |
| --- | --- |
| toolbar.tsx, commands.ts | File, New project, Projects (Ctrl+O), Open SCAD file (Ctrl+Shift+O), Open folder, New file, Save (Ctrl+S), project ZIP, Share, Examples, Libraries, Settings, Check for updates. Keep quick actions and update status. |
| toolbar.tsx | Preview (F5), Stop (Shift+F5), Render (F6), Live. Verify different geometry with $preview, cancellation, pending edits, and failed runs. |
| commands.ts | Export (F7), STL, 3MF, STEP, OBJ, OFF, AMF, CSG, SVG, DXF, PNG view, and embedded page actions. Use full-quality geometry with hidden operations restored. |
| dialogs.tsx | Projects and Examples, folder and group filters, search, name or recent sort, cards and previews, open copy with dependencies, create, SCAD and ZIP import, rename and forget. |
| dialogs.tsx | Libraries, catalog downloads, GitHub repository and revision, ZIP, folder name, progress, remove. Share link, copy, assistant setup and copy, web backup and restore. |
| dialogs.tsx | Reference (F1), search and insert. All commands (Ctrl+Shift+P), search, shortcuts and availability. Settings (Ctrl+,), search, reset, theme, font size, wrapping, live preview, follow code, zoom speed, projection, edges, grid, axes, wireframe, files, parameters and console. |
| sidebar.tsx, outline.tsx | Files (Ctrl+B), add and new, filter, open, pin and unpin, rename and delete. Modules and functions, go to source. Expand, navigate, hide and restore operations, restore all. |
| code-pane.tsx | File tabs, dirty marks, close, reload or keep mine, syntax, completion, signatures, hover, definition, find and replace, undo and redo, format (Shift+Alt+F), rename (F2), references (Shift+F12) and location picker. |
| code-pane.tsx, app.tsx | Console (Ctrl+J), All, Echo, Problems, source links, counters, hide and reopen. Resize file, editor, console, check and parameter panes. Status, notifications, dismiss, narrow pane navigation. |
| model-pane.tsx | Modeling group, Inspection group, mutually exclusive modes, running indicator. Orbit, pan, zoom, compass drag and six axis targets, Home, Reverse, Ground grid, View options. Perspective, Orthographic, Isometric, Shaded, Shaded with outlines, Wireframe, Show axes, Fit (Ctrl+0), Diagonal, Front, Back, Left, Right, Top, Bottom. |
| model-tools.tsx | Fillet or chamfer edges, select edges, radius or distance, best fit, preview, apply and close. Surface code (Ctrl+click), call chain, open source, library locations and close. |
| part-tool.tsx | Move and resize, select nesting level, show code, handles, Resize, Move, transform fields, rotation, proportional corners, Shift precision, close. |
| sketch-tool.tsx | Pick face, circle or rectangle, X, Y, radius, width, length, remove last, Add or Cut, height or depth, preview, apply and close. |
| parameters.tsx | Groups and descriptions, options, checkbox, text length, vectors, ranges, slider and step, reset one or all, write to file, preset load, save and delete. |
| model-pane.tsx | Measure, readout and dimensions. Section axis, position, flip and close. Conditional $t controls, Play, Pause, time, steps and wrap. |
| check-pane.tsx | Print check, run, stop, printer, nozzle, wall, overhang, build dimensions, findings, focus associated geometry, hide. |

Also compare the native suite against each tool's own web controls. A shared viewport or a working export alone does not establish tool parity. Keep the original applications available while any row remains open.
