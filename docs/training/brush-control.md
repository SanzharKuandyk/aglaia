# Brush Control & Taper Ribbons

**ID:** `brush_control`  
**Category:** Control & Lineart  
**Character-art payoff:** Intentional thick-to-thin line weight, crisp entry/exit tapers for hair and eyelashes, smooth opacity control, and building muscle memory with your actual tablet pressure curve in Aglaia.

## Modes
- `Solve` — **on-canvas mode:** display a faint target ribbon/band profile along a curve; artist draws one continuous stroke trying to match the width taper or opacity ramp along the path.
- `Copy` — show a reference sequence of tapering/stepped strokes in `RefCard` and reproduce cleanly below.

## Drill-Specific Settings
- **Target Profile:**
  - `EntryExitTaper` (thin -> thick -> thin — classic hair/ink stroke)
  - `FlickTaper` (thick start -> sharp vanishing tip — eyelashes, speed lines, sketch flicks)
  - `WeightPulse` (alternating thin/thick crests along one continuous sweep)
  - `ValueRamp` (light pressure -> heavy pressure opacity/value gradient inside a guide band)
- **Stroke Length:** `Short` (wrist flicks) | `Long` (arm sweeps).

## Generator & Math
- Pure 2D deterministic generator producing a smooth baseline curve plus an analytical width envelope `w(t)` (or opacity target `alpha(t)`).
- Sampled as a filled `kurbo::BezPath` ribbon centered on the curve normal (no raster assets).
- Clamp max target width relative to the active brush diameter so the exercise works naturally at any pen size.

## Presentation & Compare Overlay
- **On-canvas (`Solve`):** subtle translucent guide ribbon showing desired width/pressure profile (or quiet start/end markers in `ValueRamp`).
- **Compare overlay:** crisp target outline edges over the artist's stroke so pressure lag, early lift-offs, and blobby ends are immediately visible.

## Defaults & Edge Cases
- Default: `Solve`, `EntryExitTaper`, `Long`.
- Ensure the practice tool bar displays active brush tip and diameter clearly so artists know they can practice with `Nib`, `Pencil`, or their own custom brush presets.
- Works safely with mouse input too (ribbon acts as a clean contour/stroke guide even without hardware pressure).

## Tests
- Width envelope remains strictly positive (`>= 1 px`) along interior samples and fits inside safe canvas margins.
- Generated curves remain smooth without normal flips at sample points.
