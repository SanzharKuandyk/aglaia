# Editor interaction and performance review

## Reproduce

Run these commands from the repository root with the locked dependencies already available. All the fixtures use synthetic documents. The native input harness mounts the real Xilem tree without creating an OS window.

```powershell
cargo test --frozen
cargo test --frozen timed_native_drags -- --ignored --nocapture
cargo test --frozen render_workspace_offscreen -- --ignored
```

The last command renders the UI into `target/insomnia-ui` at 520 × 560, 1280 × 800, and 2560 × 1600 at 150% scaling. It needs a GPU adapter. The picker tests feed simulated results into the real request handler and round-trip a temporary project through the worker. They never open the system dialog.

## What the timings cover

A local Windows run of `timed_native_drags` used a 1280 × 800 logical window, an initially blank drawing and twelve synthetic frames per case. The table reports median CPU time per frame including input dispatch, view updates and scene recording. It excludes the Windows input queue, actual GPU rendering and presentation. A short run is useful for identifying where to measure next. It cannot establish tail latency during a long illustration session.

| Tool | 16 moves per frame | 128 moves per frame |
| --- | ---: | ---: |
| Brush, 16 px | 0.50 ms | 1.76 ms |
| Brush, 96 px | 0.67 ms | 2.35 ms |
| Pan | 0.39 ms | 1.63 ms |
| Eraser, 128 px | 0.51 ms | 2.15 ms |
| Lasso | 0.38 ms | 1.61 ms |
| Box selection | 0.35 ms | 1.62 ms |

- For the small brush, mean time inside pointer dispatch grew from 0.19 to 1.35 ms. Mean redraw stayed near 0.2 ms. At a high event rate, reducing work per event is worth measuring before changing the renderer. One box-selection frame took 7.03 ms at 128 moves. Repeat with a longer sample before assigning a cause.
- 128 hover events produced zero App rebuilds. A brush switch took 1.02 ms, the first brush library open took 3.64 ms and the second took 2.32 ms. This harness starts without the normal asynchronous tool restore. It exercises the cold preview path.
- A 1–2 ms CPU target for common interactions is useful. A 120 Hz screen has an 8.33 ms frame interval. One missed presentation can be noticeable even when CPU work finishes quickly. Measure pen input to display separately.

## Confirmed issues and fixes

| Area | Cause | Invariant to preserve |
| --- | --- | --- |
| Cursor | Covering the surface cleared the cached position. Dismissing a dialog can restore hover without a motion event. | Use the current window point on the cursor query and transform it into widget coordinates. Preserve pen-lift behavior. |
| Status and artwork | The default toast changed hit testing. An unrelated view rebuild re-recorded the artwork. | Keep feedback in the visible footer. Cache the idle artwork by document, revision, camera, preferences and object selection. Keep cursor state separate. Live gestures, active selections and practice still redraw conservatively. |
| Layer previews | A document-wide revision invalidated all thumbnails. Placed-image sampling inverted the same matrix for every output pixel. | Use a per-layer content epoch plus document and frame identity. Advance it on a committed stroke and each exchange that changes content. Compute the inverse once per thumbnail. |
| Brush library | A cold card could wait for background sampling under the same initialization lock. | Warm built-in previews after tool restore. Render outside the lock on the worker. A rare race can do duplicate work. A cold miss can still sample synchronously. |
| Drag and scroll | A swap breaks intermediate layer order. Generic pointer widgets consumed wheel input even when they ignored zoom. | Preview insertion on movement. Commit one reversible insertion on release. Use swap only for layout panels. Only zoomable surfaces consume wheel events. |
| Undo memory | Recounting every retained change on each edit could revisit large detached vector layers repeatedly. | Charge the incoming history entry, account for the changed inverse on undo and redo, and subtract discarded entries. The existing estimate counts payloads, including shared data, and differs from process memory. |

## Dragging and motion

The pinned Xilem checkout already provides the necessary primitives. Masonry delivers [animation frames](https://github.com/linebender/xilem/blob/f554cd3/masonry_core/src/core/widget.rs) and [widget transforms](https://github.com/linebender/xilem/blob/f554cd3/masonry_core/src/core/contexts.rs). [Understory event state](https://github.com/forest-rs/understory/tree/main/understory_event_state) also provides drag tracking. Its input is precomputed pointer and target information. Adding a second gesture manager would duplicate pointer capture here. No additional dependency is required.

- `app/layout/layer_drag.rs` converts a window-space movement into a proposed insertion index. The captured row follows the pointer directly. A layer's document index increases upwards, while screen coordinates increase downwards.
- `app/widgets/slide.rs` moves the neighboring rows by one slot. Retargeting starts from the current interpolated offset. A frame only changes the widget transform. No tick enters the App message queue. A drop resets offsets because the stack now owns the final positions. Escape leaves the stack alone.
- `app/widgets/handles.rs` defines image handles once. The pointer widget uses projected geometry for hover. The gesture uses the same hit test in document space and keeps its chosen mode until release. Middle mouse starts a pan gesture directly without changing the selected tool.
- `app/widgets/backdrop.rs` keeps the page mounted but disables interaction when a modal is open. The scrim is a separate visual layer. Replacing the page with a blank widget would discard scroll state and force another layout on close.

Run `cargo test --frozen app::layout::tests::geometry` to check that animation ticks and transform hover cause zero application rebuilds. The drag test also checks a neighboring row at an intermediate position and counts artwork scene builds. These are work-count checks. Measuring displayed smoothness still requires frame pacing data on the target device.

## Remaining risks in priority order

1. **Input dispatch and first paint.** In `app/widgets/pointer_area.rs`, benchmark high-rate packets with coalesced samples and long, textured strokes. Record event count, packet length, slowest frame and p95/p99. Keep all pressure samples and preserve release ordering. If first open still stalls, give preview misses a placeholder and a completion event keyed by the brush recipe. Track the first visible stroke separately from opening the library.
2. **Worker ownership.** `app/mod.rs` loads startup settings and the Home catalog before draining one job queue. A slow catalog or a modal picker can delay unrelated writes. `app/files.rs` infers foreground completion by excluding a list of background replies. Replace this with explicit foreground job IDs and a document generation on document-changing replies. Separate picker and preference work from ordered document writes. Test a late completion after switching documents and a close while writes are pending.
3. **Large sparse canvases.** `render/mod.rs` scans every raster tile to find visible ones and looks up a layer for each retained image. Benchmark the same viewport with increasing offscreen tile counts and layer counts. Compare bounded column ranges in the existing ordered tile map and a single layer lookup per group. Keep the offscreen edge and reduced-zoom hatching tests as acceptance gates.
4. **Large layer stacks.** The inspector builds every row inside a scrolling portal. Measure list construction at the current 32-layer limit before increasing it. If needed, mount the visible interval plus a small margin and keep the captured source alive while scrolling. Dragging currently has no automatic edge scroll. Use the move commands or scroll the stack between moves.

## Manual checks outside the harness

Use a disposable drawing and choose a new Windows folder, cancel the picker, reopen it, save a project and reopen the project. Verify focus returns to the canvas. Try a pen hover after dismissing the brush library, then draw through the point where a notice used to appear. Capture Windows input and presentation timings if a hitch remains. The automated checks do not operate a physical tablet or the Windows dialog.
