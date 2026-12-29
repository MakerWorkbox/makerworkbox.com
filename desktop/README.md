# Maker Workbox Desktop preview

Maker Workbox Desktop opens on **Home**. Select **Gridfinity bins** or **HF bins** to start a bin. Each project keeps a separate design and matching label for each system. The **SBC cases** card opens a local enclosure designer. Change the dimensions, dividers, or mounting features. Drag to orbit, right-drag to pan, scroll to zoom, and select two points to measure the distance.

Use the compass in the upper-right corner of a 3D view. Drag the disc to orbit or select an axis tip to face that side. **Home** restores the default angle and fits the model. **Reverse view** turns around the model or switches between top and bottom. **Ground grid** toggles the grid. Select the cube for **View options** to change projection, shading, axes, or direction. Select **Fit to view** to recenter without changing direction.

Select a cell in **Dimensions** to set width and depth together. Change the height separately. Use **Interior** for dividers and the finger scoop, **Label shelf** for label options, and **Base and rim** for stacking and mounting. To try the website example, select **Presets** and then **2 × 1 · Snap label**.

Select **Export** on the toolbar to save the solid as STL or single-material 3MF. Check the result in your slicer before printing.

In **Cases**, select **Stacking tool case** for a solid stacking lid and bin retainers. The preset uses clip latches below 9 U total height and draw latches at 9 U or more. Cases at least two cells deep also get side stacking clips. You can change the hardware after applying the preset.

## Use a desktop model library

In the Customizer **Model** tab, choose **Open > Models folder**. Put your top-level `.scad` files there. Keep any relative dependencies in subfolders. Return to **Model** and select a file under **My models**. Choose **Open > Refresh models** to rescan the folder.

On Windows the folder is `%LOCALAPPDATA%\MakerWorkbox\Models`. All desktop projects for your Windows account share it. Files stay on this computer. Selecting a model loads it into the Customizer. Saving a design leaves the source file unchanged.

## Work with projects

Use **File > Save** (Ctrl+S) to save an editable `.mwb` project. Use **Save as** (Ctrl+Shift+S) for another copy. Open a project with Ctrl+O or select **File > Recent**. To open a project from Windows Explorer, choose **Open with** and select Maker Workbox Desktop. After an interruption, check Home for recovery copies and save the one you want to keep.

Press Ctrl+K to find a workspace, command, or property group. For example, search for `puzzle` and press Enter to open **Joints and edges** in Baseplates. In Bins, turn on **Cutaway** to check the interior without changing the exported model.

### Continue a web project on desktop

1. In the web app, open **Projects** and select **Continue in desktop** for a saved design.
2. In the desktop app, select **File > Import from web**. Open the downloaded JSON file, choose a web backup, or paste a design link.
3. Review any skipped settings and select **Open as new project**. Check the dimensions and save the project as an `.mwb` file.

The import creates a separate copy. Browser print queues, cases, and enclosures stay in the browser. A project can include one panel plan and one linear plan.

Select the printer on the toolbar. The default is **Bambu Lab H3C**. Choose a model, adjust its settings, and select **Apply**. Select the printer name to edit or remove it. The fit check compares the model bounds with the nominal build volume at 0° and 90°. Check margins, supports, and other orientations in your slicer. The preferred slicer is saved with the project.

In **Planner**, use **Manage** to create, duplicate, rename or delete a drawer. Select a drawer in **Cabinet** to switch layouts. Each drawer keeps its bins, baseplate, case and case interior. **Save project** saves the whole cabinet. The printer, label library, bin designer and queue are shared.

Use **Planner > Manage** to import or export the active layout as CSV. Start with [bins.csv](examples/bins.csv). Enter width and depth in cells. For an HF half bin, use `width=1` and `depth=0.5` to split the long edge. Gridfinity supports half cells on both axes. Use `height_u` for Gridfinity or `height_mm` for HF. Leave `x`, `y` and `section` blank for automatic placement. For fixed positions, use one bin per row, starting at (1, 1) in each section (Main, Left or Right). Import replaces the active layout’s bins after confirmation. Undo restores them.

Use **Labels > Library** to append or export labels as CSV. Start with [labels.csv](examples/labels.csv). Use `multicolor` for a flush inlay, `raised` or `recessed`. Choose **Multicolor** in the bin editor to preview the inlay. Use **Add to queue** and export 3MF to keep the marking color.

