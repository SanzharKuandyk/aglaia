# Boxes in Space

**ID:** `boxes`  
**Category:** Form & Perspective  
**Character-art payoff:** Ribcage, pelvis, hands, shoes, armor plates, planar head construction, and dramatic camera angles (hero low-angle, bird's-eye foreshortening).

## Modes
- `Copy` — show the generated box in the corner/split reference card while drawing.
- `Flash` — display for `Study` duration (`5s / 10s / 20s`), hide during `Draw` (`30s / 60s / 120s`), reveal on `Compare`.
- `Solve` — show only a partial prompt on-canvas (e.g. front face or closest Y-junction edge trio) and ask the artist to complete the box in perspective.

## Drill-Specific Settings
- **Preset:** `SingleCube` | `TorsoPair` (stacked tilted ribcage + pelvis box with twist) | `HeadBlock` (box + tapered jaw wedge + brow/centerline crosshairs).
- **Perspective:** `Mild` (long lens, subtle convergence) | `Standard` | `Dramatic` (short lens, strong 3-point foreshortening).
- **Horizon & VPs:** `Off` | `HorizonOnly` | `FullRays` (in `Compare` or always visible for beginners).
- **Hidden Edges:** `Solid` (front faces only) | `XRay` (dashed back edges so artist can check internal symmetry).
- **Axis Bias:** `Free` (full yaw/pitch/roll) | `LevelHorizon` (yaw + pitch, zero roll — classic 2-point).

## Generator & Math (`math3d.rs`)
- Deterministic from `u64` seed:
  - Sample orientation within preset bounds; reject degenerate poses where two edges nearly collapse in screen space (edge length `< 12%` of box radius or near-coplanar face normal `|n · view| < 0.08`).
  - `TorsoPair`: upper box slightly wider than lower, offset vertically with random relative twist (`-28°..28°`), forward/back bend (`-22°..28°`), and opposite tilt (contrapposto).
  - `HeadBlock`: standard box scaled to rough skull proportions (`1.0 : 1.15 : 1.05`) with lower tapered jaw prism and wrapped brow/centerline crosshairs.
- Compute projected vertices, visible face winding, and optional vanishing-point rays. Clamp rays to the viewport rect to avoid exploding coordinates when a VP is near infinity.

## Presentation & Compare Overlay
- **Reference (`RefCard` or `SplitSide`):** crisp outer edges, subtle face shading by Lambertian value (no harsh outlines competing with the eye), optional subtle X-ray back edges.
- **On-canvas (`Solve` mode):** draws only the starter Y-corner / front face at crisp opacity in document space.
- **Compare overlay:** true wireframe in accent color, dashed X-ray back edges, optional horizon line + convergence rays, scaled by `CompareOptions::opacity`.

## Defaults & Edge Cases
- Default: `SingleCube`, `Standard`, `LevelHorizon`, `Copy`, `XRay` off during `Study`, on during `Compare`.
- Parallel/orthographic-like edges: skip drawing VP dot when intersection distance exceeds `12 × viewport diagonal`.
- Canvas size: `1600 × 1136` centered safe zone (`70%` of height) so dramatic VP rays still stay legible.

## Tests
- Same seed produces bit-identical projected vertices.
- 500 random seeds across all presets never emit `NaN`/infinite screen points or degenerate collapsed faces.
- `TorsoPair` boxes never invert or detach wildly.
