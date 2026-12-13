# Rust conventions for Insomnia

## Imports and file layout

Import a type before using it. Use its short name in signatures, fields, matches and expressions. If two types share a name, give one a descriptive alias at the import. Keep test-only imports in the test module.

Keep these groups in order with a blank line between groups. Skip empty groups.

1. Standard library
2. External crates
3. Absolute project imports starting with `crate::`
4. Parent imports starting with `super::`
5. Module declarations
6. Imports and re-exports from those modules

```rust
use std::time::Instant;

use xilem::kurbo::Point;

use crate::document::Document;

use super::Tool;

mod history;
mod stroke;

use history::History;
use stroke::Stroke;
```

Leave one empty line between neighboring functions, methods, structs, enums, traits and implementation blocks. Keep attributes and documentation attached to the item they describe. Keep consecutive imports in the same group together. Rustfmt can preserve missing blank lines, so check the boundaries in review.

Group related items by responsibility. Prefer explicit imports to a broad glob that hides which module provides a type. Keep a module path on a function when the name needs its context.

## Comments and language

Start a domain module with the artist's concept, the data that represents it and one real tradeoff. For example, a raster layer stores colored pixels in sparse tiles. It preserves pencil grain and lets the artist erase part of a mark. A vector layer stores editable paths. It scales cleanly and its eraser removes a whole path. See [layer.rs](../src/document/layer.rs).

Explain the constraint behind non-obvious code. Include units, coordinate space, ownership or a failure case where relevant. A useful comment explains why averaging transparent samples must weight their color by alpha. Avoid narrating each operation or referring to chat history, past screenshots, dates or authors.

Write lesson content in [resources/en/lessons](../resources/en/lessons). Keep stable IDs, artwork supplied by artists and translated UI text separate. Follow [the extension plan](extensibility.md) when moving other text into resources.

## Configuration and readable math

- Put user choices in typed configuration with units and checked ranges. Supply one documented default. Load overrides once outside the input loop. Pass the resolved values to the code that owns the behavior.
- Use a const constructor or a profile trait with an associated constant when a default must be valid at compile time. Use const generics when a value determines type shape or a compile-time invariant. Keep runtime preferences editable without recompiling.
- Put desktop build values in [config/desktop.txt](../config/desktop.txt). Share the validator in `src/config/settings.rs` for settings with runtime overrides. Generate Rust only from typed, validated values.
- Keep file format limits and safety bounds separate from preferences. Share each invariant across consumers. Name it and explain why it exists.
- Use familiar mathematical constants. Give intermediate quantities descriptive names and document what the approximation guarantees. Keep ordinary arithmetic readable. A diameter divided by two is a radius.
- A timing, capacity, size or quality threshold needs a reason. Record the units, tradeoff and a test that exercises a non-default value or the boundary.

## Interaction code

Keep sampling, painting and history separate. Preserve ordered input, stationary pressure changes, cancellation and one undo per stroke. Measure dispatch, scene recording and presentation separately. Check both ordinary and high polling rates before tuning defaults.
