# Ghosted Lines & Curves

**ID:** `lines`  
**Category:** Control & Lineart  
**Character-art payoff:** Clean, confident anime/comic lineart, single-sweep hair arcs, crisp jawlines, and smooth limb contours with zero hairy chicken-scratching.

## Modes
- `Solve` — **primary on-canvas mode:** render minimal anchor targets directly inside the practice canvas; artist connects or traces in confident single strokes from the elbow/shoulder.
- `Copy` — show a curve/arc pattern in `RefCard` and reproduce cleanly with even spacing.

## Drill-Specific Settings
- **Pattern:**
  - `DotPairs` — random pairs of dots at varying distances (`120..900 px`) and angles.
  - `CurveArcs` — start, mid-pass, and end points defining a smooth C-curve or S-curve.
  - `Superimposed` — 1 ideal straight line or smooth Bézier curve; artist re-traces it cleanly 5× (fraying exposes wrist-pivot wobble immediately).
  - `ParallelPlanes` — converging or evenly spaced parallel line sets.
- **Density:** `Light` (4–6 prompts) | `Dense` (8–12 prompts).
- **Show Stroke Count:** optional quiet counter on the top strip (no punitive lockouts).

## Generator & Math
- Pure 2D deterministic generator (`SplitMix64`) with zero `math3d.rs` dependency.
- Keep all anchor dots and curve control points inside a safe document margin (`10%` inset) and enforce minimum separation so prompts never pile on top of each other.
- Curves use cubic Bézier approximations derived from gentle tangent angles (avoid sharp self-intersecting loops).

## Presentation & Compare Overlay
- **On-canvas (`Solve`):** small high-contrast anchor dots (or thin faint base line for `Superimposed`) drawn in document coordinates.
- **Compare overlay:** true straight segments or ideal smooth Bézier curves overlaid directly beneath/over the artist's strokes so wobble, undershoot, overshoot, and mid-curve drift jump out immediately.

## Defaults & Edge Cases
- Default: `Solve`, `DotPairs`, `Light`.
- Works especially well with `Stabilize` toggle exposed in the shared `ToolRail` (artists can compare raw control vs light stabilization).
- Recommend keeping brush preset thin (e.g. `Tip::Nib`, `4–6 px`) unless user switches.

## Tests
- All generated dots and curve bounding boxes stay strictly within safe document margins.
- No two `DotPairs` endpoints overlap within minimum clearance.
