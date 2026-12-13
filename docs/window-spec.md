# Insomnia windows and interaction states

[Workspace](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=3-740) · [Home](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=1-598) · [Brush output](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=5-3449) · [Windows](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=3-2780) · [Training](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=6-7460)

## How to review

Start at Illustration in the Workspace prototype. Click the left rail, size control in the footer, brush menu, mixer, layer plus, History, Quick keys or Files. Choose Canvas inside a tool example to return. The gallery below the main frame shows each active tool, its context strip, the affected artwork and the exit action. Training has its own prototype on page 05. The Line confidence example compresses the middle tasks into one transition. These are representative states. Drawing, command capture, custom brush creation and storage run in the native app. The heatmap data and portrait in Figma are examples.

## Shell

The starting window is 1280 × 800 logical pixels. The minimum is 520 × 560. Home, Canvas and Training are destinations, not destructive document operations. Ctrl+1, Ctrl+2 and Ctrl+3 preserve the open drawing. At the narrowest width use Home or Ctrl+3 to reach Training. The active tab, tool and layer use a lighter surface with the current theme accent. Save state stays visible with a dirty drawing.

- The tool rail stays 42 px wide. Keep the header for destinations, files and workspace controls. Keep the document dimensions in the footer. Use the disk to save, the image icon for Reference and the keyboard for Quick keys. Put tool options in the 34 px contextual strip. Size and Opacity use 28 px sliders. The label, track and centered 48 px numeric field share a row. In compact controls the track moves below the label, leaving the full field clickable. Hover and keyboard focus highlight the thumb. The value stays visible while drawing. Keep units visible at narrow widths. The right end holds Undo, Redo and History icons in fixed positions. Open the clock to see the full edit names. The 27 px footer holds tool, layer, temporary overrides, selection and camera controls. Use 12–13 px text for controls, 19–21 px for dialog headings.
- The dock defaults to 208 px. Set `dock_width_px` in [editor.txt](editor.example.txt) to a width between 176 and 240 px. At 1280 × 800, the default leaves 1030 px for the drawing surface. Layers has a separate header and scrolls above its bottom controls. L hides it. Comma then L temporarily swaps sides. The stack icon in Layers collapses color and brush controls for more rows. Tab hides the rail, dock, tool strip, reference and footer. Escape leaves focus mode. Below 850 px the dock overlays the drawing and starts closed. Below 680 px width use shorter controls. Below 680 px height shorten the brush shelf.
- [Edit layout](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=17-13090) opens from Layout or comma then W. The green preview protects the artwork. Choose Color, Brushes or Layers, highlighted in amber. Drag a highlighted panel onto another panel, drag the panel names in the controls, or use Up and Down to swap them. Switch the dock side and set its width. Set the wheel size, brush rows or minimum layer rows. Auto follows window height. Give the layout a name and choose Save & apply. Prev and Next preview up to 16 named layouts plus Default. Apply switches layouts. Esc discards the preview.
- Esc first cancels a shortcut capture, pending sequence or live gesture. It dismisses the current modal when there is no capture. While a PNG reference is loading wait for the worker. Hiding an export dialog allows the export to finish. Keyboard events in form fields do not paint or invoke editing commands.
- The brush diameter ring scales with zoom. Its diameter describes the full brush envelope. Pressure and texture determine the actual pixels. Tiny marks use the crosshair. Hover repaints the pointer overlay without a document mutation.
- The first brush is Pencil at 8 px and 85% opacity. The dock shows six pencil strokes at 1280 × 800 and two rows in a short window. Arrows cycle Pencil, Ink, Paint, Shade, Hair, Dry, Mine and Quick. Click a family name to open that filter in the library. Quick opens All. Click the page number to advance and wrap. Browsing preserves the current brush. The grid opens the library. Try [filtering to Hair](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=17-12437), choosing [Silk threads](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=17-12574) and [reopening the picker](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=17-12898). The dock follows the selected family and shows the page containing the chosen brush.

## [Editor settings](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=18-15071)

Open Settings from Home or press `Ctrl+,`. On a wide canvas use the sliders icon beside Quick keys. Pick Slate (default), Graphite, Iris or Sage. Set the canvas surround, black or white selection line, brush and eraser ring, and status bar independently. Reset display restores these five choices. Esc returns to Canvas. Pen & touch, Quick keys and Edit layout retain their own save actions.

The view updates immediately. Display choices never enter the document, export, history or practice data. The file worker replaces `display.v1` atomically and combines changes made during a write. If the file cannot be read, changes last for the session and the original file stays untouched. The optional sixth field stores the startup choice. Older five-field files default to Home. Reset display leaves startup alone.

