# Feature direction

These are planned improvements unless marked **available**. They work independently across painting styles. Type names describe suggested implementation boundaries. Impact estimates reflect how often a feature could save a repeated manual step.

## Color and reuse

**Color palette extraction & named palettes · 10/10.** Extract a palette from the current painting (visible canvas or active layer), a floating reference, an imported/pasted image, a file, a selection, or checked layers. Let artists see every color already used in the piece and build reusable character sheets. Use an optional crop to exclude unwanted areas. Pasting into a palette must leave the document alone.

- A `PaletteSource` identifies the input and bounds. Sample an immutable snapshot on a worker. Ignore transparent pixels, optionally exclude paper and merge similar colors in OKLab. Choose real source pixels for swatches. Reserve room for rare accents so a small detail survives a large neutral background.
- A `Palette` owns ordered swatches, pins and optional named groups. Map the seven quick slots to stable swatch IDs. Open the full palette beside the pointer, drag to reorder and refresh explicitly without disturbing pins. Save locally to the project or explicitly share across projects. Discard stale extraction results.

**Shadow and light ramps · 9/10.** Step between dark, base and light colors without reopening the picker. Store editable stops relative to a base swatch. Allow independent warm and cool shifts, constrain output to displayable colors and distinguish generated stops from sampled ones.

## Regions and layers

**Reference layers · available.** Select a layer and toggle the flag beside Blend. Each marked row keeps its flag. On a writable raster layer choose Fill. Click its source or press comma then G to cycle to Reference layers. Only visible marked layers with positive opacity supply boundaries. Locking their pixels is fine. Floating images stay separate. Flagged drafts use `INSOMN04`. Unflagged drafts retain `INSOMN03`.

| Feature | Artist interaction | Implementation direction |
| --- | --- | --- |
| Smart flat coloring · available | Tap or enclose regions beneath imperfect outlines. | Fill mask with adjustable gap closure, expansion under ink, tolerance and Enclose mode. Bounded to frame or selection. |
| Clipping groups · available | Paint texture or light inside a base silhouette. | Link clipped children to the unclipped base below. Mask the group's composite by base alpha once in preview and export. |
| Lasso fill · available | Draw a closed shape to paint, shade root-to-tip with a directional gradient, or cut in one gesture. | Anti-aliased 4× subscanline polygon fill/gradient/cut inside Fill → Lasso fill, respecting selection and alpha lock with live preview and one atomic undo step. |
| Material selection · 9 | Select matching painted areas, locally or across disjoint islands. | Derive a mask from a sampled color, tolerance and connectivity. Save named masks independently of layer names. |
| Lighting variations · 8 | Compare alternatives without duplicating the artwork. | Store named sets of layer visibility, opacity and blend overrides. Preview temporarily and restore the prior state on cancel. Handle deleted layers. |

## Drawing and finishing

| Feature | Artist interaction | Implementation direction |
| --- | --- | --- |
| Vector ink correction · 9 | Drag a bend, taper an end or thicken part of a stroke. | Store width along path length. Invalidate affected bounds and share the outline evaluator across display, picking and export. Read legacy widths as constant. |
| Intersection eraser · 9 | Tap an overshoot to remove just the segment between crossings. | Query nearby paths, sort intersections along the target and split while preserving width and style. Preview the cut before committing. |
| Value inspection · available | Toggle grayscale value check on the canvas. | Luminance overlay on the composited preview without altering document colors, picker or export. |
| Edge control · 9 | Soften a transition while keeping the adjacent contour crisp. | Sample a padded neighborhood across tile edges. Blend premultiplied colors from a stable source and limit writes to brush coverage. |
| Gradient maps · available | Recolor values with preset or custom gradient ramps. | Live Finish preview with luminance LUT shared cleanly with commit and undo. |
| Multi-strand brush · available | Paint hair, grass or fibers with pressure-controlled separation and 3D ribbon twist. | Continuous Hermite ribbons (`Lock`, `Silk`, `Rake`, `ShadeRibbon`) vary fiber cohesion with pressure (heavy press merges into a clump; light flick splits into airy wisps) and foreshorten smoothly around tight curves. |
| Multi-layer Liquify · 9 | Push, pinch, expand, twirl or reconstruct a silhouette live across one layer, a clipped group or visible raster layers. | Accumulate a sparse tile-backed inverse displacement field (`dx, dy`), resample originals once with bilinear filtering for live preview, and commit one atomic multi-layer `Change::MultiPixels` undo patch. |
| Adjustable symmetry · 8 | Position and rotate an axis, then draw mirrored marks. | Reflect samples in document space before stamping. Preserve pressure, deduplicate on-axis marks and undo both sides together. |
| Reference board · 8 | Arrange, zoom and sample multiple pinned images. | Give each card its own transform. Share decoded images, bound preview memory and keep references out of export and public recents. |
| Composition navigator · 8 | Judge the whole drawing while zoomed in and drag to navigate. | Cache a reduced composite by artwork revision. Project the viewport through the inverse camera. Panning updates only the overlay. |
