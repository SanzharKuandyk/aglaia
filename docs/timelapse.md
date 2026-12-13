# Reviewing a drawing

Open History → Record to begin at the current drawing. Close the dialog to keep drawing. REC in the status bar indicates the recording is live. Open History → Timelapse to review it. Stop freezes the take, so later drawing will not appear. Clear asks for confirmation before freeing the take. A new canvas starts with recording off.

Play advances by one edit every 125 ms. Drag Edit to inspect an exact step. To cut a section from playback, choose Mark start, move to the other end and choose Skip range. Both endpoints count. Repeat for more cuts. Reset skips brings everything back. Manual seeking still exposes the original steps for inspection.

Skipping a stroke hides its creation. If that stroke remains in the finished drawing, later frames will still contain it. A skip is unsuitable for redacting private content.

## Current scope

`Session::replay` creates an isolated working document and a reversible list of edits on demand. Pixel tiles and vector paths share immutable storage with the editor. `Replay::seek` applies each intervening change in either direction. It never walks the live undo stack or changes the saved revision. There is no per-stroke screen recording or timer while painting.

With recording off, the starting frame is the oldest state still reachable through Undo. With recording on, the take begins when Record is pressed. Each committed edit contributes its inverse patch. Undo and redo contribute their own patches after exchange. That preserves the chronological path through discarded branches even when undo evicts earlier edits. A single merged opacity drag counts as one edit. Individual pen samples, reference windows, the cursor and camera movements are excluded.

The separate `timelapse_mib` budget defaults to 512 MiB and grows on demand. It charges each edit for the entry plus estimated patch storage. A tile can share its pixels with undo, while allocator overhead, the frozen end document and preview memory are separate. This is a retention policy, not a process memory limit. The first edit that would exceed the budget stops recording at the preceding frame. REC full signals this condition. Earlier frames stay playable.

Closing the preview drops its skips. Closing or replacing the drawing drops the recording, even after saving. The current document format contains the artwork only.

## Extending playback

Keep frame selection separate from frame production. The current `Timeline` stores a playhead, a skip mask and a pending range. `Preview` supplies a working document and a camera for that frame. Animation would supply drawing frames with explicit durations and independent layer exposure. A future exporter should consume the same included frame sequence as playback and render the document frame at a fixed output resolution.

Cross-session recording would need opt-in storage. Start with checkpoints and ordered edit records written by a bounded worker. Set a disk budget, signal gaps to the user and verify recovery from an interrupted write. Persist skip ranges separately from the source edits. Private work should require an explicit recording choice before writing any history to disk.

## Canvas navigation

Hold Ctrl+Space before touching the canvas. Drag right to zoom in, left to zoom out. Each 180 logical pixels doubles or halves the zoom around the initial contact. Rebind **Hold and drag to zoom** in Quick keys for a tablet button that emits a keystroke. The existing = and - shortcuts zoom in steps.

Brush and eraser sizes now reach 512 px. Vector erasers continue to remove whole paths. A vector path wider than 255 px uses a zero escape byte followed by its little-endian width. Readers from before this change reject paths wider than 128 px. Raster pixel data is unchanged.
