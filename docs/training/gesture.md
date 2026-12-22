# Gesture Armature Sprints

**ID:** `gesture`  
**Category:** Character Form  
**Character-art payoff:** Lively, balanced character poses with clear weight distribution, opposite shoulder/hip tilt (contrapposto), and readable lines of action instead of stiff mannequin standing poses.

## Modes
- `Copy` — classic timed pose sprint: show the simplified armature/mannequin in `RefCard` (or `SplitSide`), auto-advance through a sprint (`30s x 10`, `60s x 5`, `2m x 3`).
- `Flash` — study the pose for `5s / 10s`, hide, capture the gesture from memory.
- `Solve` — show *only* the sweeping line of action + ground foot contact dot; artist builds a balanced ribcage/pelvis/limb pose around it.

## Drill-Specific Settings
- **Style:** `StickFlow` (line of action + shoulder/pelvis bars + limbs) | `Masses` (adds tilted ribcage/pelvis boxes + head block from `math3d.rs`).
- **Pose Energy:** `Standing` (grounded contrapposto, weight shifts, subtle leans) | `Dynamic` (action leans, lunges, twists, arms raised/reaching).
- **Show Balance Line:** toggles subtle plumb line from pit-of-neck to ground contact plane.

## Generator & Math (`math3d.rs`)
- Build poses parametrically from anatomically sane joint constraints (not random flailing!):
  - Root/pelvis position + tilt (`-18°..18°`) + twist.
  - Spine curve -> ribcage tilt counterbalancing pelvis (contrapposto bias in `Standing`).
  - Plumb/balance check: center of mass projection stays near the support foot(s) in `Standing` poses.
  - Head counter-rotation (`-35°..35°`), shoulder elevation/depression, and constrained 2-segment arms/legs with ground-plane foot contacts.
- Optionally leave a hook for a **future Phase 4 extension**: loading user-selected local reference images into the exact same sprint timer shell.

## Presentation & Compare Overlay
- **Reference (`SplitSide` recommended):** clean high-readability figure silhouette/armature with subtle depth cueing (far limbs slightly muted vs near limbs) and a ground ellipse.
- **Compare overlay:** true line of action, shoulder/pelvis tilt bars, and plumb balance line overlaid on the artist's sketch.

## Defaults & Edge Cases
- Default: `Copy`, `Masses`, `Standing`, Sprint `5`, `Study: Off`, `Draw: 60s`.
- Avoid tangled limb overlaps directly across the torso axis unless `Dynamic` explicitly allows moderate foreshortening.
- Clicking `Next` or letting the sprint timer hit `0:00` advances cleanly (optional gentle pause/auto-advance toggle in `Setup`).

## Tests
- All joint angles stay within anatomical clamp bounds across 500 seeds.
- `Standing` poses always keep at least one foot touching `y = 0` and center of mass near the support span.
