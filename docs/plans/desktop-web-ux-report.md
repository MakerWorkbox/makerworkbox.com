# Maker Workbox desktop and web UX report

December 28, 2026. Goal: make the desktop and web apps work better **as a pair**.

Compared with [Gridfinity Layout Tool](https://gridfinitylayouttool.com/designer), [CutList Evo](https://cutlistevo.com/app), [SolidCraft](https://app.solidcraft.io/) and the current [makerworkbox.com](https://makerworkbox.com/).

## Verdict

Each app is good alone. The pair is weak: projects cannot move between them, desktop saving is minimal, and the same tool looks and reads differently in each. Fix saving and project transfer before more visual polish.

## Ranked summary

Size is a relative guess: S, M or L.

| Rank | Priority | Suggestion | Applies to | Size |
|---:|---|---|---|:-:|
| 1 | P0 | Add a real Save, standard shortcuts and a clear saved state | Desktop | S |
| 2 | P0 | Recheck three visible defects from the December 26 screenshots | Desktop | S |
| 3 | P0 | Open web backups and design links on desktop | Both | M |
| 4 | P1 | Add recent projects, open `.mwb` from Explorer, and crash recovery | Desktop | M |
| 5 | P1 | Add "Continue in desktop" to the web Projects dialog | Web | S |
| 6 | P1 | Put the web cut list and drawing side by side | Web | L |
| 7 | P1 | Agree on one set of names, colors and button positions | Both | M |
| 8 | P1 | Link the cut drawing to the parts table | Both | M |
| 9 | P2 | Search tools, settings and commands from anywhere | Both | M |
| 10 | P2 | Click part of a model to edit its settings | Both | L |
| 11 | P2 | Collapse settings sections to a one-line summary | Both | M |
| 12 | P2 | Show filament, cost and time estimates on desktop | Desktop | M |
| 13 | P2 | Add a cut-away view | Both | M |
| 14 | P2 | Move web Planner bin settings beside the grid | Web | M |
| 15 | P3 | Give the phone layout more model space | Web | S |
| 16 | P3 | Finish the small consistency fixes | Both | S |

P0: before the next desktop release. P1: next. P2: worthwhile improvements. P3: polish.

## P0: before the next desktop release

### 1. Add a real Save

**Now.** The File menu has only **Open project…** and **Save project as…** (`desktop/src/shell.rs`, `project_bar`). `Desktop::save` in `desktop/src/main.rs` opens a file dialog every time. I found no suite-level Ctrl+S, Ctrl+O, Ctrl+Z or Ctrl+Y handling. The shared SCAD editor does handle Ctrl+S and Ctrl+O.

**Change**
- Remember the project path. **Save** writes to it; **Save as…** asks for a new one.
- Support Ctrl+S, Ctrl+Shift+S, Ctrl+O, Ctrl+Z and Ctrl+Y in every workspace. Text fields and the SCAD editor keep their own undo.
- Show the project name with "Saved" or "Unsaved changes" in the title bar.
- Replace the Yes/No discard prompt with **Save**, **Discard** and **Cancel**.

**Done when** a saved project can be edited and saved again with Ctrl+S and no dialog, in every workspace.

**Reference.** SolidCraft lists Save, Save As and Recover with their shortcuts. Gridfinity Layout Tool shows a saved tick.

### 2. Recheck three visible defects

These come from the December 26 screenshots. Newer commits may already fix them.

- **`desktop-1080p/24-libraries.png`:** names run into descriptions and the **Add** buttons do not line up.
- **`compact/19-scad.png`:** the printer button and **Add to queue** are not visible.
- **`desktop-1080p/16-panels.png` and `18-sheet.png`:** some numbered cuts have no badge on the drawing. Label every cut, use leader lines where space is tight, or say that some are hidden.

**Done when** new screenshots at the same sizes show all three resolved.

### 3. Open web backups and design links on desktop

**Now.** The web Projects dialog writes a `makerworkbox/1` JSON backup and copies `#design=` links (`apps/dashboard/projects.js`). Desktop's **Open project** accepts only `.mwb`, and nothing under `apps/` mentions `.mwb`. Cut JSON, label backups and CSV move separately. The [desktop PRD](makerworkbox-desktop-prd.md) already asks for web backup import; I found no implementation.

**Change**
- Accept a web backup in **Open project**. If it holds several projects, let the user choose.
- Accept a pasted design link.
- Before opening, list what will come across and what will not, such as queued print files.
- Always create a new unsaved project. Never overwrite the open one.
- Validate size, version and content as strictly as the web restore does.

**Done when** a web project with a layout, a bin, a baseplate, labels and a cut list opens on desktop with matching dimensions, and every omission is listed.

**Later.** Consider desktop-to-web export only after this works. Do not start with two-way sync.

## P1: next

### 4. Recent projects, Explorer opening and recovery

**Now.** I found no recent list, autosave or recovery in `desktop/src`. `main` does not treat a `.mwb` path on the command line as a file to open, so an Explorer association would not work yet. Closing the window does check for unsaved changes, and project saves are staged through a temporary file. Keep both.

**Change**
- Show recent projects on Home with name, tool and date.
- Open a `.mwb` file passed at launch, then register the file type in the installer.
- Save a recovery copy after edits. Offer it after an unclean exit.

**Done when** ending the process during an edit and restarting offers the work back.

### 5. "Continue in desktop"

**Now.** I found no mention of the Maker Workbox desktop app in the web source outside the SCAD editor.

**Change**
- Add **Continue in desktop** to the web Projects dialog. It downloads one project and says how to open it.
- Offer the desktop download in the same place, once a public release exists.
- State the difference plainly: the web needs no installation; desktop keeps projects as files.

**Done when** a new user can move one project to desktop without outside instructions. Depends on 3.

### 6. Web cut list and drawing side by side

**Now.** On the live site at 1600 × 900, settings, statistics, tabs, material colors, layout comparison and per-sheet settings sit above the drawing. After **Optimize layout**, the first sheet starts below the visible area. The new web screenshot keeps the same stacked form. Desktop shows parts, drawing and cut sequence on one screen.

**Change**
- On wide windows, put parts, stock and setup on the left, with the drawing and cut sequence on the right.
- Move layout comparison into the drawing toolbar.
- Collapse setup to one line after optimizing.
- Use compact rows like the desktop table.

**Done when** the parts table and a whole optimized sheet are both visible at 1600 × 900 without scrolling.

### 7. One vocabulary and look

| Item | Web | Desktop | Suggestion |
|---|---|---|---|
| Sheet cutting | 2D sheets | Panel | Sheets |
| Main action | Optimize layout | Optimize | Optimize |
| SCAD tool | SCAD / SCAD Editor | SCAD Editor | SCAD Editor |
| Default model color | Teal | Gold | Choose one |
| Reuse report | % unused | % used and m² waste | % used, then waste area |
| Sample cabinet | Inch-based, grouped parts | Metric, separate parts | Same file in both |

- Keep the main action at the top right of the workspace. Desktop's **Optimize** is currently at the left of the drawing.
- Keep navigation native: tabs on a wide web page, the dropdown on desktop.
- Check the new nine-tab web header at 1366 and 1600 pixels wide. I saw it only at 1920.

**Done when** screenshots of the same project in both apps use the same names, sample and model color.

### 8. Link the cut drawing to the table

**Now.** Selecting a desktop part outlines it on the drawing, which works well. Clicking the drawing opens the enlarged view (`desktop/src/cuts/ui/diagram.rs`), so it does not take you to the part's row.

**Change**
- Clicking a part selects and reveals its row. Use an **Expand** button or double-click to enlarge.
- Show size, position and rotation for the selected part.
- Add rulers along two edges of the sheet.
- Bring the same behavior to the web.

**Done when** selection works in both directions. **Reference:** CutList Evo's **Show in inputs** and rulers.

## P2: worthwhile improvements

### 9. Search everything
The SCAD editor already has a command list on Ctrl+Shift+P. Extend it to the suite: open a workspace, jump to a setting, run a command, open a recent project. Add a small settings filter above long control panels. **Done when** typing "magnet" takes you to magnet pockets.

### 10. Click the model to edit
Clicking a bin's floor, wall, lip or base should open the matching control section and highlight that area. Start with Gridfinity bins. **Reference:** Gridfinity Layout Tool selects the inside of a bin and opens **Interior**.

### 11. One-line section summaries
Let long sections collapse and show their values, such as "Interior · 2 × 3 · scoop". Start with cut setup, cases and baseplates. Keep short panels open.

### 12. Desktop print estimates
The web has filament, cost and time estimates under **Inspect** (`apps/dashboard/measure.js`). I found no equivalent on desktop. Reuse the calculation, show it beside "Fits build volume" and total it in the print queue. Label it approximate.

### 13. Cut-away view
Add a movable section plane with front, side and top choices to the shared viewport. It helps most with labels, inserts, cases and lids.

### 14. Web Planner
Bin settings sit below the grid as a mostly disabled form until a bin is selected. Put them in a side panel and show the drag instruction on the empty grid. The Planner bar also repeats Projects and printer links from the site header; keep one set.

## P3: polish

### 15. Phone layout
- Merge the two rows of actions above the bin model into one row and a menu.
- Enlarge the small icons in Labels.
- Keep the five-button bottom bar. It works better than SolidCraft's reduced desktop toolbar.

### 16. Small consistency fixes
- **Labels:** outline its options as in other workspaces.
- **"Preview":** use the word for either the pane or the render mode, not both.
- **SCAD console in small windows:** start it shorter than the code editor.
- **Dialogs and sliders:** increase tight padding and make slider tracks easier to see.

## Keep these

- **Range:** bins, cases, labels, cut lists and SCAD feed one print queue.
- **Desktop cut optimizer:** parts, drawing and cut sequence together.
- **Bin size grid:** faster than plus and minus buttons.
- **Build volume check:** visible before export.
- **Quiet start:** no tours, donation prompts or plan limits in the way.
- **Local-first storage:** no account needed.

## Do not copy

| Source | Avoid |
|---|---|
| Gridfinity Layout Tool | Tiny gray text, repeated AI buttons, community and donation prompts beside the work |
| CutList Evo | Two pop-ups before work starts, a third over the results, waste drawn brighter than parts |
| SolidCraft | A load of about 300 MB before use, notices covering the model, a desktop toolbar on phones |

Do not match any of them feature for feature, and do not force web and desktop into one identical layout.

## Suggested order

1. Items 1 and 2, as separate small changes.
2. Item 3, tested with real backups from the live site.
3. Items 4 and 5.
4. Item 7's names, color and sample, then items 6 and 8, so the web cut page is built once.
5. P2 by demand, starting with 9 and 12 because parts of both already exist.

## Earlier cut table concerns

The code now has a test that **Remove** follows the right part after Undo, and a test that typed values survive switching away. I read the tests but did not run them. I no longer consider these release blockers if the suite passes.

## Evidence and limits

- **Used live, briefly:** all four sites at 1600 × 900. Gridfinity Layout Tool, CutList Evo and SolidCraft also at 390 × 844. I ran one small CutList Evo job and opened one SolidCraft sample.
- **From screenshots:** our desktop and new web versions, captured December 26. Later changes may not appear.
- **From source at `2e54ae7`:** saving, opening, backup, shortcuts and cut selection. "I found no" means a text search found nothing.
- **Not done:** running our desktop app, trying a transfer, accessibility testing or user testing.
- **Judgment:** the ranking and sizes.