### Startup and project navigation

Home opens first. Settings → On startup also offers New canvas (a blank 1600 × 1000 canvas) and Recent work (the first visible project). If there is no eligible project, stay on Home. Choosing another destination while settings load cancels automatic navigation.

Ctrl+S on a new drawing opens [Save project](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=23-34555). Once a destination is set, Ctrl+S updates it. [Files](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=6-10325) separates two destinations.

- **This PC** opens the Windows file picker. Save to PC creates an editable .insomnia file. Open .insomnia reads one. Selecting the title of a PC project opens Save As, leaving the old path in place when the name changes. Choose a fresh name to avoid a collision. The picker remembers the last directory for the current session. PC paths stay out of the library index. Export PNG → Browse selects a flattened output path. Confirm the background and click Export PNG.
- **Insomnia library** starts in the current library folder or the last one used. [Choose](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=23-34928) lists folders under the selected privacy setting. Type a new name to create one on save. Folders are one level deep under app data. Click the project title or choose Move on Home to rename or move a library file without discarding the editing history. An existing destination blocks the move. Standard projects and the old quick slot appear under Recent work. Choose a folder to filter, Hide to remove a row, or Hidden → Restore to bring it back. The Hidden view closes on focus loss.

During drawing, messages use the footer when visible. P opens the brush library. Escape restores the current tool and the mouse footprint at the current pointer position. A lifted stylus stays hidden until another pen event.

## Pointer and dock behavior

- [Home confirmation](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=25-36431) keeps the originating page mounted under the scrim. The user should still recognize the project list, current folder, and scroll position. Cancel returns to that view.
- Hold the middle mouse button and drag to pan the canvas or the reference under the pointer. The cursor closes into a hand. Releasing the button returns to the drawing tool without making a mark or sampling a color.
- [Image transform](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=22-34201) uses a move cursor inside the image, a directional resize cursor on each corner and a grab cursor on the rotation handle. The projected diagonal determines the cursor, including after a mirror or camera rotation. Scale stays proportional.
- [Blend](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=25-35741) displays the active mode and opens a list with a checkmark. Normal uses the original colors. Multiply darkens underlying color and Screen lightens it. Select a mode directly or use the existing cycling shortcut. The padlock toggles layer protection independently.
- [Layer drag](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=25-36086) keeps the source under the pointer. Adjacent rows shift one slot over 120 ms using a cubic ease-out. The model changes on release. The eye stays a separate action. Drag within a row by fewer than three logical pixels to select without reordering.

## Numeric controls

[Control states in Figma](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=18-14568) cover normal, focused and numeric entry. The toolbar, Layers, brush constructor, pressure settings, mixer and layout editor use the same interaction.

- Drag across the track to set a value directly. Grabbing the thumb preserves the distance from its center. Drag the label horizontally for one step per three logical pixels. Hold Shift before dragging for one step per ten logical pixels, even on short tracks.
- Click the number, right-click the slider or press Enter on a focused slider. The field selects the current digits. Type or paste an integer. Enter, Tab or moving focus to another control commits the value, rounded to a valid step and clamped to the range. Escape cancels. An empty field preserves the previous value. Until entry opens, number keys stay available for shortcuts.
- Arrow keys move one step, Shift plus an arrow moves ten steps and Home or End goes to a limit. Layer opacity ranges from 0–100%, brush opacity from 1–100%, and size from 1–512 px. Size uses a cubic curve so half the rail covers 1–65 px. Label drags and numeric entry stay linear.

## Canvas state table

