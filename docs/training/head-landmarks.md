# Head Tilt & Landmark Placement

**ID:** `head_landmarks`  
**Category:** Character Form  
**Character-art payoff:** Placing eyes, brow, nose, mouth, ear, and jaw accurately on tilted/rotated heads without features sliding off the skull or flattening out.

## Modes
- `Copy` — reference head with construction lines visible; copy on a blank sheet.
- `Flash` — study head tilt for `5s / 10s / 20s`, hide, reconstruct from memory.
- `Solve` — **signature mode:** show only the outer cranium sphere + jaw silhouette + optional top/tilt tick (no interior feature lines). Artist draws centerline, brow line, eye line, nose base, mouth line, and side plane cut, then reveals the solution.

## Drill-Specific Settings
- **Style Proportion:** `Standard` (thirds) | `Stylized` (larger upper cranium, shorter lower jaw, anime/comic-friendly) | `Varied` (random subtle width/jaw taper).
- **Tilt Range:** `Gentle` (`±30°` yaw, `±20°` pitch, `±12°` roll) | `Dynamic` (`±70°` yaw, `±40°` pitch, `±25°` roll).
- **Detail Level:** `Loomis` (sphere + side ovals + crosshairs + jaw) | `Planes` (adds simplified nose wedge, brow ridge, cheekbone plane edges).

## Generator & Math (`math3d.rs`)
- Cranium sphere radius `R`, side plane slice offset at `±0.68 R`, tilted centerline great-circle arc.
- Horizontal feature wraps (hairline, brow, eye, nose base, mouth) are exact latitudes on the cranium/jaw cylinder in local head space, projected via `Camera`.
- Ear anchor sits behind the side-plane vertical center between brow and nose latitudes.
- Reject poses where the face turns fully away (`yaw > 80°` back of head) unless a future back-of-head mode is enabled.

## Presentation & Compare Overlay
- **Reference (`RefCard`):** clean silhouette, soft tonal distinction between front face plane and side plane, crisp hairline/brow/eye/nose/mouth arcs.
- **On-canvas (`Solve`):** renders only the silhouette contour (and subtle skull tilt hint if enabled) in document coordinates.
- **Compare overlay:** true centerline, wrapped brow/eye/nose/mouth arcs, side-plane oval, and jaw centerline in accent color.

## Defaults & Edge Cases
- Default: `Solve`, `Loomis`, `Standard`, `Gentle`.
- In `Solve` mode, keep the silhouette stroke thin and low-contrast so the artist's construction lines stay dominant.
- Clearly distinguish back-side hidden segments (omit or dash very faintly) so arcs read cleanly as wrapping in 3D.

## Tests
- Landmark arcs remain ordered top-to-bottom on the front-facing hemisphere across 500 seeds.
- Symmetry: mirroring yaw flips projected x-coordinates consistently.
