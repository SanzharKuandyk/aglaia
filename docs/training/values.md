# 2 / 3 / 5-Value Grouping

**ID:** `values`  
**Category:** Lighting & Value  
**Character-art payoff:** Keeping character designs readable at a glance (clear focal hierarchy between face, hair, clothing, and background) instead of muddy midtone mush.

## Modes
- `Copy` — display the simplified value composition in `RefCard`; replicate using the locked value palette.
- `Flash` — study value distribution for `10s`, hide, block in big shapes from memory.
- `Solve` — show only flat shape outlines + light direction arrow; artist assigns light/mid/dark value groups.

## Drill-Specific Settings
- **Steps:** `TwoValue` (notan: light/dark) | `ThreeValue` (light/mid/dark) | `FiveValue` (full value scale).
- **Composition:** `Primitives` (lit 3D cluster from `math3d.rs`) | `FacetedBust` (simplified stylized head/neck/shoulder planes) | `AbstractShapes` (layered foreground/midground/background silhouettes).
- **Auto Value Check:** toggle grayscale preview on/off (`G`, wired to `CanvasView`'s existing `value_check` flag).

## Generator & Math
- `Primitives` and `FacetedBust` reuse `math3d.rs` face lighting, then quantize Lambertian brightness into `2`, `3`, or `5` discrete bands.
- `AbstractShapes` generates 4–6 overlapping rounded/angular shapes across 3 depth planes with distinct target values.
- Exposes `palette(inst)` so the shared `ToolRail` displays a locked `SwatchStrip` matching the exact `2 / 3 / 5` target values (no color-picker wandering).

## Presentation & Compare Overlay
- **Reference (`RefCard`):** clean posterized target blocks with zero gradients, optional subtle dark frame border so edge contrast reads properly.
- **Compare overlay:** side-by-side or translucent posterized solution; optional lightweight ratio readout (comparing % dark / % mid / % light pixels in the active practice sheet against the target bands — computed only on explicit `Compare`, never per-stroke).

## Defaults & Edge Cases
- Default: `Copy`, `ThreeValue`, `Primitives`.
- Avoid 95%+ single-value degenerate frames by rejecting seeds where the largest value band exceeds `80%` (for `TwoValue`) or `70%` (for `ThreeValue`).
- Always keep the brush alpha at full opacity when clicking a locked swatch so artists do not accidentally blend unintended intermediate values.

## Tests
- Every generated value band meets minimum area coverage thresholds across 500 seeds.
- `palette(inst)` length always matches `Steps` (`2`, `3`, or `5`).