| Enter | During | Finish or recover |
|---|---|---|
| B brush, E eraser | [ and ] adjust only the active tool. The white brush ring and accent-colored eraser ring share a center. The raster eraser starts at 32 px with a hard round edge. On vector layers E removes paths and hides pixel size controls. | Release commits one edit. Esc rolls it back. Comma then B restores the active recipe size or configured eraser size. |
| U line, T rectangle, O ellipse | The three shape choices replace the brush menu. Drag previews the centerline or outline. | Release creates one stroke or one editable path. Raster selection clips the final stroke. |
| S rectangle select, Q lasso | Drag a single 1 px line in screen space. The lasso stays open until release, then uses even-odd coverage. | Release returns to Brush. Backspace clears selected pixels. Ctrl+D deselects. |
| Comma then O | Select covered pixels on the raster layer within the export frame. The outline shows the tight enclosing box. | Transparent gaps remain protected. A complexity guard leaves the old selection intact. |
| G fill | Switch Current layer or Visible layers in context, or use comma then G. Exact contiguous color matching includes alpha. | Click inside page or selection. The worker installs one undoable patch on the target. Use Visible layers to fill flats below closed ink paths. |
| I picker, hold D to sample | Sample the visible composite on paper. X swaps ink and secondary. | Sticky picker returns to Brush after one sample. A held picker returns to the previous tool. |
| F layer picker | Click painted artwork to choose the uppermost visible layer at the point. | A miss keeps the old layer. Esc or F cancels. A locked layer can be selected. |
| Ctrl+V on Canvas or Layers → Add → Paste image | Adds an Image layer above the selection and activates [Transform](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=22-34201) (A). Drag the body to move, a corner to scale uniformly about the opposite corner, or the circular handle to rotate. | Release commits one edit. Esc cancels a drag. Rasterize converts the layer to paintable pixels and is undoable. |
| Ctrl+Shift+V on Canvas | Replaces the floating reference. Drag its header to move it or its lower-right grip to resize. Pin locks the frame. | The reference belongs to the current workspace. It never enters artwork, edits, timelapse or exports. |
| A path editor | Tap a vector stroke and drag its box. Apply ink uses the current color, size and opacity. | Comma then A restyles. Backspace removes one selected path. Undo clears the transient path selection. |
| H hand, Ctrl+R rotate | Hold Space or R for temporary access. Wheel zooms at the pointer. | Release the key to restore the prior tool. M mirrors the view. 9 straightens. 0 fits. |
| Ctrl+Z, Ctrl+Shift+Z | The two curved arrows undo and redo edits. | Comma then H opens step history. Camera changes have no history entry. |

### Image storage and compatibility

Windows paste accepts a copied PNG or a standard 24/32-bit DIB, up to 8192 px per side and 8 Mi pixels total. Copy the image itself. The worker reads only on request. A failed paste leaves existing content intact. Normal text paste remains available in text fields.

New image layers fit within the export frame at up to original size. The native draft embeds straight-alpha RGBA8 pixels and the center, scale and rotation. Moving or scaling preserves the source. An older reader rejects the new layer tag. To share a draft with an older build, rasterize each image layer and save a copy. PNG exports flatten visible artwork with the current transforms.

## Dialog contract

The shared modal frame uses 20 px insets, 12 px corners, a dimmed backdrop and 32 px action buttons. Most forms use a 490 px width and size to content. Heights below are design references. Scrolling lists have bounded heights. The editor remains mounted. Actions below are defaults, with the comma leader followed by a second key. Error text belongs inside the active dialog or in the canvas status notice.

