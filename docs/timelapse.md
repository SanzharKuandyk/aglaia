# Reviewing a drawing

Open History → Timelapse. Play advances by one retained edit every 125 ms. Drag Edit to inspect an exact step. To cut a section from playback, choose Mark start, move to the other end and choose Skip range. Both endpoints count. Repeat for more cuts. Reset skips brings everything back. Manual seeking still exposes the original steps for inspection.

Skipping a stroke hides its creation. If that stroke remains in the finished drawing, later frames will still contain it. A skip is unsuitable for redacting private content.

## Current scope

`Session::replay` creates an isolated working document and a reversible list of edits on demand. Pixel tiles and vector paths share immutable storage with the editor. `Replay::seek` applies each intervening change in either direction. It never walks the live undo stack or changes the saved revision. There is no per-stroke screen recording or timer while painting.

The starting frame is the oldest state still reachable through Undo. Redo branches, discarded steps, individual pen samples, reference windows, the cursor and camera movements are excluded. The timeline closes with the preview. The current document format contains the artwork only.

## Extending playback

Keep frame selection separate from frame production. The current `Timeline` stores a playhead, a skip mask and a pending range. `Preview` supplies a working document and a camera for that frame. Animation would supply drawing frames with explicit durations and independent layer exposure. A future exporter should consume the same included frame sequence as playback and render the document frame at a fixed output resolution.

Full-session recording would need opt-in storage independent of undo eviction. Start with checkpoints and ordered edit records written by a bounded worker. Set a disk budget, signal gaps to the user and verify recovery from an interrupted write. Persist skip ranges separately from the source edits. Private work should require an explicit recording choice before writing any history to disk.

## Canvas navigation

Hold Ctrl+Space before touching the canvas. Drag right to zoom in, left to zoom out. Each 180 logical pixels doubles or halves the zoom around the initial contact. Rebind **Hold and drag to zoom** in Quick keys for a tablet button that emits a keystroke. The existing = and - shortcuts zoom in steps.

Brush and eraser sizes now reach 512 px. Vector erasers continue to remove whole paths. A vector path wider than 255 px uses a zero escape byte followed by its little-endian width. Readers from before this change reject paths wider than 128 px. Raster pixel data is unchanged.
