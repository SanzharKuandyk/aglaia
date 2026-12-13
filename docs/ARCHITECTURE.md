# Architecture

Insomnia is one Rust desktop application. The important boundary separates editable artwork from the view of that artwork. Closing a panel, changing zoom or switching pages must leave a drawing and its undo history intact.

## Ownership

| Owner | Responsibility |
| --- | --- |
| `document` | Artwork and compositing rules. The frame defines the export area. Sparse raster tiles, editable vector paths and placed images keep their native representations. |
| `editor` and `brush` | A session owns an open document, active tool, gestures and reversible edits. Brushes turn ordered samples into marks. |
| `window` and `app` | Translate platform input into editor operations. Xilem views present state. Keep pointer capture, transient feedback and animation near the widget. |
| `render` | Project artwork through the camera. Cache reusable drawing work and invalidate it by content and view changes. |
| `workspace` and `config` | Isolate I/O and file compatibility. Resolve validated defaults and overrides before interaction. |

## Contracts

- **Input.** Keep position, pressure and release order even when batching events. Show progress during a gesture. Commit once on completion and discard on cancel.
- **Display.** Document coordinates survive pan, rotation and zoom. Downsample premultiplied colors for previews. Check tile seams and fine textures at fractional scales. Export from original data.
- **Edits.** Describe changes in document terms. Apply the same reversible change for undo and replay. Budget retained history separately from disposable render caches.
- **Workers.** Snapshot only the inputs needed. Validate the destination before installing a result. Preserve the open document on failure and acknowledge only the revision actually saved.
- **Performance.** Keep decoding, filesystem work and whole-document scans out of pointer handlers. Measure dispatch, scene construction and presentation separately. Check cold starts and slow frames alongside averages.

Use [the coding guide](../IMPLEMENTATION_APPROACH/CODE_TASTE.md) for implementation conventions and checks.
