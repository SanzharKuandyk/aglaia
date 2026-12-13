# Code taste

Optimize for the next person reading the change. They should be able to find the owner of a behavior, follow its normal path and tell what can fail without reading the entire app.

## Files and imports

Keep one responsibility per module. A parent wires its children together and exposes a small API. Split a file when independent behaviors start competing for attention. Keep a small helper and its tests close to their caller. Extract a crate when its domain, dependencies and tests can stand alone.

Import types first and use their short names everywhere, including signatures. Alias collisions descriptively. Prefer explicit imports. Group in the order below, skip empty groups and put test-only imports inside tests.

```rust
use std::time::Duration;

use xilem::kurbo::Point;

use crate::document::Document;

use super::Tool;

mod history;
mod stroke;

use history::History;
use stroke::Stroke;
```

Leave a blank line between functions, methods, types, traits and impl blocks, even after a one-liner. Keep attributes and doc comments attached. Check this yourself after rustfmt.

## Decisions in code

- Name operations after what the artist or caller wants. Keep the normal path linear with early exits. Use an enum when a boolean starts needing a third meaning. Use a trait for a real boundary or a compile-time policy.
- Give state one owner. Route equivalent gestures, buttons and shortcuts through the same operation. Keep view construction free of I/O. Share widgets when their interaction rules match.
- Explain the concept, representation and tradeoff once at its owner. Raster marks live in tiles, so individual pixels can be erased. Vector marks retain paths, so editing their geometry requires different tools. Explain tricky constraints, units and failure modes. Omit change history and comments that paraphrase syntax.
- Keep prose and lessons in resources. Separate stable IDs from displayed names and translations. Preserve user text. Migrate persisted keys before renaming them.

## Defaults and performance

Put tunable choices in validated settings with units. [Desktop defaults](../config/desktop.txt) produce a typed build profile. Share range checks with [runtime overrides](../config/editor.example.txt). Use const generics when a value determines storage shape. Keep format and safety limits explicit and separate.

Write `policy.opacity_merge` and `policy.steps` where behavior is decided. Give math descriptive intermediate names and state the error bound. Explain why a threshold exists and test a different value.

Measure before optimizing. Avoid per-sample allocation, broad clones and idle redraws. Audit dependencies before downloading. Reuse the existing target directory.

```powershell
cargo fmt --check
cargo clippy --frozen --all-targets --all-features -- -D warnings
cargo test --frozen
```

For input timing or visual checks, run `cargo test --frozen timed_native_drags -- --ignored --nocapture` or `cargo test --frozen render_workspace_offscreen -- --ignored`. The latter writes synthetic screenshots under `target/insomnia-ui`.