| Window | Enter | Height | Controls and result |
|---|---|---:|---|
| New document | Ctrl+N or Home → Custom | 390 | Name and dimensions. Reject invalid values without replacing the drawing. Home also offers Portrait, Square and Landscape. |
| Project replacement | New, open, overwrite or [close](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=17-13347) | Content | Center the card and name the unsaved work at risk. Cancel retains the drawing. Confirm only the requested operation. |
| Files | Ctrl+Shift+S | 446 | Choose a file on This PC or a project or template in the Insomnia library. Use template loads an untitled copy. Save template leaves the active project unchanged. |
| [Export PNG](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=23-35301) | Ctrl+Shift+E | 274 | Browse or enter an absolute .png path. White paper or transparent. Export the visible frame at native size. Existing names are protected. |
| Canvas & export frame | Footer size or Ctrl+Shift+R | 380 | Page or Infinite, preset, swap dimensions and anchor at current frame center or view center. Apply reframes without resampling. Undo restores the old frame. |
| [Brush library](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=6-9999) | P, current brush or grid | 576 or 504 | At 850 × 680 and above use a 780 px wide panel with a category rail and counts. Smaller windows use a 490 px panel with a filter strip. Nine live samples per page. The header keeps the active name and size visible when browsing other families. The selected card has a check, accent edge and base size when changed. Choosing a brush keeps the current ink. |
| Create brush | Ctrl+B or Create brush | Content | Name, twelve tips, Sample or Draw with Replay, diameter, opacity, hardness, pressure, grain, stabilization and Fast, Balanced or Fine spacing. Save adds a personal recipe. Cancel leaves the original intact. |
| [Quick keys](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=6-10157) | Ctrl+K | Content | Filter by command, shortcut or category. F2 or a keycap opens the recorder. Use + Macro to combine commands. |
| Pen & touch | Pressure icon or comma then P | Content | Width grows from 488 to 792 px. The graphs and pad expand vertically with the window. Navigate, Draw, As pen or Ignore. Optional touch rotation. Soft, Linear, Firm, Fixed or custom response. Live curve, raw traces and test pad. Apply saves locally. Cancel discards changes. |
| Color mixer | C or ink chip | 460 | Live RGB sliders and two hex readouts. Choose one of seven cool-to-warm variations. Store ink arms one replacement in the session palette. Swap exchanges the inks. Esc closes with live edits retained. |
| [Reference](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=6-4099) | Ctrl+I, reference icon or Change | 210 | Open a local still PNG or paste a copied image. On failure retain the previous image. The card starts at 290 × 304 px or 248 × 204 px in compact mode. Use Fit, wheel zoom, drag to pan or click to sample. Comma then R hides or restores. Remove drops it. |
| [Add layer](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=6-10403) | Layer plus or comma then T | 347 | Raster, pasted image, vector ink, shadows or lights. Insert above active. The two lighting presets start at Multiply 55% and Screen 65%. |
| Rename layer | Comma then N | 210 | Trim, validate 1–96 UTF-8 bytes and record one undoable edit. |
| History | Comma then H | 448 | Two columns, nearest edits first. Choosing a step travels through that step. A new edit clears the redo branch. |
| Timelapse | History → Timelapse | Up to 920 wide | Preview undo steps or choose Record to keep a separate chronological take for this canvas session. Stop freezes the take. Clear requires confirmation. Seek to an edit, choose Mark start, seek again and choose Skip range. Done discards preview settings and leaves a live recording running. |
| Delete project | Home → Delete | 490 wide | Confirm permanent deletion of one project or quick draft. The open canvas remains unsaved if its file was deleted. |
| Clear recent | Home → Clear recent | 490 wide | Confirm moving all listed projects to Hidden. Restore individual rows from Hidden. No project files are removed. |
| End practice or save copy | Training footer | 254 | Review marks and return, save an independent private project or discard the sheet. A failed save retains the temporary drawing. |

## Shortcuts and macros

Open Quick keys with Ctrl+K. Type to filter the active category by name or shortcut. Use the arrow keys or Ctrl+J and Ctrl+K to move. Page Up and Page Down skip a page. Enter runs the selected command. Click its keycaps or press F2 to change the binding. Ctrl+K itself stays available to reopen Quick keys.

- In the [recorder](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=18-23732), hold modifiers together for a chord such as Ctrl+Shift+J. Press subsequent keys separately. An arrow separates chords. A shortcut can have up to four chords. Enter applies, Undo key removes the last chord and Esc abandons the draft. Unbind frees the shortcut. Default restores that command's original shortcut when available.
- Two sequences can share a start, such as J J S and J J L. A complete shortcut cannot also start a longer shortcut. This lets a single key like E take effect immediately. An [assignment conflict](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=18-25092) leaves the old shortcut intact. While typing a sequence on Canvas, Esc or an unmatched chord cancels it. There is no typing deadline.
- For a shading preset, choose [New macro](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=18-24072), name it Soft shadows and add New shadow layer, Soft shadow and Brush opacity 35% in that order. Save & bind, then press J, J, S and Enter. Esc at the binding step leaves the saved macro available in Macros. Edit lets you rename, reorder, remove or add steps. Deletion requires confirmation.
- Up to 32 macros can each contain one to eight synchronous editor commands. They run once in order and stop on a reported error. Earlier edits keep their normal undo entries. Commands that open dialogs, require holding a key, write files or run another macro are excluded from the step picker.
- The existing `shortcuts.txt` file stores key assignments and macro definitions. Steps reference commands directly and built-in brush presets by name. A shortcut change never rewrites the steps. If the file is unreadable, changes stay in memory for this session.

## Linework and pressure

