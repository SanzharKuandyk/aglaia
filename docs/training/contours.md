# Cross-Contour Wrapping

**ID:** `contours`  
**Category:** Character Form  
**Character-art payoff:** Turning flat outlines into convincing 3D volume — clothing folds, sleeves, hair locks, bangs, muscle masses, and curving torsos.

## Modes
- `Solve` — **signature mode:** show only the outer silhouette of a curved organic tube/bean form (plus an optional end cap hint or direction arrow). Artist draws wrapping contour ellipses/bands that sell its volume and twist.
- `Copy` — show the wrapped form and replicate the contour flow.
- `Flash` — show wrapped form briefly, hide interior curves, reconstruct from memory.

## Drill-Specific Settings
- **Shape:** `Bean` (soft torso-like volume with bend + pinch) | `Tube` (bent tapered sausage/hair-lock/limb) | `Ribbon` (twisted flat strip — awesome for scarves, capes, and hair strands).
- **Contour Type:** `Rings` (latitude cross-sections) | `CenterlineAndRings` | `Mesh` (rings + lengthwise twist lines).
- **Twist:** `Low` | `Dynamic` (encourages twisting spines rather than flat profile bananas).

## Generator & Math (`math3d.rs`)
- Sample a smooth 3D cubic spine curve (`24` segments), build a parallel-transport (Bishop) frame along the spine to prevent sudden flipping at inflection points, and vary radius smoothly along `t in [0, 1]`.
- Silhouette outline = 2D outer envelope of projected circular cross-sections along the spine.
- Wrapping contours = selected cross-section circles split into front-facing (visible solid) and back-facing (dashed/hidden in `Compare`).
- `Ribbon` replaces circular radius with a width vector rotated smoothly along the spine tangent to produce realistic fold flips.

## Presentation & Compare Overlay
- **On-canvas (`Solve`):** crisp clean outer silhouette with subtle directional/cap hint (optional).
- **Compare overlay:** true front/back wrapping contour rings + centerline spine in accent color.

## Defaults & Edge Cases
- Default: `Solve`, `Tube`, `Rings`, `Low`.
- Use parallel-transport frames instead of naive `cross(tangent, up)` so vertical spine segments never snap or twist violently.
- Reject self-occluding tangled spines where silhouette becomes visually ambiguous for beginners.

## Tests
- Parallel-transport frame remains orthonormal (`|u·v| < 1e-4`, `||u|| ≈ 1`) across all spine samples.
- All generated silhouette bounds fit cleanly inside the safe zone.