Save spreadsheets as UTF-8 CSV with commas. Keep the exported `settings` column to preserve details such as pockets and fonts. Remove it for new designs that use defaults.

For HF medium organizers, choose **Half bin · 1 × 0.5** in the bin designer or on the **Selected bin** tab. In **Planner > Layout**, choose **Add half bin · 1 × 0.5** twice to fill one cell. **Snap to half depth** changes how you draw, move and resize bins. It follows the rotated front corners. HF large uses whole cells.

To make one open HF bin across sections, choose **Planner > Layout > Draw custom bin**. Click adjoining cells in the picker or on the layout. Click a cell again to remove it. For example, select all four cells in a front corner and the three directly behind them. Choose **Create bin**. To change the footprint, select the bin and choose **Edit footprint**. Custom bins use whole cells, standard walls and one compartment.

Desktop reads project versions 1 through 22 and saves the version required by the project contents. Custom HF footprints require version 22. Half-depth HF bins require version 21. Named or multiple drawers require version 20. Individual bin labels require version 19. Side shelves, front HF shelves and repeated Gridfinity snap slots require version 18. Half-size bins, half-cell placements and tool pockets require version 17. Explicit part-to-stock assignments require version 16. Projects with both cut plans, an SBC enclosure, a second bin system, an inline bin label, reserved edges, or a custom grid origin require version 15. The label library uses version 10. Editing a socket, negative volume, or spacer adds accessory settings and uses version 11.

## Place bin labels

1. In **Bins**, choose **Snap labels** or **Adhesive labels** under **Label shelf**.
2. Choose **Back**, **Front**, **Left** or **Right** under **Wall**. Use **Position** to align the shelf along that wall.
3. For separate Gridfinity snap labels, add columns along the front or back wall, or rows along a side wall. Set **Slots** to **Each column** or **Each row**. Each slot needs at least 1 U. Choose **Shared** for one label across the dividers.
4. For HF bins, use **Layout** to choose a shared label, a label for each row or column, or one per compartment.
5. Select **Make a label with this bin**. Enter the text or choose a symbol to repeat on every slot.
6. To give each slot its own design, select **Customize each label**. Choose a row or column from the list, or use the arrows. Edit the text, symbols, and print surface for that slot. Columns run left to right and rows run front to back.
7. Select **Add to queue** to include the bin and its labels. Each active slot needs text or a symbol. Direct bin export saves only the bin.

Clear **Customize each label** to use the shared design again. Your individual designs stay in the project. Reducing the number of slots hides the extra designs until you restore those slots.

## Make a tool bin

1. Open **Bins** and choose Gridfinity or an HF organizer under **System**. Set the bin dimensions.
2. Turn on **Solid bin with tool pockets**. This replaces the compartments, scoop and label shelf. Use **Undo** to restore the previous design.
3. Select **Add pocket** for a rectangle, ellipse or capsule. To import a shape, choose one of these options.
   - **SVG…** imports one closed contour. Set the file dimensions in millimeters. Omit holes, text and linked images.
   - **SCAD…** renders the file with its default parameters. Use a 2D outline or a 3D model with one continuous top silhouette and no holes. Set the recess depth separately.
   - **Photo…** opens a PNG, JPEG or WebP image. Take the photo directly overhead with a ruler beside the tool in the same plane. Enter the **Reference** length in millimeters and click both endpoints. With **Detect edges**, click inside the tool on a plain background. Adjust **Threshold** and click again, or choose **Trace by hand**. Check the measured size and select **Use outline**. Two-point calibration sets the scale only. It cannot correct an angled photo.
4. Drag the pocket in the 3D view. Use **X** or **Y** to move along one axis and **Z** to change depth. Press **Esc** to cancel a drag. Hold **Alt** while dragging to orbit over a pocket. To select overlapping shapes, use the pocket list.
5. Set the width, length, rotation and clearance for each pocket. Positive X moves right and positive Y moves toward the back. Overlap pockets at different depths to make a stepped recess.
6. Select **Save tool…** for one pocket or **Save all…** for the set. In another solid bin, select **Load tools…** to append a saved profile. Check the preview before exporting. Invalid edits stay pending and do not change the printable model.

