# Insomnia • a responsive illustration editor

Design target for the desktop app on branch `codex/instant-painter`. Read this as a build order and a set of contracts. Sections 1–7 preserve the design process and targets. Section 8 records the implementation. See [editor and window specification](window-spec.md) for current behavior. [Editable workspace and shortcuts](https://www.figma.com/design/DZ9BaWYpJ0yksaH9BJt7Zm/painter).

See [Rust conventions](rust-style.md) for import order and configuration rules. The [editor settings example](editor.example.txt) lists the defaults and accepted ranges.

## 1. The product decision

A person with an idea should be able to launch, put down a mark and keep drawing. A person returning to a sketch should press one key combination and resume. Optimize those two sequences before adding tools. Open directly on an empty 1600 × 1000 sheet with a hard round brush ready. Let New change the size. Keep the last draft one action away even if it is missing or damaged. No blocking gallery, directory scan, account, network, splash animation or plugin discovery on the launch path.

- Spend visual emphasis on the paper. Neutral surround, one mint accent for current tool, selection and keyboard focus. Artwork can be saturated. No glow on edges used to judge color.
- Give commands stable names and several entrances. A pen user can click every essential action. A keyboard user can search by verb, use a shortcut, or change it in place. Borrow discoverability and quick remapping from editor workflows. Never impose a modal editing language on drawing.
- Preserve input order. If the machine falls behind, present fewer frames, retain samples and always include the release position. One gesture produces one undo. A canceled stroke restores the pixels that preceded it.
- Keep state boring. One editable document and one viewport initially. Pay for extra sessions when there is a tab UI. Keep a single executable with ordinary Rust modules and a small number of explicit state transitions.
- Build the core first. Establish dependable drawing, selection, history and fast project switching before adding specialized tools. Character illustration drives the second pass. Prioritize clean inks, local color, value groups, silhouette protection, reference and short practice sessions. Defer animation, plugins, collaboration and proprietary interchange.

## 2. What the original tree tells us

| Evidence from main | Consequence | Decision |
|---|---|---|
| main.rs starts Xilem, app/layout.rs mounts both screens with indexed_stack | A blank menu and required fields precede the first mark. Both trees remain mounted | Start the editor immediately, construct New or Shortcuts on demand |
| AppRoot broadcasts every move, the callback discards it and PointerArea also reports movement | Redundant app actions cause unnecessary rebuilds | Root routes keys and focus. The canvas owns captured pointer events. Suppress idle moves when the OS draws the cursor |
| CanvasView creates a new Blob from a cloned Vec for the active layer on each rebuild | One 4096² RGBA layer copies 64 MiB per redraw, 3.75 GiB/s at 60 redraws/s before upload | Reuse immutable image identities, update only changed tiles, visit visible layers bottom to top |
| render calls center_on each time | Wheel zoom loses the anchor, panning cannot stick | Fit on first usable layout or explicit Fit. Preserve the center across resize and use one inverse for picking |
| Layer::new always stores 1, active layer is a u8, document ID is default, editor keeps a nil UUID and optional viewport | Stale targets and impossible combinations are representable | Own a Session and its camera together. Use a typed layer key. Derive the canvas size from the document |
| Edit::apply accepts EditContext while History supplies Document | Baseline cargo check fails at three calls. History is never owned by Session | Use one reversible change type with an explicit target and bounded history |
| Sample writes one black pixel per event, every release or cancel simply clears state | Gaps at speed, no erasing, no undo boundary | Connect samples, freeze tool parameters at down, make end and cancel distinct |
| Dimensions parse as NonZeroU32 then allocate eagerly | Large values can exhaust memory, invalid input silently fails | Validate sides, tile count, payload and name length. Surface failures inline and leave the current drawing intact |

## 3. Proposed boundaries and ownership

```text
src/main.rs                       event loop, top-level errors
    app/mod.rs                    App, window lifecycle, action routing, worker wiring
       layout.rs                  shell, panels, mode-specific views
       root.rs                    keyboard/focus adapter only
       widgets/pointer_area.rs    capture, pointer normalization, wheel units
       screens/editor_screen/     EditorScreen, gesture routing, CanvasView
       components/                reusable controls and New fields
    config/                       Command, bindings, validation, defaults
    editor/session/               Session, stroke transaction, History and Change
    document/                     Document, LayerId, Layer, TileKey and Tile
    brush/                        pure covered spans / rasterization
    render/                       visible tile traversal, Peniko and Imaging adapter
    workspace/                    draft codec, paths and crash-safe replacement
```

Dependency direction: app → editor → document and brush. Render reads document. Workspace reads an immutable snapshot and produces a validated document. Config describes actions without owning pixels or callbacks. The window thread alone mutates Session. No widget handles, locks, disk I/O or futures inside a stroke. Keep geometry as kurbo value types via the existing re-export. If another frontend ever needs the core, extract a library then. Do not preemptively create a workspace full of crates.

### Document and raster contract

Proposed signatures below specify responsibilities. Private implementation details can change under tests.

```rust
struct LayerId(u32);
struct TileKey { x: i32, y: i32 }
enum Tile { Solid([u8; 4]), Pixels(Arc<Vec<u8>>) }
enum LayerContent { Raster(BTreeMap<TileKey, Tile>), Vector(Vec<Arc<InkPath>>) }
struct Layer { id: LayerId, name: String, visible: bool, locked: bool, alpha_locked: bool,
               opacity: u8, blend: Blend, content: LayerContent }
struct Frame { x: i32, y: i32, infinite: bool }
struct Document { name: String, width: u32, height: u32, frame: Frame, layers: Vec<Layer> }
impl Document {
    fn new(name: String, width: u32, height: u32) -> Result<Self, &'static str>;
    fn layer(&self, id: LayerId) -> Option<&Layer>;
    fn sample(&self, x: i32, y: i32) -> [u8; 4];
}
```

- Maintain at least one layer, initially transparent. Paper is a view background. Layer order in storage runs bottom to top. Reverse only for the panel. Keep selection out of pixel storage. Issue unique IDs for live layers. Never target a pending operation by a list index after reordering.
- Use fixed 128 × 128 tiles initially. 64 KiB per allocated tile, zero pixel allocation for a blank page. A 4096² full layer has 1,024 tiles. Compare 64, 128 and 256 in release on the same replay before changing. A smaller tile wastes less history on little marks and costs more draw calls. Use a deterministic ordered map first. For dense documents profile row ranges or a grid of optional slots.
- RGBA8 straight alpha, sRGB channel values. Missing tile is transparent black. Coordinates are half-open. Address by integer division and remainder after bounds checks. Edge tiles are full-sized and clipped to the sheet. Erasing clears alpha and RGB. No allocating missing tiles for eraser misses. Prune fully transparent tiles after a change. Bound total resident tiles across all layers as well as history.
- First brush is opaque. For adjustable opacity compute source-over using premultiplied intermediates, convert to straight only at storage, special case zero alpha. Apply stroke opacity once through a per-stroke coverage mask to avoid dark beads. Treat layer opacity as a composite property. Test picker, display and export against the same reference pixels.

### Gesture and history contract

```rust
enum Tool { Brush, Eraser, Hand, Picker, Fill, Line, Rectangle, Ellipse, Select, Lasso, Object, Rotate }
enum Gesture { Idle, Pan(Point), Rotate(Point), Line(Tool, Point, Point), Select(Point, Point),
               Lasso(Vec<Point>), Ink(Vec<Point>), MovePath { start: Point, offset: Vec2 }, Suppressed }
struct Stroke { layer: LayerId, last: Option<Point>, brush: Brush, before: TilePatch }
type TilePatch = BTreeMap<TileKey, Option<Tile>>;
enum Change {
    Pixels { layer: LayerId, swap: TilePatch },
    Visibility(LayerId),
    // Insertion/removal stores index, selection and owned layer while detached.
}
impl Session {
    fn begin_pressure(&mut self, at: Point, pressure: f64) -> Result<(), &'static str>;
    fn input(&mut self, at: Point, pressure: f64, released: bool) -> Result<(), &'static str>;
    fn finish(&mut self);
    fn cancel(&mut self);
    fn undo(&mut self);
    fn redo(&mut self);
}
```

1. PointerArea sends local logical coordinates, button and scroll. Capture on primary press, suppress redundant idle moves. One captured pointer contributes normalized pressure. Batch coalesced motion in source order. Tilt and timestamps need further platform work. Reject unrelated contacts during a stroke.
2. Convert through Viewport2D exactly once. Begin on the page and a visible layer. Hand operates anywhere over the workspace. Picker samples visible content without recording history. Snapshot brush, color and target so the gesture cannot change tools halfway through.
3. A round tap stamps a disk. A directional rake waits for motion. Join samples with overlapping disks or a scan-converted capsule. Bound work by clipped coordinates. On exit break the path so re-entry cannot draw a long accidental chord. Ignore nonfinite input. Include the final sample before commit.
4. On the first actual change to a tile retain its previous Arc or absence. Use Arc::make_mut only on modified tiles. Reuse the mutable tile for subsequent pixels. Chunk contiguous spans to avoid a map lookup per channel. Avoid recording identical writes.
5. Release commits one nonempty change, clears redo and updates the dirty revision. Cancel, focus loss or resource limit rolls back the transaction. Inhibit destructive commands while drawing. Restore the correct selection on undoing layer creation or deletion.
6. Swap the stored and current tile for undo. The same operation implements redo. Keep only one side of each patch in history. Count retained bytes conservatively, cap entries and evict oldest complete changes. Preserve redo on no-op. A closed enum makes memory accounting and exhaustive replay reviewable. Revisit the original open Edit trait only for independently supplied edit kinds.

### Drawing and frame scheduling

- CanvasView owns a Viewport2D. At first positive layout fit the page with a logical gutter. Clamp zoom, e.g. 2% to 3200%, then apply zoom_about_view_point. Convert view deltas using pan_by_view with the sign verified by a test. Save the world point under the old center across resizes.
- Clip to the viewport and sheet. Fill the surround and paper once. Intersect visible_world_rect with the sheet. For each visible layer submit intersecting tile images under translate × scale. Retain Blob identity for unchanged tiles. Validate nearest-neighbor sampling at fractional zoom for seams, then add a gutter or composited tile atlas if needed.
- Keep caches disposable. Keys must include content identity or version, including undo. Never cache by layer index alone. A later composite cache can invalidate only the touched coordinates across layers. Changing visibility invalidates the footprint of that layer. Derive thumbnails on a separate, throttled path.
- Xilem canvas records on rebuild. Start by removing duplicate events and copies. Measure view rebuild, CPU raster, scene recording and GPU submission separately. If chrome dominates, put it behind a revision-based memoized view. If recording dominates, isolate the drawing surface in a retained Masonry widget and request paint once per display frame. Do not put a timer on an idle window.
## 4. Fast drafts and safe replacement

**First iteration.** Keep an explicit quick-save slot in per-user application data. Ctrl+S saves a layered snapshot. Ctrl+O reopens it. Label the slot, distinguish an empty slot from a corrupt file, and guard dirty replacement. A fresh document must ask before replacing a previous slot. Never autoload bytes over work. New and close offer a way back to the current drawing. Disclose this development format until migration and backup tests ship.

```rust
enum Request { Save { snapshot: Document, revision: u64 }, Open }
enum Reply { Saved(u64), Opened(Document), Failed(String) }
fn encode(doc: &Document, w: impl Write) -> io::Result<()>;
fn decode(r: impl Read) -> io::Result<Document>;
fn replace(path: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()>;
```

- Use Xilem fork + worker and its re-exported Tokio blocking pool. Serialize file work, allow at most one document operation outstanding. Snapshot metadata and Arc handles only. Disable competing opens and document replacement while busy. Paint can continue while saving. A completion marks clean only if the revision still matches. On open keep the old document alive until validation succeeds, disallow edits during replacement or reject a stale completion. Errors return to the editor with the old pixels intact.
- v1 local file uses a magic/version, little-endian dimensions, length-prefixed UTF-8 name, layer count, then per-layer metadata and occupied tiles (grid coordinates and fixed RGBA bytes). Preserve order and visibility, reconstruct ephemeral keys on load. Reject zero or excessive dimensions, duplicate/out-of-bounds tile addresses, impossible lengths, excess layers, invalid strings, truncation and trailing bytes. Check aggregate limits before allocation. Ignore caches and history. Unit test the codec using Cursor and artificial failures.
- Write an exclusive temporary sibling, flush, sync, close and rename. Never truncate the live draft during save. On error remove only the temporary file created by this run. Add backups, checksums and version migration before promising long-term storage. Test denied writes, disk full, interrupted replacement and second-instance contention.
- Named projects and Save As use explicit folders. Next add a native picker, recovery and recent metadata. Keep an index of the last few paths, dimensions, time and tiny previews. Read only that index on demand. Never recursively enumerate artwork directories. Generate previews after successful save. Stale paths have Locate and Forget actions.
- For large projects split a future v4 into a bounded header, preview, validated tile directory and independent payloads. Check ranges with checked_add, lengths and checksum before decode. Prioritize visible tiles, cap concurrent reads, tag completions with (session, generation, key). Never paint over an unloaded tile as if empty. Permit editing only after the affected data is ready. Keep the prior generation until commit. Autosave changed tiles after idle, retain two generations and offer recovery after an interrupted session.
- Export PNG on a worker using row streaming and the same source-over definition as the picker. Offer transparent vs white paper. Never treat a flattened export as a saved editable document.

## 5. Interaction design and configuration

At 1280 × 800 use a 37–38 px bar for tabs, files, current save state, reference and shortcuts. Below it put tool-specific options, undo, redo and history in 34 px. Reserve 42 px for tools, 208 px by default for the reversible color and layer dock, and 27 px for the camera. Layer rows have a visibility target, thumbnail, abbreviated name with full accessible label and selection marker. Keep Add visible at the top, move and destructive actions in context. Separate UI surfaces with one-pixel edges and modest elevation. Keep the status strip quiet with size, zoom, Fit and active tool. Use a 4 px spacing base, 8 px inner radii, 12–16 px panel radii, 24–32 px compact controls. Use Inter or system UI for labels, JetBrains Mono or system monospace for keys and values. Target 4.5:1 for normal text. Selected states get shape and text cues as well as color.

At narrower widths collapse optional labels then move the inspector into a toggle. Preserve keyboard access and a meaningful drawing area. At short heights scroll panel contents independently. Focus mode removes both sides, leaves a way to exit and preserves the world center. Escape closes one transient state at a time. Always keep keyboard focus visible and provide names for icon controls. Use native widgets for controls to keep accessibility, IME and focus handling intact.

| Action | Suggested default | Semantics |
|---|---|---|
| Brush / eraser / hand / picker | B / E / H / I | Sticky tool, selected state and current binding shown |
| Smaller / larger | [ / ] | Repeat allowed. Clamp at both ends |
| Temporary hand | Hold Space | Restore prior tool on release or focus loss |
| Fit / focus view | 0 / Tab | Preserve current document |
| Undo / redo | Ctrl+Z / Ctrl+Shift+Z | Whole transactions |
| New layer | Ctrl+Shift+N | Insert above selection, select and reveal |
| New / open / save | Ctrl+N / Ctrl+O / Ctrl+S | Show conflicts before destructive replacement |
| Quick keys | Ctrl+K | Search, navigate, run or record a replacement |
| Dismiss | Escape | Cancel recording before closing the window |

```rust
struct Binding { command: Command, chord: Chord }
enum Overlay { None, New, Commands { query: String, selected: usize }, Capture(Command), Confirm(Intent) }
impl Keymap {
    fn resolve(&self, chord: Chord) -> Option<Command>;
    fn rebind(&mut self, command: Command, chord: Chord) -> Result<(), Conflict>;
}
impl App { fn dispatch(&mut self, command: Command); }
```

Use one command registry for labels, default bindings, search and buttons. Persist command variant names independently of display labels. Migrate identifiers before renaming an enum variant. Match logical keys with explicit modifiers, normalize case, ignore lock states and skip OS-reserved bindings. Dispatch priority is capture → modal → focused text field → gesture → canvas shortcuts. No global undo while editing a name. Capture shows the current assignment, waits for a non-modifier, names any conflicting command and retains the old mapping until resolved. Keep Escape and the shortcut editor reachable. Support navigation with arrows or Ctrl+J/K and Enter. Comma arms one more key. Escape cancels the sequence. Never delay ordinary brush selection waiting for an ambiguous prefix.

Persist versioned overrides separately from drafts. Prefer a small declarative list of command IDs and normalized chords. Validate the entire candidate before replacing live bindings. Provide Reset and display parse errors with a line number. Default → user → session overrides. Later apply the same pattern to brush presets, palette, UI scale, handedness, paper color, history budget and launch behavior. No executable config, startup scripts or hot reload until there is a measured need.

## 6. Tooling decision record

- Keep [Xilem and Masonry](https://github.com/linebender/xilem) at locked f554cd30. Use flex, native buttons, text input, portals, canvas and worker. Keep the small pointer and keyboard bridges where needed. The manifest tracks main, so treat Cargo.lock as part of the build. Move to an audited rev on the next dependency review. No opportunistic lock refresh.
- Keep [Understory](https://github.com/forest-rs/understory) view2d 0.1.0. Its viewport already owns inverse transforms and anchored zoom. Evaluate understory_outline and understory_virtual_list for nested groups and thousands of rows, understory_selection for range selection, understory_event_state for more complicated gesture arbitration. A flat layer list and regular tile grid need none of those today. Do not duplicate Masonry focus routing.
- Keep [Imaging](https://github.com/forest-rs/imaging) via Masonry, locked f3f932a8. Use its recorded Scene and Painter, Peniko image handles and kurbo geometry. Keep the authoritative raster independent of scene recording. Direct wgpu, a second renderer, ECS and a general spatial index would add synchronization and build cost without evidence of a bottleneck.
- Use uuid v4 for unique temporary siblings. Keep the original cached jiff 1.0.1 for local civil dates in activity. Resolve dates on marks and Home. Use Instant for latency. Promote the existing png 0.18.1 for reference decode and output. Both are exact pins. Use masonry_winit directly at the same locked Xilem revision to configure the event loop before handing it to Masonry. Both png and masonry_winit were already in the locked dependency graph. Checked cached crate checksums against the lockfile and inspected package manifests and relevant source. No network resolution is needed for the tested target.
- Local cargo audit --no-fetch checked against the 2026-11-30 RustSec database. Zero listed vulnerabilities in that snapshot. Unmaintained advisories cover rustybuzz, ttf-parser, zbus_names, zvariant and zvariant_derive. rustybuzz is reachable via usvg → resvg → Masonry on Windows. zvariant is absent from the current target tree. Full cross-target resolution needs uncached packages and was left offline. Review upstream SVG parsing before accepting external SVGs. An advisory scan cannot certify source code or detect every malicious release.

### Before adding or upgrading any crate

1. Write down the missing capability, expected performance win, alternatives, exact version/commit, license, enabled features and targets. Inspect upstream repository and registry metadata in the browser before fetching packages. Check ownership changes, release provenance, maintenance, recent diffs, yanks and [RustSec](https://rustsec.org/advisories/).
2. Trace all new transitive edges including build and target-specific dependencies using published manifests and metadata. Review source at the proposed version, especially build.rs, proc macros, unsafe, native linking, generated code, network, filesystem access and bundled binaries. Decline unexplained changes. If review is incomplete, keep the dependency out.
3. Only after review, fetch into isolation, verify checksums and the packaged file list against reviewed source before compilation. Inspect the lock diff, cargo tree -e features, duplicates and advisories with a refreshed database. Record evidence and residual risks. Build offline with minimal features, no secrets and no unnecessary permissions.
4. Normal development uses cargo fmt --check, cargo clippy --frozen --all-targets --all-features -- -D warnings and cargo test --frozen. Do not install tools or fetch missing targets implicitly. Keep diffs scoped, model invalid inputs as errors, use enums for exclusive states and tests for invariants. Prefer concrete functions and private fields to extension traits or generic plumbing.

## 7. Measurement and delivery

These are proposed budgets. Section 8 reports measured results. Start timing at process creation externally and at main internally. Record first window, first presented frame, first accepted stroke, read complete, first visible draft, all editable, save completion. Tag renderer, CPU, GPU, build, DPI, power mode and cold/warm cache. Separate first driver setup from subsequent launches. Keep local counters free of document content or paths.

| Scenario | Initial target and method |
|---|---|
| Launch on SSD | Warm p95 under 500 ms to drawable paper, cold under 1.5 s. 30 launches per group, report median and p95 |
| Reopen | 2048², 4 layers, 128 populated tiles total. Warm p95 under 150 ms to edit, cold under 500 ms. Measure preview separately |
| Stroke | 240 Hz replay of 10,000 samples at 16 px and 96 px. p95 CPU sample under 1 ms for normal brush, 60 Hz frame budget 16.7 ms. Measure input-to-photon separately with a high-speed camera |
| Hover, pan, zoom | Zero page-sized copies or fresh unchanged tile IDs. Compare allocations, visible tile count and p99 frame time at 100% and fit |
| Memory | Blank 8192² allocates zero raster tiles. Test sparse, dense, hidden layers, repeated undo/redo and a save in flight. Plot document, history, snapshot and renderer costs independently |

Sequence each milestone as a working build. Keep timing checks informational until a stable machine and fixture establish variance.

1. **Restore and draw.** Replace mismatched edit API, validate documents, add sparse storage, continuous pen and erase, transactional undo/cancel and tile reuse. Verify taps, fast moves, edge bounds, blank erasing, redo invalidation and focus loss.
2. **Operate without menus.** Direct launch, zoom anchor and pan, swatches, layer actions and key capture. Test conflicts, focus, active selection after undo, visibility and keyboard-only workflows. Compare with Figma at 100%, 150% and 200% DPI.
3. **Return to a sketch.** Background save and reopen, guarded replacement, validation, failure paths and dirty tracking. Test corrupt files and old save completions. Benchmark opening with a deterministic generated fixture.
4. **Make it a daily tool.** Named files, backups and recovery, export, persistent overrides, color picker, opacity controls, layer ordering, shortcuts search and adaptive panels. Add golden pixels, keyboard traversal and a tablet smoke suite. Gate release on recovery and successful round trips.
5. **Scale only after profiling.** Prioritize visible tiles, frame coalescing, previews, pressure and texture cache changes using the measurements above. Document the winning and rejected options with hardware and exact fixture.


## 8. Current implementation and next steps

The executable opens Home by default. Settings can start on a blank canvas or resume the most recent visible project. All views share the same command registry. The canvas and practice session have independent document state. The model accepts commands synchronously. A single FIFO worker reads and writes files and computes flood fills.

The worker builds `workspace::Catalog` from public project paths and the quick slot. It imports existing work by modification time without decoding drawing data. `home.v1` stores open order, hidden flags and the last folder with its privacy scope. It contains no private project filenames or image data. A malformed index disables persistence and automatic loading for that session. `app::collection` owns filters and startup routing. Home initially constructs twelve project rows.

A project move links the existing file into the destination folder before removing the old path. This requires hard-link support, as does the existing create-only save path. A failure during removal can leave both names. The new filename takes precedence over the stored title on open. The next regular save updates the embedded title.

| Module | Owner and interface | Important invariant |
|---|---|---|
| app/commands.rs, input.rs | App::dispatch(Command), event(AppEvents), pointer(PointerAreaAction) | Ignore competing commands during a drag. Release a held override on key-up or focus loss. The OS owns Alt. |
| main.rs, app/root.rs | EventLoop, App::event | Install the theme once. Using a fresh properties Arc on every update invalidates the whole tree. Consume window input and suppress the unused raw device stream. Return Nop on unused keys. |
| app/widgets/pointer_area.rs, pointer_area/motion.rs | Motion::push, take, finish and PointerPacket | Dispatch the first move immediately. Flush in order at the next animation callback, on a move at least 2 ms after the last immediate dispatch, at 256 samples or on release. Cancel drops pending stroke samples. Hover repaints only the cursor. |
| app/layout/studio/cache.rs | PreviewCache::get, prepare | Share up to 48 preview documents and their image handles between the dock and the library. Key by complete brush settings with a fixed preview ink. First library open starts one short-lived worker for built-in recipes. An uncached preview can still render on demand. |
| app/screens/editor_screen | EditorScreen::handle, hold, release, cancel, travel. CanvasView::document_point and fit | Camera transforms never change artwork. A held override released during a drag consumes the remaining motion. |
| brush/catalog.rs, shelf.rs, storage.rs, stamp.rs | Shelf::choose, Recipe::new, Brush::spans, Sample::stabilized | Starter data ships in code. Serialize custom recipes only. Working size and color do not alter the recipe. Samples run the real engine. |
| editor/session | Session::begin_pressure, input, finish, cancel, commit_outline | Commit one change per release. Recompute each stroke from original pixels and peak coverage. Shape preview and commit use the same vertices. |
| editor/session/layers.rs, paths.rs, picking.rs | create_layer, toggle_lock, toggle_alpha_lock, add_path, adjust_path, remove_path, pick_layer, select_opaque | Protect locked contents. Copy paths by Arc. Copy individual path data only on mutation. |
| editor/selection.rs, session/region.rs | Selection::lasso, contains, Session::prepare_fill → FillJob::run → Session::install_fill | Row intervals describe the mask. The source may be all visible layers. Blend into each destination pixel. Preserve source alpha when alpha lock is enabled. |
| config/editor.rs, app/files.rs | EditorConfig::parse, Session::configure | Validate defaults at compile time. Load optional overrides once on the worker and apply them to current and future drawing and practice sessions. |
| editor/session/history.rs | History::record and Change::exchange | Previous and next edits share a reversible value. Merge consecutive opacity changes on one layer within the configured interval until a save or history traversal. |
| editor/ellipse.rs | outline, segment_count | Bound chord error at the larger radius. Split each quadrant evenly to include the four extrema. Preview and commit use the same document-space tolerance. |
| document/composite.rs, render/mod.rs | Scanline::render and Images::draw | Export and visible fill use the same row implementation. Interactive display retains visible Peniko brushes and draws vector paths directly. Compare antialiasing at final scale. |
| app/files.rs, workspace | App::submit, receive, Request::run, codec::encode and decode, export::png, reference::load | Failure keeps the old drawing. Create fails on conflicts. A private template produces a fresh untitled private canvas. |
| app/activity.rs, training.rs | App::count_mark, flush_activity, Practice::new, next_task, save_practice | Training has its own EditorScreen. Practice saves never replace the project target or saved revision. Activity contains dates and counts only. |

### Pen and brush implementation

| Component | Interface | Contract |
|---|---|---|
| app/widgets/pointer_area/touch.rs | Touch::press, motion, end | Track at most two contacts by pointer identity. Emit one transform per sample. When either finger lifts, require a new down before drawing. |
| app/tablet.rs | PenInput::load, apply and TabletSettings::adjust | Preserve the live dialog draft during asynchronous preference load. Map pen pressure with Soft, Linear, Firm, Fixed or a fitted two-segment response. See [workspace and calibration](canvas-workspace-plan.md). Keep raw touch routing independent of a pen contact. |
| app/screens/editor_screen/canvas_view.rs | CanvasView::navigate(anchor, delta, factor, radians) | Invert the existing camera at the midpoint and restore its document position under the translated midpoint after scaling and rotating. Test under mirroring. |
| brush/ribbon.rs | Ribbon::extend, disconnect, tail | Connect corresponding fibers with variable-width segments. Preserve all legs of a stroke across page exits. Recompute only a bounded mask at the release point. Cap live geometry at 65,536 links. |
| app/layout/try_brush.rs | TestPad::clear, cancel, replay | The pad owns an 884 × 160 raster session. Keep a complete trace of at most 512 events and discard undo patches immediately. Replay replaces only the pad. |

Keep direct pen input separate from navigation. The first raw touch in Draw is speculative. A second rolls back the pending gesture. Defer single-contact fill, pick and vector erase until lift. Native pinch and rotate signals are accepted while raw contacts are idle. The pinned window backend can report a stylus as touch or mouse. Use the pressure meter on each target device. Neither pen identity nor missing pressure, tilt or buttons can be reconstructed reliably from cursor positions.

Use the same stabilization calculation for freehand raster and vector paths. Measure displacement at viewport scale, soften small reversals and reduce the smoothing on longer moves. The first contact and final release bypass the filter. Custom recipes serialize exact settings. Session overrides retain diameter and stabilization per brush. The brush library permits 256 personal names independently of the starter names.

Stamp tips use page-anchored noise and pressure-dependent contact for graphite and dry pigment. Directional tips follow a smoothed stroke normal. Peak coverage is accumulated once per pixel per stroke. At pen-up, rerasterize intersecting segments into a small mask with the final taper. Restore reduced coverage from the pre-stroke pixel, respecting selection and alpha lock. Closed raster outlines substitute a round tip for directional brushes to keep the seam closed. Vector paths store uniform width and color. Use raster layers for textured pressure work.

### Capacity and draft contract

The v03 draft starts with INSOMN03, dimensions, signed frame origin and infinite flag. Names use one byte of length followed by UTF-8. Layer flags encode visibility, content lock and alpha lock. Then come opacity, blend, content type and a counted payload. Raster keys use signed tile coordinates with Euclidean division. Tile tag zero stores 65,536 straight RGBA bytes. Tag one stores one RGBA quadruple. Vector layers store ordered path color, width and points. Read v01/v02 with defaults for newer fields. Drafts exclude history, active selection, camera, work-in-progress gestures and reference images. This is a development format. Keep backups of important work.

An empty sheet has zero occupied tiles. Infinite mode expands paint bounds to ±2²⁶ px while retaining a 1–8192 px per-side export frame. Resize repositions the frame without deleting outside pixels. Up to 32 layers, 4,096 tiles across the document, 16,384 paths per layer, 16,384 points per path and 1,048,576 points total. A fully expanded raster payload can occupy 256 MiB. History budgets 128 MiB across undo and redo and 256 transactions with a single large exchange allowed. These budgets exclude maps, the practice session, renderer copies, in-flight snapshots and transient masks. A maximal bucket operation can require a 64 MiB mask plus a queue and replacement tiles. Uniform fill compression occurs after painting. A true disk-backed canvas requires the next storage milestone.

### Compiling a desktop profile

Edit [config/desktop.txt](../config/desktop.txt) and run `cargo build --frozen`. Cargo tracks this file. All eight keys are required. Missing, repeated, unknown or out-of-range values fail the build. For example, a capacity of zero produces a diagnostic with the file, line, key and allowed range.

| Build setting | Range | Effect |
| --- | --- | --- |
| `motion_capacity` | 4–1024 samples | Flush a burst when it reaches this count. A smaller limit can increase the number of UI updates. |
| `motion_interval_us` | 100–16000 µs | Flush on the first sample at or beyond this interval during sustained motion. The first sample is immediate. Shorter intervals trade batching for more frequent dispatch. |
| `quick_brush_slots` | 3–24 brushes | Size the Quick array. More slots preserve more brushes before replacement and may require more pages. |

With the shipped profile, the pointer widget uses `MotionBatch<256, 2000>` and the shelf stores `[usize; 6]`. The packet payload stays variable length so a large capacity does not reserve a full batch in each widget. The other five keys set the defaults for the local preferences below.

[build.rs](../build.rs) runs [the profile compiler](../src/config/compile.rs) on the build host. It writes a single `impl Profile for Desktop` to Cargo’s `OUT_DIR` using only parsed numeric values. [editor.rs](../src/config/editor.rs) includes that implementation and constructs `EditorConfig` in a const context. Build and runtime parsing share [settings.rs](../src/config/settings.rs). The executable needs no desktop profile file at startup. Changing the profile leaves saved artwork and file format limits intact.

### Local preferences

The Windows app reads `%LOCALAPPDATA%\InsomniaPainter\editor.txt` at startup using the same directory as the shortcut file. Start with [editor.example.txt](editor.example.txt) to override individual defaults. Use one `key = value` per line and `#` for comments. Restart to apply. Omitted keys inherit the compiled values. A build-only key, unknown key, duplicate, invalid number or oversized file (over 4 KiB) leaves all compiled defaults in effect. The app never overwrites this file.

The combined history limits apply separately to each session. The newest exchange remains undoable even if it exceeds the memory target. Set `opacity_merge_ms` to zero for individual edits. A smaller `ellipse_error_px` generates more segments in newly drawn shapes. Existing vector geometry stays intact.

### Current input replay

Run `cargo test --frozen timed_native_drags -- --ignored --nocapture`. The development profile keeps assertions enabled and uses optimization level 2 for Insomnia, tree_arena, masonry_core and masonry. A sustained stream can send a packet after 2 ms. That interval is a dispatch condition checked on arrival, not an input latency guarantee.

These are the ranges of medians from three runs of 12 simulated frames per case at 1280 × 800. The harness times pointer dispatch, application updates and scene recording together. One simulated tick advances by 16.67 ms. Events arrive in a burst without waiting between them.

| CPU time per burst | 16 moves | 128 moves |
|---|---:|---:|
| Round 16 px | 0.41–0.47 ms | 1.85–1.98 ms |
| Hand | 0.32–0.36 ms | 1.67–1.78 ms |
| Round 96 px | 0.56–0.58 ms | 2.93–3.00 ms |

For the small brush, mean dispatch alone consumed 1.33–1.44 ms of the 128-move burst. One pan burst took 11.71 ms. The library took 6.74–6.86 ms on first open and 2.62–3.20 ms on reopen. Another page can block if the preview worker has yet to render its strokes. These runs omit OS delivery, hardware, GPU work, queueing and scanout. For a real latency budget, record input arrival, scene submission and presentation separately. At 60 Hz consecutive refreshes are 16.67 ms apart, at 144 Hz they are 6.94 ms apart.

### Initial input optimization measurements at 95e34a2

Run `cargo test --frozen timed_ -- --ignored --nocapture --test-threads=1` on Windows. The development profile keeps debug assertions, optimizes the app at level 1 and Masonry and masonry_core at level 2. The first table measures CPU work in isolation, without the filesystem or UI.

| Fixture | Median | p95 |
|---|---:|---:|
| Decode 2048², four layers, 128 raw tiles, 30 runs | 2.54 ms | 2.61 ms |
| Round 16 px, 10,000 moves | 9.1 µs | 10.8 µs |
| Round 96 px, 10,000 moves | 31.7 µs | 42.3 µs |

The following replay includes event dispatch inside Masonry, Xilem content updates and recording a scene at 1280 × 800. Each drag runs for 12 synthetic frames. Values include the development profile changes. The harness bypasses the window-level theme update, OS queue, GPU and display. These numbers measure CPU work per burst, not input-to-display latency.

| Interaction | Earlier build | Updated build |
|---|---:|---:|
| 16 px brush, 16 moves per frame, median | 8.23 ms | 1.07 ms |
| Hand, 16 moves per frame, median | 7.06 ms | 0.98 ms |
| 16 px brush, 128 moves per frame, median | 61.99 ms | 7.38 ms |
| Hand, 128 moves per frame, median | 53.71 ms | 6.56 ms |
| Wheel zoom, 128 events | 119.31 ms | 6.29 ms |
| Restore dock | 73.40 ms | 2.84 ms |
| Reopen brush library | 119.65 ms | 2.46 ms |

The wheel and panel baselines were recorded after batching drags. These are single observations. At 128 moves per frame the brush requested 35 content rebuilds across 12 frames, down from 1,536. The animation callback can deliver a pending packet after the current scene is recorded, so the last samples can appear on the following redraw. The live input test checks current tile identities in the scene before release and verifies that one undo removes the stroke. Rapidly paging ahead of background previews can still cost a frame.

The native harness mounts Xilem into a Masonry RenderRoot at 1280 × 800, 1160 × 720, 850 × 560, 680 × 560 and 520 × 560. It sends synthetic keys and pointer events, measures the drawing area, tests color selection, sends a two-contact pinch through both drawing and navigation modes, and opens the major dialogs. Physical tablet pressure, GPU output, cold launch and end-to-end reopen still require measurement. Profile the first write to a tile retained by the renderer, and thumbnail recomputation across 32 layers. Both can still consume frame time.

### Next engineering decisions

1. Add crash recovery before depending on the native format for irreplaceable artwork. Use generation-stamped snapshots, checksums, an atomic manifest and explicit recovery review. Exercise torn writes and concurrent processes. Settings and activity currently assume one instance.
2. Add a transform transaction with an immutable source patch, editable affine transform, preview and explicit commit. Resample once on commit, undo via one tile patch. Prioritize selected pixel move, flip and resize. Add layer clipping and masks as separate compositing inputs, then test group order and PNG parity.
3. For large projects, prototype a bounded tile cache with resident, compressed and on-disk states. Account for undo and renderer references. Evict clean, offscreen tiles first. Compress dirty tiles on the worker only after validating codec dependencies. Benchmark memory, read amplification and p95 pen stalls before adopting a new format.
4. Improve file discovery with a named-project browser, a native picker and opt-in public previews. Keep private titles and thumbnails out of recent metadata. Consider OpenRaster for layered interchange and JPEG for small opaque proofs after compatibility fixtures and source review.
5. Complete keyboard focus, high-DPI and tablet hardware trials. Record pressure ramps and hover with several drivers. Add tilt mapping only where reliable data exists. Compare GPU and software vector edges and blend output with golden images.
