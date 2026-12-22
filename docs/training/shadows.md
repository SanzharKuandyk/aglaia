# Light & Shadow Solver

**ID:** `shadows`  
**Category:** Lighting & Value  
**Character-art payoff:** Designing crisp cel-shading and painterly shadow shapes (nose/brow/chin terminators, hair casting onto the neck, form shadows vs cast shadows) from imagination without copying a photo.

## Modes
- `Solve` — **signature mode:** show the unshaded wireframe/flat form sitting on a ground plane plus a **3D directional light arrow widget** (showing direction and elevation). Artist blocks in the core/form shadow and cast shadow.
- `Copy` — show the shaded form; replicate shadow shapes cleanly.
- `Flash` — show lit form for `10s`, hide shading (keep wireframe + light arrow), reconstruct shadow from memory.

## Drill-Specific Settings
- **Subject:** `Sphere` | `Cylinder` | `Box` | `Cluster` (2–3 simple primitives on a ground plane so shadows cast across neighbors!).
- **Light Rig:** `FrontThreeQuarter` (friendly default) | `Dramatic` (side/rim/underlight) | `Free`.
- **Output Style:** `TwoValue` (pure graphic cel-shadow vs light) | `ThreeValue` (adds subtle core/AO band).

## Generator & Math (`math3d.rs`)
- Unit directional light vector `L` generated from azimuth + elevation (avoid straight-behind or dead-camera-axis flat lights unless `Free` allows a small percentage).
- **Form shadow:** faces/samples where `N · L <= 0`.
- **Ground cast shadow:** project primitive silhouette vertices along `-L` onto the ground plane `y = 0`, compute 2D convex hull for clean crisp vector shadow shapes (zero raster raytracing cost!).
- **Light arrow widget:** draw a clear 3D arrow with a drop-line to the ground plane so elevation angle is unmistakable (a common pitfall with 2D arrows).

## Presentation & Compare Overlay
- **On-canvas (`Solve`):** crisp neutral form contour + ground grid ellipse/line + 3D light arrow widget (with small sun icon + ground shadow dot).
- **Compare overlay:** translucent shaded solution showing the exact terminator edge in accent color and filled cast shadow polygon.

## Defaults & Edge Cases
- Default: `Solve`, `Box`, `FrontThreeQuarter`, `TwoValue`.
- Clamp low light elevation (`>= 18°`) so cast shadows do not shoot far off the canvas edge.
- Draw the ground contact shadow indicator under the light arrow so the user never misreads "up-left" vs "toward/away from camera".

## Tests
- Light vector is always normalized and above minimum elevation.
- Cast shadow hull stays finite and lies strictly opposite the horizontal light component.
