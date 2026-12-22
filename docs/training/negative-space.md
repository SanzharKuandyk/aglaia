# Negative Space & Proportion Sighting

**ID:** `negative_space`  
**Category:** Observation & Proportion  
**Character-art payoff:** Catching lopsided proportions, awkward pose silhouette gaps (the triangle between an arm and torso), stiff hair shapes, and angle drift while copying from reference.

## Modes
- `Copy` — show target silhouette in `RefCard` (optionally framed inside a proportion box); artist reproduces proportions or draws *only* the negative-space cutouts.
- `Flash` — study shape ratios for `10s`, hide, reconstruct silhouette from memory.

## Drill-Specific Settings
- **Subject:** `AngularCutouts` (clean polygon with crisp measurable angles) | `VesselProfile` (asymmetric stylized vase/bust/shoulder profile) | `GapCluster` (3–5 overlapping shapes creating clear negative-space holes between them).
- **Grid Hint:** `Off` | `Halves` (subtle center crosshair) | `Thirds`.
- **Negative Only:** swaps card shading so the *gaps* are highlighted instead of the positive shapes.

## Generator & Math
- Pure 2D deterministic generator.
- `AngularCutouts`: sample polar vertices with controlled angle separation and enforce simple non-self-intersecting polygon geometry + varied aspect ratio (`0.65..1.6`).
- `GapCluster`: place overlapping simple shapes with explicit check that at least 1–2 visible interior gap regions exist with readable area (`>= 4%` of bounding box).
- Keep exact bounding box proportions consistent between `RefCard` and the `Compare` overlay so scaling errors are clearly distinguishable from shape errors.

## Presentation & Compare Overlay
- **Reference (`RefCard`):** flat high-contrast shape against a quiet neutral frame (inverted if `Negative Only`).
- **Compare overlay:** translucent exact silhouette + optional bounding box and key landmark angle ticks overlaid on the canvas.

## Defaults & Edge Cases
- Default: `Copy`, `AngularCutouts`, `Grid Hint: Off`.
- Pair naturally with `M` (horizontal flip) in the shared `ToolRail` — flipping reveals skewed angles immediately.

## Tests
- Generated polygons are simple (no self-intersections) across 500 seeds.
- `GapCluster` bounding boxes stay strictly within frame margins.