In **Gridfinity bins > Dimensions** or **Planner > Place a bin**, select **0.5 × 1**, **1 × 0.5**, or **0.5 × 0.5**. The Planner turns on **Snap to half cells** for these sizes. Use the width and depth controls for larger bins in 21 mm increments. Fractional bins and bins offset by half a cell use 21 × 21 mm feet. HF organizers retain their original pitches. Keep bins off shaded edge strips when syncing with a GridClick baseplate.

## Customize SCAD models

Use `--bins` to start in the bin designer or `--gallery` to open **SCAD models**. The workspace menu below the title bar opens **Bins**, **Baseplates**, **Cases**, and **SBC cases** directly. It also includes **SCAD Editor**, **SCAD models**, **Planner**, **Labels**, and **Cut optimizer**. The bottom row opens **Home** and **Print queue**.

Open a script with parameters in **SCAD Editor**. In **SCAD models > Model**, select it under **Your SCAD models**. The app takes a snapshot of the open source files and their parameter values. Save any edited sources before saving a design. For an untitled script, save the script and select it again.

1. On **Model**, choose a built-in model, select **Open project** for a `.mwb` file, or select **Open SCAD**. Keep dependencies in the file's directory or its subdirectories. To load a public GitHub file instead, press **Y** on its GitHub page, paste the permanent link, and select **Load from GitHub**. The pilot requires a full commit ID.
2. Select **Controls** to edit the parameters. The preview updates automatically. Select **Render**, then **Export** to save a solid as 3MF or STL, or a drawing as SVG.
3. Select **File > Save design as** to save a `.mwdesign` file. It records the parameters and file fingerprints. Keep the source files separately.
4. Select **Model**. Select **Open design** and reconnect the original source folder. For a GitHub design, choose whether to download the pinned files again or select a local checkout at that revision.

This pilot keeps one SCAD design open alongside the suite project. It supports literal file references. Dynamic paths and nested repositories may require a prepared local folder. The built-in generators still use the existing project format.

## Design a label with a bin or case

- In **Bins**, select **Snap labels** and turn on **Make a label with this bin**. Enter text or select a symbol. **Add to queue** includes the matching label for each socket. Direct export saves the bin alone.
- In **Cases**, enable **Slide-in label**. Select **Hardware** or **Fastener symbol** to create a fitted nameplate. Select **Inspect** to review it or **Edit in Labels** to open the full editor.

## Make a label and check its fit

1. Open **Labels** and create or select a label. Use **Library** to import or save JSON backups. Choose **Current label**, **Checked**, or **All labels**. Set **Print surface** to override the saved designs for preview, export, and queued copies. Choose **Saved surfaces** to use each design's own setting.
2. For flush markings, use **Export > 3MF** and check the material assignments and prime tower. For a single embossed or recessed label, use **Export > STL**. The STL contains one copy even when the quantity is higher.
3. Set **Gap** to space labels on exported plates. This setting stays on this computer. The print queue repacks copies at 4 mm spacing.
4. Select **Sockets & test fits**. Set **Width** to match the label in Gridfinity units. A 1 U label is 36 mm wide. Print a socket test fit and check the latch before printing a batch. Use the negative volume as a subtraction tool in CAD. If the label sits loosely, try **Label spacer** and set **Thickness** to one printable layer.
5. Select **Open in slicer**, choose an app and save the 3MF locally. Desktop looks in standard installation folders. If the app is missing, open the saved file manually. The slicer can use its own online services.

## Design an HF bin

1. In **Bins**, open **System** and choose the case. HF medium uses a height of 49.25 mm for the new revision and 46.25 mm for the old revision. HF large uses 94 mm. Select the same HF case to resume its design. Choosing another HF case starts a fresh HF bin. Select **Undo** to restore the previous design.
2. Set the footprint and compartment counts. Select a label type and choose whether to share the shelf or repeat it by row, column, or compartment.
3. Expand **Case fit and walls** to adjust pitch, clearance, wall and floor thickness, and rim dimensions. Walls can be 0.8–2.4 mm and the floor 1–2.4 mm. Check the fit of one bin before printing a batch.
4. Select **Add to queue** to include the design alongside other HF or Gridfinity bins.

## Plan an HF case

