# Training & Exercises Architecture

This plan replaces the three static text-only lessons in [training.rs](../../src/app/training.rs) and [layout/training.rs](../../src/app/layout/training.rs) with a modular, procedural, self-evaluated practice system built on Aglaia's existing architecture.

> **Out of scope:** Cookbook is deliberately left out of this plan. It will be redesigned separately as a Rust-docs-style reference screen (brush list on the left, illustrated guide page on the right), accessible from both the editor and home screen.

---

## 1. Core Design Principles

1. **Self-evaluation over automated grading.** Every drill shares one loop:
   ```text
   Generate (seed) -> Study (optional timer) -> Draw -> Compare (reveal / ghost overlay) -> Next
   ```
   Instead of brittle stroke-scoring logic, the drill renders the exact mathematical solution on top of (or beside) the artist's marks. Errors in tilt, foreshortening, ellipse degree, proportion, and shadow placement become immediately obvious.
2. **Infinite procedural variety, zero bundled assets.** Exercises generate geometry deterministically from a `u64` seed and paint with `masonry::imaging::Painter` + `kurbo` — the same zero-asset approach already used in [cookbook/diagrams.rs](../../src/app/layout/cookbook/diagrams.rs).
3. **One shell, thin drill modules.** Timers, sprint progress, seed management, compare opacity, reference placement, tool controls, and hub cards live once in shared code. Each exercise module only defines its settings, deterministic generator, reference painter, and solution painter.
4. **Character-art first.** Presets favor forms that transfer directly to characters (ribcage/pelvis boxes, planar head blocks, bent 2-segment limbs, light-to-shadow solvers, clean hair/lineart sweeps, contrapposto armatures).
5. **Follow [CODE_TASTE.md](../CODE_TASTE.md).** One responsibility per module, explicit enum dispatch instead of trait-object indirection, prose/labels in [resources/en/ui.txt](../../resources/en/ui.txt), stable IDs separate from display strings, zero I/O in view construction, and zero idle redraws.

---

## 2. Foundation Reuse & Required Changes

Training builds directly on Aglaia's existing `EditorScreen`, `CanvasView`, `Document`, `Painter`, and `ui.txt` catalog. Only a few focused additions are needed:

