# Extending Insomnia

## What ships today

The desktop build is one Rust binary with six domain and UI modules plus workspace I/O. The UI owns a long list of unrelated fields in `App`. `Session` combines the open artwork, tool choices, edits and history. `Shelf` owns brush recipes and adjustments for inactive brushes, while the session owns the live brush. These two owners have to agree on every tool switch. This is the first boundary to simplify.

The first content migration is [Training](../resources/en/lessons). Each file contains a title, a one-line summary, then one task per nonempty line. Edit a task or add a fourth line of practice and rebuild. The counter, review and completion logic use the task list length. The Rust binding associates the file with its starting tip. A test instantiates every bundled lesson. Resources are embedded, loaded once on first use and never read from disk during a stroke.

The rest of this document is a migration plan. There is no runtime language switch or third-party code loader yet.

## Defaults and overrides

| Owner | Source in order of precedence, lowest first | Reset behavior |
| --- | --- | --- |
| Build profile | Required values in `config/desktop.txt` → validated `Desktop: Profile` | Rebuild to change packet capacity, cadence or quick-slot count |
| Editor policy | Build values → optional `editor.txt` | Removing a key restores the build value on next launch |
| Raster eraser | `eraser_diameter_px` → remembered diameter → live adjustment | Reset clears the override and follows the configured diameter |
| Paint brush | Bundled or custom recipe → remembered size, opacity and stabilization → live adjustment | Reset size changes only diameter. A new recipe is a separate explicit save |
| Workspace | Default dock width → selected named layout → temporary layout draft | Cancel discards the draft. A named layout owns its explicit width |
| Artwork | Document pixels, paths, frame, blend and layer properties | Opening a file restores the artwork. Tool preferences never rewrite it |
| Practice | Lesson tip and a copy of the current eraser setting → sheet-local edits | Ending a sheet leaves the project unchanged |

A policy value has one validated type, one unit and a documented range. Validate the entire input before installing it. A malformed user file remains intact. Bind limits that protect memory, coordinates or file compatibility to their format or implementation. Keep preferences out of generic parameters unless they change storage shape or a compile-time invariant.

The current `tools.v1` file contains only changed brush settings and an optional eraser diameter. Its keys use category and canonical recipe name. Before translating or renaming catalog entries, introduce `BrushId` and migrate those keys using a frozen lookup table. Give bundled brushes explicit stable IDs and allocate an ID for each personal recipe. Keep the original file on an unknown ID or failed migration. Changing language must never orphan a brush or rewrite a user label.

## Move language out of the behavior

1. Separate identity from presentation. Split the command table into `CommandSpec { command, id, default_chord, label_key }`. Use stable ASCII IDs in shortcuts and action routing. Preserve the existing serialized command spelling in the decoder. Resolve display labels only when constructing views or the searchable hotkey index. Never use translated strings to select a tool, identify a layer, or match a keyboard event.
2. Return typed outcomes from the editor and worker. An example is `EditError::LayerLocked(LayerId)`. Map each error to a message in the UI adapter. Replace history strings with `EditKind` so existing actions can be shown in another language. Preserve user input in arguments. Do not interpolate it into resource keys or treat it as markup.
3. Group resources by screen under `resources/<locale>/`. Start with command names, accessible names, confirmation prompts, recovery messages and pressure instructions. Migrate the lesson files to keyed messages when a second locale needs different sentence order. Keep full sentences and named arguments together, including counts and plural forms.
4. Add `Catalog::resolve(requested, available)`, `Catalog::label(key)` and `Catalog::format(message)`. Resolve an explicit user locale first, then the system locale, its base language and bundled English. Missing translations fall back per key. Build a complete immutable catalog before swapping it. On a switch, rebuild label caches and search indices once. Keep canvas caches, active strokes, custom names, selections and undo intact.
5. Evaluate Fluent and ICU4X against the same small corpus before selecting a library. Include count-dependent sentences, decimal percentages, mixed writing directions, non-Latin hotkeys and long labels. Measure cold startup, bundle size, allocations per view rebuild and required locale data. Review exact versions, transitive dependencies, maintainership, advisories, license, build scripts and procedural macros before downloading. No additional dependency is required for the English lesson files.
6. Validate keys, argument sets, and the English fallback in CI. Exercise a pseudo-locale with expanded strings, an actual second language, keyboard navigation and screen-reader names at 520 and 1280 logical pixels. Test an in-flight save during a locale switch. A file created in one language must reopen unchanged in another.

## Untangle state before extracting crates

Make these boundaries as modules first. Move a module to a workspace crate once the dependency arrows hold and its tests run independently. Keep a single lockfile, shared target directory and existing optimized development profile.

| Proposed owner | Types and responsibilities | Dependency rule |
| --- | --- | --- |
| `insomnia_core` | `Rgba8`, compositing, geometry, `Document`, `LayerContent`, `InkPath`, tiles, `Brush`, `Session`, history and selection | No windows, disk, local preferences or translations |
| `insomnia_io` | Versioned draft codecs, PNG rows, template locations and atomic preference replacement | Depends on core. Accepts immutable snapshots. Returns typed errors |
| Desktop app | Xilem views, event routing, tool state, locale, GPU scene recording and worker scheduling | Adapts core and I/O to the OS. Owns every mutable UI cache |

### Extraction order

1. Move source-over math out of `brush::over` into a shared pixel module. Document blending and vector scan conversion call it today. Keep byte-exact tests for translucent edges, alpha lock, Multiply, Screen and flattened PNG output. Make the core geometry dependency explicit before removing Xilem imports. Audit any proposed new manifest entry first.
2. Introduce `ToolState { selected, active_brush_id, adjustments, eraser, ink }`. Let `ToolState::select`, `adjust`, `reset_size` and `snapshot_for_stroke` own transitions. Give `Stroke` one copied, resolved brush for its lifetime. Keep a separate instance for practice. Treat inverted pen contact as a temporary override that ends on release, cancel or lost focus.
3. Split `App` into `ProjectState`, `WorkspaceState`, `InputState` and `Preferences` as behavior moves. Keep worker coordination in the desktop shell. Route responses by typed job identity. Track loaded, changed and writing states explicitly. A delayed settings load must preserve newer user edits. Confirmed close drains outstanding writes without adding any work to pointer movement.
4. Move core first. Run document, stroke, selection and undo tests without a GPU or windowing runtime. Then move the codec and PNG code, preserving legacy fixtures and malformed-input limits. Leave rendering in the app until a second consumer needs the same GPU path. Avoid one crate per tool or widget.

### Extension points

Start with data. A lesson supplies instructions and a registered starting tip. A brush preset supplies validated parameters for a known tip. A layout names existing panels and bounds their dimensions. Add a new algorithm as a reviewed Rust implementation with a stable enum ID and a deterministic fixture. Keep per-sample dispatch allocation-free. External packs should contain bounded data, versioned IDs and explicit conflict handling. Loading an unknown pack must leave the existing library intact.

For each change verify startup without external files, missing and malformed overrides, a custom brush with a starter's name, save and reopen, a locale fallback, a cancelled pen stroke and one undo. Compare cold and cached renders separately. A CPU event replay measures input handling and scene recording. It cannot establish tablet-to-display latency.