1. Open **Planner** and select your case under **Layout system**. If a layout already contains bins, save a copy before you select **Clear layout**.
2. Use the 10 × 4 grid and the two 2 × 2 front corners beside the handle. If an older layout extends beyond the grid, select **Repack into HF case**. If the bins don’t fit, the original layout stays intact.
3. In **3D**, select a cell to add a bin or select a bin to edit it. Choose **Move**, then select its new back-left cell. In **Split** or **Layout**, drag across empty cells in the grid to draw a bin. Move a bin beside the handle to turn it 90° without changing its print dimensions. **Swap cell counts** changes the bin dimensions because HF cells have different widths and depths.
4. Select **3D** to inspect the fit. Select **Add to queue** to add all bins to the current queue.

## Plan a Gridfinity drawer

1. Select **Planner** and enter the inside width and depth in millimeters. Set the height for new bins and select **Apply size**. Under **Half cells (21 mm)**, select any combination of edges. The shaded border reserves space around the 42 mm bin grid.
2. In **3D**, select a cell to add a bin or select a bin to edit it. Choose **Move**, then select its new back-left cell. In **Split** or **Layout**, drag across empty cells in the grid to draw a bin. Drag an existing bin to move it. Hover over a bin and select **Customize** to edit its pockets, shelf, and dividers, or **Delete** to remove it. Names identify bins in the plan and do not create printed labels.
3. To customize a bin, select **Copy to bin designer**. After editing, return to **Planner**, select the original bin, and choose **Replace with current bin**. To add a separate copy, select **Add current**.
4. Select **Fit grid to bins** to change the drawer dimensions to a suggested grid of up to 12 × 12 cells. The suggestions keep bin settings and orientations. Use **Undo** to restore the measured dimensions.
5. Select **3D** to inspect the bins. Select **Add to queue** to add the entire layout to the existing print queue. Select **Save as** to keep the drawer and queue in one project.

## Match a drawer and baseplate

Select **Use layout** in Baseplates or **Use baseplate** in Planner. Each action copies the current Gridfinity dimensions, alignment and reserved borders once. Apply pending dimensions first. If the new grid would displace a bin, Planner keeps the original layout. Half cells reserve 21 mm of solid border on the baseplate.

## Design an SBC enclosure

Select **SBC cases** and choose a board and output. Add expansion layers for clearance and optional port openings. Use the open assembly for inspection. Choose the base, lid, or both halves to export or queue a print.

Open **SBC cases** and select **Download** to get the pinned SBC Case Builder and SBC Model Framework revisions from GitHub (about 35 MiB). Desktop verifies the library before saving it in local app data for offline use. To use an existing library, select **Choose boards.zip…** or set `MWB_SBC_ARCHIVE` to its path. Projects store design settings separately from the library.

## Plan linear and panel cuts

Open **Cut optimizer**. Select **Linear** or **Panel** on the toolbar. Use **Parts** and **Stock** to edit the list, and **Setup** for units, blade kerf, trim and cutting options. Each plan keeps its own settings. To include an example in the project, select **Add to project** or edit the example.

In **Parts**, select **+** beside a stock group to add a part. Click a cell to edit it. Press Enter or Tab to apply the value, or Esc to cancel. Drag a part number to another stock heading or use the **Stock** dropdown below the list. The part inherits the material and thickness from its stock. Linear parts also inherit the profile width. For panels, select the grain icon to choose length, width, or either direction.

Older plans and imported lists group parts automatically when exactly one stock row matches. Use **Choose stock** to resolve missing or ambiguous matches. Reassign linked parts before removing their stock. To add more of the same stock, increase **Qty**. **Duplicate** creates a separate stock row and keeps assigned parts with the original. Save an `.mwb` file or export **Linked plan JSON** to keep explicit assignments. **Web JSON without links** keeps material and dimensions and lets the web optimizer match stock.

Select **Print both** to save a single HTML report with stock quantities, diagrams, cut sequences and offcuts for both plans. Open the file and select **Print or save as PDF**. JSON exports apply to the active plan. **Setup > Remove plan** removes just that plan.

## Prepare a print queue

1. Select **Add to queue** to capture the current bin design. Later edits leave the queued copy unchanged. Adding an identical design increases its quantity.
2. Open **Print queue** and set the number of copies. A batch can contain up to 576 bins. Select a printer or use the default 330 × 320 × 325 mm build volume.
3. Review each plate with **Previous** and **Next**. The queue reserves 4 mm between bins and 5 mm at each edge. The X2D preset reserves 25.5 mm on the left.
4. Select **Export > 3MF · All plates** for a project of up to 36 plates with separate bin instances and a generic PLA profile. Select **Export > 3MF · Current plate** to preserve part and material assignments on one plate. Use **Export > ZIP · Separate files** for individual designs and a copy list, even if the bins exceed the usable bed. Check the printer, filament, orientation, placement, and clearances in your slicer. OrcaSlicer can recenter the group on each plate.
5. Select **Save as** to keep the current bin, printer, and queue together. The app recalculates placement when you reopen the project.

