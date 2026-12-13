# Feature direction

These are planned improvements unless marked **available**. They work independently across painting styles. Type names describe suggested implementation boundaries. Impact estimates reflect how often a feature could save a repeated manual step.

## Color and reuse

**Named palettes · 10/10.** Create a palette from a pasted image, file, floating reference, visible canvas, selection or checked layers. Use a crop to exclude unwanted areas. Offer original layer colors or a composite of the chosen layers in stack order. Pasting into the palette must leave the document alone.

- A `PaletteSource` identifies the input and bounds. Sample an immutable snapshot on a worker. Ignore transparent pixels, optionally exclude paper and merge similar colors in OKLab. Choose real source pixels for swatches. Reserve room for rare accents so a small detail survives a large neutral background.
- A `Palette` owns ordered swatches, pins and optional named groups. Map the seven quick slots to stable swatch IDs. Open the full palette beside the pointer, drag to reorder and refresh explicitly without disturbing pins. Save locally to the project or explicitly share across projects. Discard stale extraction results.

**Shadow and light ramps · 9/10.** Step between dark, base and light colors without reopening the picker. Store editable stops relative to a base swatch. Allow independent warm and cool shifts, constrain output to displayable colors and distinguish generated stops from sampled ones.

## Regions and layers

**Reference layers · available.** Select a layer and toggle the flag beside Blend. Each marked row keeps its flag. On a writable raster layer choose Fill. Click its source or press comma then G to cycle to Reference layers. Only visible marked layers with positive opacity supply boundaries. Locking their pixels is fine. Floating images stay separate. Flagged drafts use `INSOMN04`. Unflagged drafts retain `INSOMN03`.

| Feature | Artist interaction | Implementation direction |
| --- | --- | --- |
| Smart flat coloring · 10 | Tap or enclose regions beneath imperfect outlines. Preview leaks. | Extend the fill mask with adjustable gap closure and expansion under ink. Bound work to the frame or selection and preserve source pixels. |
| Clipping groups · 10 | Paint texture or light inside a base silhouette. | Link a group to a base layer by stable ID. Mask the group's composite by base alpha once. Share the rule between preview and export. |
| Lasso fill · 10 | Draw a closed shape to add or cut a hard shadow in one gesture. | Scan-convert the path to coverage, intersect with selection and alpha lock, then commit one tile patch. Cancel discards the preview. |
| Material selection · 9 | Select matching painted areas, locally or across disjoint islands. | Derive a mask from a sampled color, tolerance and connectivity. Save named masks independently of layer names. |
| Lighting variations · 8 | Compare alternatives without duplicating the artwork. | Store named sets of layer visibility, opacity and blend overrides. Preview temporarily and restore the prior state on cancel. Handle deleted layers. |

## Drawing and finishing

| Feature | Artist interaction | Implementation direction |
| --- | --- | --- |
| Vector ink correction · 9 | Drag a bend, taper an end or thicken part of a stroke. | Store width along path length. Invalidate affected bounds and share the outline evaluator across display, picking and export. Read legacy widths as constant. |
| Intersection eraser · 9 | Tap an overshoot to remove just the segment between crossings. | Query nearby paths, sort intersections along the target and split while preserving width and style. Preview the cut before committing. |
| Value inspection · 9 | Hold a shortcut for grayscale or a few value bands. | Transform the composited preview using luminance. Leave document colors, picker and export unchanged. |
| Edge control · 9 | Soften a transition while keeping the adjacent contour crisp. | Sample a padded neighborhood across tile edges. Blend premultiplied colors from a stable source and limit writes to brush coverage. |
| Gradient maps · 9 | Recolor a value study with an editable gradient. | Cache a luminance lookup table per set of stops. Apply as a masked, reversible adjustment shared by preview and export. |
| Multi-strand brush · 8 | Paint hair, grass or fibers with pressure-controlled separation. | Generate seeded offsets perpendicular to the stroke. Taper strands by distance and resample independently of event rate. |
| Liquify · 8 | Push, widen or shrink a silhouette with a live preview. | Accumulate a bounded displacement field. Sample original pixels once on apply and store changed tiles for undo. |
| Adjustable symmetry · 8 | Position and rotate an axis, then draw mirrored marks. | Reflect samples in document space before stamping. Preserve pressure, deduplicate on-axis marks and undo both sides together. |
| Reference board · 8 | Arrange, zoom and sample multiple pinned images. | Give each card its own transform. Share decoded images, bound preview memory and keep references out of export and public recents. |
| Composition navigator · 8 | Judge the whole drawing while zoomed in and drag to navigate. | Cache a reduced composite by artwork revision. Project the viewport through the inverse camera. Panning updates only the overlay. |