- Press P, choose Ink and try Contour at 6 px. Its stabilization starts at 65. Open the pressure icon or press comma then P on Canvas. The icon highlights on stylus input with pressure enabled. The source label describes the last drawing input. A tablet reported as a mouse cannot supply pen calibration samples.
- Draw three light-to-firm strokes on the test pad. Compare the amber input traces with the response curve in the theme accent and the raw → adjusted percentages. Choose Fit curve, test again, then Apply. Midpoint sets the output halfway to the chosen Full at threshold. Lower Full at to reach full strength with less force. Fixed sends full pressure. Linear restores the original response. Clear removes trials. Only the preferences are saved.
- Stroke smoothing reduces hand wobble by filtering the path of the pen. Drag its slider in the brush strip or press Z to cycle through 35, 65, 90 and off. Start at 35 for sketching and 65 for long curves. Try 90 for a very steady pull. This introduces more lag. Off follows raw positions. Release always reaches the actual endpoint. The key also works in a training sheet.
- W returns to the previous brush. Switching keeps each brush’s working diameter and stabilization in memory. Use Ctrl+B and Save brush for a persistent variant. Quick keeps six stable slots across pages by default. A new brush replaces the least recently selected one.
- In [Create brush](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=11-11621), Sample draws one pressure ramp. Draw accepts your strokes. Change a setting and select Replay to replace the pad with your last stroke using those settings. Replay accepts up to 512 input samples. Longer marks stay visible without a replay action. Clear removes the test marks. The project, undo buffer and activity totals remain unchanged.
- [Pen & touch](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=11-10627) defaults to Navigate. A recognized pen draws with the active tool, even in Navigate or Ignore. One finger pans. Two fingers translate, zoom and optionally rotate around their midpoint. If the pen pans, draw on the test pad and check Last input. For Touch, choose [As pen](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=19-26389), test again and Apply. This treats touch as a single stylus and disables finger gestures. It cannot supply missing pressure data. Return to Navigate to re-enable finger gestures. In Draw, a second contact cancels the ongoing stroke. Ignore suppresses raw touch on the canvas. Device gestures and wheel zoom can arrive separately. A reported eraser end temporarily erases. A pen secondary click samples ink. Settings apply to all devices.
- [Stroke trials](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter?node-id=11-11583) show the same simulated pressure trace through seven real presets. For hair, shape the mass with Hair lock, follow the curves with Silk threads and place Broken shine on a light layer. Reserve isolated Lash flick marks for lashes or tips. Compare Velvet pencil and Broken pastel at 100% zoom to judge the grain.

## Character workflow

1. Open a portrait or character template. Pin a reference and block proportions with Pencil. Flip the view regularly. Reduce sketch opacity before linework.
2. Use Ink nib or Contour on raster for pressure-varying lines. Choose a vector layer with comma then V for paths you expect to reposition. Current vectors use a uniform width per path. Protect finished inks with comma then K.
3. Create a raster layer below inks. Drag a layer name, grip or thumbnail into position and release to record one reorder. Esc cancels the drag. Ctrl+[ and Ctrl+] move one position. V toggles visibility, Ctrl+J duplicates the active layer and Delete removes it. Fill closed regions using Visible layers. For open contours use a lasso. Comma then D locks transparent pixels for recoloring flats.
4. Select the silhouette with comma then O. Add Shadows with comma then S. Use Cel shadow to separate light from dark, Contact shade for occlusion, Soft shadow for gradients. Add Lights with comma then I. Reserve Rim light for narrow accents and Light bloom for soft transitions. Comma then M cycles Normal, Multiply and Screen. The presets are starting values. No automatic subject detection runs.
5. Save the editable .insomnia project. Export a PNG for delivery. Keep a layered master if you expect revisions. JPEG, PSD, CLIP and OpenRaster interchange remain future work.

## Activity and training

Home conceals the current canvas preview until Reveal. Hidden and private projects have no Reveal action. Private projects and templates stay out of Recent work. Privacy here only controls display. Files are unencrypted. A year grid uses local dates, Monday first, starting with the first drawing made in this build. Each committed brush, erase, shape or bucket gesture counts once. Failed edits, selection, undo, redo, navigation and idle time contribute zero. Daily totals include private work without identifying it. The legend thresholds are 0, 1, 25, 100 and 250 marks. Training marks are also reported separately.

The activity file contains one local date and two nonnegative counts per row. Writes are batched every 16 marks and at navigation, review and clean close. A crash can lose the last batch. On a malformed file retain the original and count the session in memory. The app never scans existing drawings to infer historical work.

Training offers Line confidence, Hair rhythm and Light & shadow. Each lesson has three prompts on one temporary sheet. Make a mark to advance. The app validates participation only. It does not assess artistic quality. Switching tabs retains the in-memory sheet. Ctrl+S in Training creates a separate named project in Private / Training on explicit confirmation. The original project and quick slot stay intact. Ending a lesson keeps its contribution to activity.

## Decisions for the next review

The performance presets board remains a proposal. Editor settings and Pen & touch are implemented. Trial three density levels, separate settings per physical pen and document-specific memory estimates. Require recorded pressure ramps, pen-up continuity, left-handed layouts and keyboard access at minimum window size before enabling defaults. Keep the published palette, layer model and brush definitions compatible when experimenting with these controls.