| Area | Existing Foundation | Required Change |
|---|---|---|
| Isolated drawing surface | `App::practice: Option<Practice>` already owns its own `EditorScreen`, document, camera, and undo stack ([training.rs](../../src/app/training.rs#L51)). | Keep this ownership model. Replace `lesson: &'static Lesson` with `drill: DrillState` + `session: DrillSession`. |
| On-canvas guides & ghost overlay | `CanvasView::content` renders artwork, selection outline, handles, and stroke previews with `Painter` ([canvas_view.rs](../../src/app/screens/editor_screen/canvas_view.rs#L53)). | Add an optional document-space overlay hook (enum/closure or `&PracticeOverlay`) drawn inside the camera clip after the artwork — keeps pan, zoom, and rotation locked to the exercise geometry. |
| Value check | `CanvasView::content` already accepts `value_check: bool`. | Pass `practice.value_check` through instead of hardcoding `false` in [layout/training.rs](../../src/app/layout/training.rs#L114). |
| Training commands | `App::training_command` currently restricts commands to Brush, Eraser, Hand, Stabilize, Smaller/Larger, Fit, Undo/Redo, Save ([training.rs](../../src/app/training.rs#L109)). | Allow horizontal mirror/flip, value check, color/swatch selection (for value drills), and drill shortcuts (`Compare`, `Reroll`, `Next`, `ClearSheet`, `ContinueOnCanvas`). |
| Countdown timer | App uses `xilem::view::worker` for background I/O ([app/mod.rs](../../src/app/mod.rs#L252)); no periodic UI tick exists today. | Mount a lightweight `tokio::time::interval` (e.g., `250 ms` or `1 s` coarse display ticks) via Xilem `task` **only** while `page == Page::Training` and a timed phase (`Study` / `Draw`) is actively running and unpaused. Unmount completely when `Free`, `Paused`, `Compare`, or outside Training so idle CPU and redraws stay zero. |
| Text localization | [layout/training.rs](../../src/app/layout/training.rs) still uses hardcoded English strings. | Move all new Training hub, chrome, and drill labels into [resources/en/ui.txt](../../resources/en/ui.txt). |
| Hub & chrome layout | Current UI uses a 3-card row plus both a top bar and a 50 px bottom bar. | Replace with a scrollable hub grid (live `Painter` thumbnails) and a single slim top strip + collapsible `Setup` popover + compact tool rail to maximize canvas height. |

---

## 3. Memory & Lifetime Architecture

Exercises should **not** live inside the active project's editor document, and they should **not** stay resident in memory when the user is painting on the main canvas.

### Ownership Rules
1. **Strict isolation from the main canvas.** `App::editor` and `App::practice` remain separate. Opening Training never adds hidden layers, guides, or undo entries to the artist's open artwork.
2. **Allocate on start, drop on exit.** `App::practice` stays `None` on Home, Settings, and Canvas. Exiting Training (after optional `Save copy`) sets `self.practice = None`, immediately dropping the practice `Document`, its tiles, its undo history, its `EditorScreen` render cache (`Images`), and the drill instance.
3. **Reuse one sheet across a sprint.** Clicking `Next` inside a drill or sprint clears/resets the existing `Practice` sheet rather than allocating a second `EditorScreen` or keeping completed sheets around in a `Vec`. (If a future "Sprint recap" strip is ever wanted, store tiny downsampled thumbnails only on opt-in.)
4. **Pure vector drill state (bytes, not megabytes).** Generated `Instance` structs store compact geometry parameters (floats, `Point`, `Vec3`, seed `u64`, settings copy) — typically **< 2 KiB** per drill, zero decoded PNGs, zero persistent offscreen bitmaps.
5. **Bounded undo + sparse tiles.**
   - Aglaia's raster layer uses sparse `128 × 128 × 4` tiles (`TILE_BYTES = 64 KiB` in [layer.rs](../../src/document/layer.rs#L20)). Empty regions stay zero bytes (or 4-byte `Tile::Solid`).
   - At the current practice sheet size (`1600 × 1136`), a worst-case *100% painted* layer is `13 × 9 = 117` tiles ≈ **7.3 MiB**. Typical line/form drills touch 10–30 tiles ≈ **0.6–1.9 MiB**.
   - Prefer a single layer per practice sheet (with optional dedicated `Clear sheet` reset that drops painted tiles and trims undo history).
   - Keep `Document` dimensions modest and fixed per drill preset (e.g. `1600 × 1136`, or `1280 × 1280` for centered 3D studies) instead of inheriting giant print-sized project canvases.
6. **Zero memoization leaks.** Any `memoize` key for a drill thumbnail or reference card depends only on `(drill_kind, seed, settings_hash, theme_palette)` — no growing global caches.
7. **Zero idle redraws.** When the timer is inactive, paused, or finished, no tick tasks run and `CanvasView` only repaints on pointer/zoom/UI state changes. When `Study` or `Draw` timers run, tick the timer widget independently of the document render cache so the raster scene is **not** recomposited just to decrement `0:08` -> `0:07`.

### Promoting a Practice Sheet to Canvas
Because `Practice` already holds a real `EditorScreen` and `Document`, turning a strong warm-up sketch into a full painting requires **no pixel copying or conversion**:

1. **Action (`Continue on Canvas`):** distinct from `Save copy` (which archives a snapshot under `Training/` and keeps practicing). `Continue on Canvas` exits Training and opens that exact sheet in the full editor (layers, colors, brushes, transform, export, timelapse).
2. **Protect open artwork first:** if `App::editor` currently has unsaved changes, route through the existing unsaved-changes confirmation flow (`Save / Discard / Cancel`) before replacing it. Never silently clobber an open project.
3. **Move ownership, drop drill state:** move `practice.editor` into `App::editor` (preserving tiles, camera, and undo stack), set `self.practice = None`, clear any previous project save target so the next save creates a fresh file, reset editor-only transients (e.g. `hex_edit`, `layer_ui.last_click`, active drill overlay/timer), and switch `self.page = Page::Canvas`.
4. **No leaked guides:** procedural references and `Compare` overlays stay purely in `Practice` and vanish on promotion, leaving a clean normal `Document`. (Optionally, a later enhancement can offer *"Bake prompt as underlayer"* if artists want to keep construction lines as a separate muted layer.)
5. **Activity/save accounting:** mark the promoted document as unsaved (if it has marks and wasn't already saved) and do not reuse the previous project's file path.

### Memory Budget Target (Active Drill)
| Component | Typical | Worst Case | Released on Exit? |
|---|---|---|---|
| Drill `Instance` + `Settings` | `< 2 KiB` | `< 8 KiB` | Yes |
| Practice `Document` (sparse tiles, 1 layer) | `0.6–2 MiB` | `~7.3 MiB` | Yes |
| Practice undo history | `0.5–4 MiB` | Capped by session undo budget | Yes |
| `CanvasView` render cache (`Images`) | Viewport-sized | Viewport-sized | Yes |
| Inactive Training (when on Canvas/Home) | **0 B** | **0 B** | N/A |

---

## 4. Module Layout

Keep it small and discoverable under `src/app/training/` (split out from the single `src/app/training.rs` file) and `src/app/layout/training/`:

```text
src/app/training/
  mod.rs              # Practice struct, App hooks, drill lifecycle (start/next/clear/save/exit)
  session.rs          # DrillSession: seed, RNG helper, Phase state machine, Sprint counter, Compare state
  math3d.rs           # Small projection, camera, Vec3/Mat3, primitive & directional-light helpers
  drills/
    mod.rs            # DrillKind enum, DrillState enum, DrillSpec metadata, exhaustive dispatch
    boxes.rs          # Cubes, stacked torso pair, planar head block
    head_landmarks.rs # Loomis / Asaro-lite head tilt & feature lines
    ellipses.rs       # Foreshortened quads, cylinders, 2-segment bent limbs
    shadows.rs        # Wireframe form + light arrow -> terminator & cast shadow reveal
    values.rs         # 2 / 3 / 5-value grouping + value-ratio check
    lines.rs          # Ghosted dot pairs, 3-pt curves, superimposed re-trace
    contours.rs       # Organic tube/bean silhouettes -> wrapped 3D contour mesh
    negative_space.rs # Asymmetric silhouettes & proportion sighting
    gesture.rs        # Procedural contrapposto armature sprints
    brush_control.rs  # Taper, pressure & opacity control ribbons

src/app/layout/training/
  mod.rs              # Page router: Hub vs Active drill + Review/Save dialogs
  hub.rs              # Category filters + responsive grid of live-drawn drill cards
  shell.rs            # Shared top strip, Setup popover, Compare bar, tool rail, Reference card
  widgets.rs          # Shared small UI widgets (PhaseTimer, SeedChip, ToggleGroup, SwatchStrip)
```

---

## 5. Shared Drill Contract (No `dyn` Boilerplate)

Use closed enums (`DrillKind`, `DrillSettings`, `DrillState`) so every match is compiler-checked and zero-allocation. Each drill module implements the same focused set of pure functions:

| Responsibility | Signature Shape | Notes |
|---|---|---|
| Metadata | `pub const SPEC: DrillSpec` | Stable `id` (for stats/keys), `ui.txt` title/summary keys, `DrillCategory`, default canvas size, default `Placement` (`CornerRef`, `SplitSide`, or `OnCanvas`), supported `DrillMode` flags (`Copy`, `Flash`, `Solve`). |
| Thumbnail | `pub fn paint_thumb(p: &mut Painter<'_, S>, rect: Rect, palette: Palette)` | Draws a crisp themed vector preview for the hub grid. |
| Generation | `pub fn generate(seed: u64, settings: Settings) -> Instance` | Pure, deterministic (`seed` reproduces the exact exercise for tests and sharing). |
| Reference | `pub fn paint_reference(p: &mut Painter<'_, S>, rect: Rect, inst: &Instance, palette: Palette)` | Shown during `Study` and `Copy` modes (hidden during `Draw` in `Memory Flash` mode). |
| Solution / Compare | `pub fn paint_solution(p: &mut Painter<'_, S>, rect: Rect, inst: &Instance, opts: CompareOptions, palette: Palette)` | Shown when `Compare` is active; respects overlay opacity and drill-specific reveal toggles (e.g. vanishing rays, minor axis, cast shadow). |
| Drill Controls | `pub fn controls(settings: Settings) -> impl WidgetView<App>` | Populates **only** the drill-specific section inside the shared `Setup` popover. |
| Optional Swatches | `pub fn palette(inst: &Instance) -> Option<&[[u8; 4]]>` | Used by value/notan drills to expose locked swatches in the shared tool rail. |

---

## 6. Shared State Machine & Modifiers

`DrillSession` lives in `src/app/training/session.rs` and owns everything shared across drills:

- **Deterministic RNG:** tiny embedded `SplitMix64` (no extra crate) seeded from a monotonically varied seed or user reroll, ensuring identical results across platforms and tests.
- **Modes (`DrillMode`):**
  - `Copy` — reference remains visible while drawing.
  - `Flash` — reference shows during `Study`, hides automatically when `Draw` begins, reveals on `Compare`.
  - `Solve` — partial prompt only (e.g. wireframe + light arrow, or blank head silhouette); full solution reveals on `Compare`.
- **Phases (`DrillPhase`):**
  ```text
  Study (remaining) -> Draw (remaining or Infinite) -> Compare
  ```
  Users can pause, skip `Study` straight to `Draw`, peek during `Flash` (counted honestly in the subtle phase indicator if desired, never punitive), or toggle `Compare` at any time.
- **Compare Options (`CompareOptions`):**
  - `Mode`: `Hidden` | `SideBySide` | `GhostOverlay` (drawn in document space over the artist's marks).
  - `opacity: f32` (default `0.45`, adjustable `0.15–1.0`).
  - `show_construction: bool` (horizon/VP rays, minor axes, spine/action lines).
- **Sprint Settings:** `count: Option<u8>` (`None` = endless, or `3` / `5` / `10` auto-numbered rounds).
- **Reference Placement:** `SplitSide` (dedicated side panel), `CornerRef` (compact card pinned over empty surround), or `OnCanvas` (prompt drawn directly inside `CanvasView` document coordinates).

---

## 7. Shared UI Components

To prevent copy-pasting layout code across ten drills, all chrome is built from shared widgets in `src/app/layout/training/`:

- **`TopStrip`** (single slim bar, ~42 px — replaces both the old top bar and 50 px bottom bar):
  `[<- Drills]` | Drill title + round (`2 / 5`) | `PhaseTimer` pill (`STUDY 0:08`, `DRAW 1:24`, or `FREE`) | `[Setup v]` `[Compare]` `[Next ->]`
- **`SetupPopover`** (collapsed while drawing to keep the canvas huge):
  Shared modifiers (`Mode`, `Study time`, `Draw time`, `Sprint`, `Compare mode & opacity`, `Seed` reroll) + separator + the active drill's `controls()`.
- **`ToolRail`** (compact vertical strip beside the canvas):
  `Brush`, `Eraser`, `Size -/+`, `SwatchStrip` (only when the drill provides locked swatches), `Flip H`, `Value Check`, `Undo`, `Redo`, `Fit`, `Clear sheet`, `Save copy`, `Continue on Canvas`.
- **`PhaseTimer`** — displays current phase + mm:ss, subtle color shift in final 5 seconds, click to pause/resume.
- **`RefCard`** — shared framed container for `SplitSide` / `CornerRef` references with subtle phase border and `Peek` action during `Flash` mode.
- **`ThumbCard`** — hub grid card combining live `Painter` thumbnail, title, concise summary, mode badges (`Copy` / `Flash` / `Solve`), and character-art focus tag.
- **`SeedChip`** — displays short hex seed with one-click reroll (and optional copy for replaying a tough pose).
- **`ToggleGroup<T>`** — small segmented pill picker reused for `1pt/2pt/3pt`, `2/3/5 values`, `Study 5/10/20s`, etc.

### Keyboard & Stylus Loop
| Key | Action |
|---|---|
| `Space` / `Tab` | Toggle `Compare` overlay (without leaving stylus position) |
| `R` | Reroll seed |
| `Enter` | Advance `Study -> Draw`, or `Draw/Compare -> Next` |
| `M` | Mirror / Flip canvas horizontally |
| `G` | Toggle `Value Check` (grayscale luminance check) |
| `Ctrl+Shift+Backspace` | Clear sheet |
| `Esc` | Close `Setup` popover / pause timer / exit drill prompt |

---

## 8. Shared `math3d.rs` Scope

Keep `math3d.rs` intentionally tiny (~150–250 lines) — just enough for clean, crisp vector construction diagrams and solid lighting:
- `Vec3`, `Mat3` (yaw/pitch/roll rotation from Euler angles or axis-angle), dot/cross/normalize.
- `Camera` (position/distance, FOV -> perspective projection to 2D `Rect`, plus orthographic fallback when FOV is near zero).
- Horizon line and vanishing-point computation (`x/y/z` axis rays with safe handling for parallel/off-screen VPs).
- Simple primitives: box vertices/edges/faces, oriented cylinder rings, sphere silhouette + great circles, plane quad, ground plane.
- Directional light helper: Lambertian dot product, terminator classification (front-facing vs back-facing vs silhouette), and ray-to-ground-plane cast shadow projection.
- Painter's-algorithm face sorting (more than enough for 1–5 convex primitives).

**No general mesh loader, no shader pipeline, no external math crate.**

---

## 9. Phased Rollout

1. **Phase 0 — Foundation & Vertical Slice (`boxes.rs`)**
   - Split `src/app/training.rs` into `src/app/training/` + `src/app/layout/training/`.
   - Add `CanvasView` optional overlay hook + `value_check` pass-through + mirror/clear/compare commands.
   - Add conditional timer tick (active only during timed `Study`/`Draw` phases).
   - Ship `hub.rs`, `shell.rs`, `widgets.rs`, `math3d.rs`, and [boxes.md](boxes.md). Validate ergonomics on tablet.
2. **Phase 1 — High-Impact Character Form**
   - Add [head-landmarks.md](head-landmarks.md) and [ellipses.md](ellipses.md) (reusing `math3d.rs`).
3. **Phase 2 — Lighting & Value**
   - Add [shadows.md](shadows.md) and [values.md](values.md) (reusing `math3d.rs` light math + `value_check` + `SwatchStrip`).
4. **Phase 3 — 2D Control, Flow & Sighting**
   - Add [lines.md](lines.md), [contours.md](contours.md), [negative-space.md](negative-space.md), and [gesture.md](gesture.md).
5. **Phase 4 — Aglaia-Specific & Extensions**
   - Add [brush-control.md](brush-control.md).
   - Optional later: user-selected local image folder for timed reference sprints.

---

## 10. Exercise Specs Index

| Exercise | Focus | Uses `math3d.rs` | Primary Character-Art Payoff |
|---|---|---|---|
| [boxes.md](boxes.md) | 3D construction & foreshortening | Yes | Ribcage, pelvis, planar head, hands, low/high camera angles |
| [head-landmarks.md](head-landmarks.md) | Head tilt & feature wrap | Yes | Faces from any yaw/pitch/roll without drifting features |
| [ellipses.md](ellipses.md) | Foreshortened planes, cylinders & limbs | Yes | Arms, thighs, bent foreshortened limbs, cuffs, belts, glasses |
| [shadows.md](shadows.md) | Light-to-shadow reasoning | Yes | Cel-shading & graphic core/cast shadows from imagination |
| [values.md](values.md) | Big value grouping & notan | Yes | Clean readability instead of muddy midtones |
| [lines.md](lines.md) | Line confidence & curves | No | Confident lineart, hair sweeps, clean contours |
| [contours.md](contours.md) | Cross-contour surface wrapping | Yes | Folds, hair masses, rounded limbs instead of flat shapes |
| [negative-space.md](negative-space.md) | Angles, ratios & silhouette gaps | No | Proportions, lopsided faces, dynamic pose silhouettes |
| [gesture.md](gesture.md) | Timed flow & contrapposto | Yes | Lively poses, weight balance, opposite shoulder/hip tilt |
| [brush-control.md](brush-control.md) | Pressure, taper & opacity control | No | Intentional line weight and tablet pen mastery in Aglaia |
