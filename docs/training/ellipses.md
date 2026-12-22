# Ellipses, Cylinders & Bent Limbs

**ID:** `ellipses`  
**Category:** Form & Perspective  
**Character-art payoff:** Rounded arms, thighs, necks, torsos, cuffs, sleeves, belts, collars, glasses, and foreshortened two-segment limbs aimed toward or away from the camera.

## Modes
- `Solve` — **primary mode:**
  - `InQuad`: draw an empty foreshortened plane/quad; artist fits the tangent ellipse inside.
  - `Cylinder`: draw a centerline axis + end tilt ticks; artist constructs both cap ellipses and side tangents.
  - `BentLimb`: draw a 2-segment stick/hinge skeleton (upper + lower segment, optional joint sphere); artist builds foreshortened cylinders with proper degree shifts and overlap order.
- `Copy` — show completed cylinder/limb in `RefCard` and replicate on blank sheet.
- `Flash` — study briefly, reconstruct from memory.

## Drill-Specific Settings
- **Preset:** `InQuad` | `Cylinder` | `BentLimb`.
- **Foreshortening:** `Mixed` | `Extreme` (biases axes closer to the camera ray so ellipses open up wide and overlap heavily).
- **Show Minor Axis:** `Off` | `Tick` (small tick hint showing perpendicular axis) | `Always`.

## Generator & Math (`math3d.rs`)
- Project a circle sampled in 3D local plane space (`N = 48–64` points) through `Camera` into a smooth closed `kurbo::BezPath` — avoids hand-rolled conic distortion errors under strong perspective.
- Compute the true geometric center, major axis, and minor axis directions in 3D for the overlay ticks.
- `BentLimb`: two connected cylinders of tapered radii (e.g. upper limb wider than wrist/ankle) meeting at a shared joint sphere; constrain hinge bend to realistic joint range (`15°..145°`).
- Sort front vs back rim caps so the overlapping contour reads immediately in `Compare`.

## Presentation & Compare Overlay
- **On-canvas (`Solve`):** subtle plane/quad edges (for `InQuad`) or thin centerline + joint dot (for `Cylinder`/`BentLimb`).
- **Compare overlay:** true projected ellipses, dashed hidden back-halves, tangent hull edges, and perpendicular minor-axis crosshair.

## Defaults & Edge Cases
- Default: `InQuad`, `Solve`, `Mixed`, `Show Minor Axis: Off`.
- Guard against near-edge-on planes (`|normal · view| < 0.05`) where the ellipse collapses to an unreadable line.
- For `BentLimb`, reject segments that collapse shorter than `0.25 × radius` in screen space unless `Extreme` is explicitly chosen (still keep readable overlap!).

## Tests
- Projected `InQuad` ellipse stays tangent to all four quad edges within numerical tolerance.
- `BentLimb` hinge stays connected and within angle bounds across 500 seeds.