Select the workspace icon below the title bar to switch tools. The toolbar changes with your selection. Your work stays open when you switch. Use the gear in the title bar to open **Settings**. Under **Appearance**, choose **System**, **Light**, or **Dark**.

Choose **SCAD Editor** in the workspace menu or launch with `--scad`. The File menu now acts on SCAD files. For standalone SCAD, run `cargo run --locked -p makerworkbox-scad-native` from the SCAD checkout. Pass a project folder or a script after `--` to open it directly. The standalone app keeps its own preferences and recent projects.

## Build on Windows

1. From the repository root, run `git submodule update --init --recursive apps/cad/source` to check out the matching SCAD revision.
2. Install the build prerequisites in the [SCAD guide](../apps/cad/source/README.md).
3. Run these commands from this directory. The first build needs network access to fetch dependencies and the Manifold source.

```powershell
. ../apps/cad/source/tools/env.ps1
cargo build --locked
cargo test --locked
node printer-models.mjs
cargo clippy --locked --all-targets --no-deps -- -D warnings
cargo run --locked
```

## Work with an MCP client

Configure your local MCP client to start the desktop executable over standard input and output. Use `--mcp` for a scratch bin or `--mcp --cuts` for a scratch cabinet project. Each session opens a new window and exposes tools for the starting tab only. Ordinary launches leave MCP off.

The client can read and edit the scratch design and receive images of the work area. Check where your client sends data before using it with private work. Select **Disconnect MCP** to stop access. Saving or opening a project, selecting a cut project to import, or leaving the starting tab ends access. The client can't select files or export them.

### Bins

Opening the printer dialog pauses MCP requests. Cancel to resume access. Applying printer settings or leaving **Bins** disconnects MCP.

1. Call `inspect_bin` and read the bin and revision.
2. Call `edit_bin` with the complete bin and that revision. For example, set `width` and `columns` to 3.
3. Call `inspect_bin` until the returned revision is ready. Stop after 10 seconds if rendering fails.
4. Call `screenshot` with that revision to see the workbench. Call `undo` with the current revision to revert the latest edit, including a manual change.

Run `node verify-mcp.mjs` after building to exercise the protocol in a fresh window. The test writes the cropped viewport to `target/agent-bin.png`.

### Cuts

1. Call `inspect_cuts`. Read `revision`, `cuts.job`, and `cuts.plan`. Dimensions are in millimeters, even when the UI displays inches.
2. Call `edit_cuts` with the revision and the complete job. Omit `choice` to use the first plan. Check `cuts.plan.unplaced` for parts that didn't fit.
3. Call `view_cut` with the current revision, `page`, and optional `step`. All indexes start at zero. For example, use `page: 1` and `step: 0` to highlight the first cut on the second sheet. Changing the view preserves the revision and undo history.
4. Call `inspect_cuts` until `ready` is true. Stop after 10 seconds. Call `screenshot` with that revision to capture the plan. To revert the latest design edit, call `undo` with the current revision.

Run `node verify-mcp.mjs --cuts` after building. The test saves the plan image to `target/agent-cuts.png`.

## Verify the default fixture

Run the following commands from this directory with a new output folder.

```powershell
$folder = "target/smoke-$([guid]::NewGuid())"
cargo run --locked -- --smoke $folder
./verify-bin.ps1 $folder
```

Inspect `bin.png` and reopen `bin.mwb`. The verifier checks the 3MF package, units, object count, dimensions, face count, directed edges, and material count.

For the eight-bin fixture, add `--queue` to the smoke command and `-Queue` to the verifier command. Run `./verify-plates.ps1 $folder` to check both plates in `plates.3mf` and the copy list in `parts.zip`. To check relative placement after a slicer export, pass the re-exported files to the verifier with `-RoundTrip`.

The initial Windows comparison used a 2 × 3 × 4 U bin with no dividers or mounting features. Both the web WASM generator and native engine produced 6,800 triangles with bounds of 83.5 × 125.5 × 31.74 mm.
