//! 2 / 3 / 5-Value Grouping: clean notan and value-hierarchy compositions
//! paired with locked swatches and Aglaia's grayscale value check.

use xilem::{
    Color,
    kurbo::{Point, Rect, RoundedRect},
    masonry::imaging::{PaintSink, Painter},
};

use crate::app::training::{
    math3d::{BOX_FACES, BoxGeom, Camera, Mat3, Vec3, closed_poly, round_stroke},
    session::{CompareOptions, Rng},
};

use super::PaintCtx;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ValueSteps {
    Two,
    #[default]
    Three,
    Five,
}

impl ValueSteps {
    pub(crate) const fn palette(self) -> &'static [[u8; 4]] {
        const TWO: &[[u8; 4]] = &[[34, 37, 42, 255], [234, 237, 240, 255]];
        const THREE: &[[u8; 4]] = &[
            [34, 37, 42, 255],
            [132, 138, 146, 255],
            [236, 238, 240, 255],
        ];
        const FIVE: &[[u8; 4]] = &[
            [28, 30, 35, 255],
            [78, 83, 90, 255],
            [134, 140, 148, 255],
            [190, 195, 202, 255],
            [240, 242, 245, 255],
        ];
        match self {
            Self::Two => TWO,
            Self::Three => THREE,
            Self::Five => FIVE,
        }
    }

    pub(crate) fn quantize(self, t: f64) -> usize {
        let n = self.palette().len();
        ((t.clamp(0.0, 0.9999)) * n as f64) as usize
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ValueComp {
    #[default]
    Primitives,
    FacetedBust,
    AbstractShapes,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Settings {
    pub steps: ValueSteps,
    pub comp: ValueComp,
}

#[derive(Clone, Debug)]
pub(crate) struct ShapeBlock {
    /// Normalized coordinates in `[0, 1] x [0, 1]`.
    pub pts: Vec<(f64, f64)>,
    pub value_idx: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct Instance {
    pub steps: ValueSteps,
    pub bg_idx: usize,
    pub blocks: Vec<ShapeBlock>,
    /// Approximate target percentage of dark pixels (`value_idx == 0`) in `0..=100`.
    pub target_dark_pct: u8,
}

pub(crate) fn generate(seed: u64, settings: Settings) -> Instance {
    let mut rng = Rng::new(seed ^ 0xFA1E_0005);
    let palette_len = settings.steps.palette().len();

    let (bg_idx, blocks) = match settings.comp {
        ValueComp::Primitives => generate_primitives(&mut rng, settings.steps),
        ValueComp::FacetedBust => generate_bust(&mut rng, settings.steps),
        ValueComp::AbstractShapes => generate_abstract(&mut rng, settings.steps, palette_len),
    };

    let target_dark_pct = estimate_dark_pct(bg_idx, &blocks);
    Instance {
        steps: settings.steps,
        bg_idx,
        blocks,
        target_dark_pct,
    }
}

fn generate_primitives(rng: &mut Rng, steps: ValueSteps) -> (usize, Vec<ShapeBlock>) {
    let cam = Camera::new(5.0, 0.58).with_pitch(0.22);
    let light = Vec3::new(
        rng.range(-0.9, 0.9),
        rng.range(0.45, 0.9),
        rng.range(0.2, 0.8),
    )
    .normalized();
    let unit = Rect::new(0.0, 0.0, 1.0, 1.0);
    let boxes = [
        BoxGeom::new(
            Vec3::new(0.55, 0.72, 0.50),
            Mat3::from_euler(rng.range(-0.9, 0.9), 0.0, 0.0),
            Vec3::new(-0.35, -0.05, -0.15),
        ),
        BoxGeom::new(
            Vec3::new(0.44, 0.44, 0.44),
            Mat3::from_euler(rng.range(-1.1, 1.1), rng.range(-0.2, 0.2), 0.0),
            Vec3::new(0.42, -0.28, 0.25),
        ),
    ];
    let eye = cam.eye_world();
    let mut blocks = Vec::new();
    for bx in boxes {
        for (f, face) in BOX_FACES.iter().enumerate() {
            if !bx.face_visible(f, eye) {
                continue;
            }
            let ndl = (bx.face_normal(f).dot(light) * 0.5 + 0.5).clamp(0.0, 1.0);
            let pts: Vec<(f64, f64)> = face
                .iter()
                .filter_map(|&c| cam.project(bx.corners[c], unit, 0.78))
                .map(|p| (p.x, p.y))
                .collect();
            if pts.len() == 4 {
                blocks.push(ShapeBlock {
                    pts,
                    value_idx: steps.quantize(ndl),
                });
            }
        }
    }
    let bg_idx = if rng.chance(0.5) {
        steps.palette().len() - 1
    } else {
        (steps.palette().len() / 2).min(steps.palette().len() - 1)
    };
    (bg_idx, blocks)
}

fn generate_bust(rng: &mut Rng, steps: ValueSteps) -> (usize, Vec<ShapeBlock>) {
    let cam = Camera::new(5.2, 0.54).with_pitch(rng.range(-0.18, 0.22));
    let light = Vec3::new(
        rng.range(0.4, 0.95) * rng.sign(),
        rng.range(0.35, 0.85),
        0.45,
    )
    .normalized();
    let yaw = rng.range(-0.65, 0.65);
    let rot = Mat3::from_euler(yaw, rng.range(-0.2, 0.2), rng.range(-0.12, 0.12));
    let unit = Rect::new(0.0, 0.0, 1.0, 1.0);
    let pieces = [
        // Shoulders block
        BoxGeom::new(
            Vec3::new(0.95, 0.34, 0.42),
            Mat3::rot_y(yaw * 0.4),
            Vec3::new(0.0, -0.68, -0.05),
        ),
        // Neck block
        BoxGeom::new(Vec3::new(0.24, 0.30, 0.24), rot, Vec3::new(0.0, -0.24, 0.0)),
        // Head mass
        BoxGeom::new(Vec3::new(0.48, 0.58, 0.52), rot, Vec3::new(0.0, 0.34, 0.04)),
    ];
    let eye = cam.eye_world();
    let mut blocks = Vec::new();
    for bx in pieces {
        for (f, face) in BOX_FACES.iter().enumerate() {
            if !bx.face_visible(f, eye) {
                continue;
            }
            let ndl = (bx.face_normal(f).dot(light) * 0.5 + 0.5).clamp(0.0, 1.0);
            let pts: Vec<(f64, f64)> = face
                .iter()
                .filter_map(|&c| cam.project(bx.corners[c], unit, 0.76))
                .map(|p| (p.x, p.y))
                .collect();
            if pts.len() == 4 {
                blocks.push(ShapeBlock {
                    pts,
                    value_idx: steps.quantize(ndl),
                });
            }
        }
    }
    let bg_idx = match steps {
        ValueSteps::Two => 1,
        ValueSteps::Three => 1,
        ValueSteps::Five => 2,
    };
    (bg_idx, blocks)
}

fn generate_abstract(
    rng: &mut Rng,
    steps: ValueSteps,
    palette_len: usize,
) -> (usize, Vec<ShapeBlock>) {
    let bg_idx = rng.usize(palette_len);
    let mut blocks = Vec::with_capacity(5);
    for i in 0..5 {
        let cx = rng.range(0.18, 0.82);
        let cy = rng.range(0.18, 0.82);
        let rx = rng.range(0.14, 0.34);
        let ry = rng.range(0.14, 0.34);
        let sides = 4 + rng.usize(4);
        let rot = rng.range(0.0, std::f64::consts::PI);
        let mut pts = Vec::with_capacity(sides);
        for s in 0..sides {
            let a = rot + (s as f64 / sides as f64) * std::f64::consts::TAU;
            let jitter = rng.range(0.82, 1.12);
            pts.push((
                (cx + a.cos() * rx * jitter).clamp(0.04, 0.96),
                (cy + a.sin() * ry * jitter).clamp(0.04, 0.96),
            ));
        }
        let value_idx = (bg_idx + 1 + i) % palette_len;
        blocks.push(ShapeBlock { pts, value_idx });
    }
    let _ = steps;
    (bg_idx, blocks)
}

fn estimate_dark_pct(bg_idx: usize, blocks: &[ShapeBlock]) -> u8 {
    let grid = 20usize;
    let mut dark = 0u32;
    let mut total = 0u32;
    for gy in 0..grid {
        for gx in 0..grid {
            let x = (gx as f64 + 0.5) / grid as f64;
            let y = (gy as f64 + 0.5) / grid as f64;
            let mut val = bg_idx;
            for b in blocks {
                if point_in_poly((x, y), &b.pts) {
                    val = b.value_idx;
                }
            }
            if val == 0 {
                dark += 1;
            }
            total += 1;
        }
    }
    ((dark * 100) / total.max(1)) as u8
}

fn point_in_poly((x, y): (f64, f64), poly: &[(f64, f64)]) -> bool {
    let mut inside = false;
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        let intersect =
            ((yi > y) != (yj > y)) && (x < (xj - xi) * (y - yi) / (yj - yi + 1e-12) + xi);
        if intersect {
            inside = !inside;
        }
        j = i;
    }
    inside
}

pub(crate) fn palette(inst: &Instance) -> &'static [[u8; 4]] {
    inst.steps.palette()
}

pub(crate) fn paint_reference<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    alpha: f32,
) {
    draw_blocks(p, ctx, inst, true, alpha);
}

pub(crate) fn paint_solve_prompt<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
) {
    draw_blocks(p, ctx, inst, false, 0.72);
}

pub(crate) fn paint_solution<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    opts: CompareOptions,
) {
    draw_blocks(p, ctx, inst, true, opts.opacity);
}

pub(crate) fn paint_thumb<S: PaintSink + ?Sized>(p: &mut Painter<'_, S>, ctx: PaintCtx) {
    let inst = generate(
        0x3399_0012,
        Settings {
            steps: ValueSteps::Three,
            comp: ValueComp::FacetedBust,
        },
    );
    draw_blocks(p, ctx, &inst, true, 0.95);
}

fn draw_blocks<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    filled: bool,
    alpha: f32,
) {
    let frame = inner_frame(ctx.rect);
    let pal = inst.steps.palette();
    let map = |(nx, ny): (f64, f64)| {
        Point::new(
            frame.x0 + nx * frame.width(),
            frame.y0 + ny * frame.height(),
        )
    };
    if filled {
        let [r, g, b, _] = pal[inst.bg_idx.min(pal.len() - 1)];
        p.fill(
            RoundedRect::from_rect(frame, 4.0),
            Color::from_rgb8(r, g, b).with_alpha(alpha),
        )
        .draw();
    }
    for block in &inst.blocks {
        let pts: Vec<Point> = block.pts.iter().copied().map(map).collect();
        if pts.len() < 3 {
            continue;
        }
        let path = closed_poly(&pts);
        if filled {
            let [r, g, b, _] = pal[block.value_idx.min(pal.len() - 1)];
            p.fill(&path, Color::from_rgb8(r, g, b).with_alpha(alpha))
                .draw();
        } else {
            p.stroke(
                &path,
                &round_stroke(ctx.stroke_width * 1.25),
                ctx.ink().with_alpha(alpha),
            )
            .draw();
        }
    }
    p.stroke(
        RoundedRect::from_rect(frame, 4.0),
        &round_stroke(ctx.stroke_width),
        ctx.colors.hairline.with_alpha(alpha.max(0.6)),
    )
    .draw();
}

pub(crate) fn inner_frame(rect: Rect) -> Rect {
    let pad = (rect.width().min(rect.height()) * 0.08).max(4.0);
    let side = (rect.width() - pad * 2.0)
        .min(rect.height() - pad * 2.0)
        .max(20.0);
    Rect::from_center_size(rect.center(), (side, side))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_palette_matches_steps() {
        assert_eq!(ValueSteps::Two.palette().len(), 2);
        assert_eq!(ValueSteps::Three.palette().len(), 3);
        assert_eq!(ValueSteps::Five.palette().len(), 5);
        for comp in [
            ValueComp::Primitives,
            ValueComp::FacetedBust,
            ValueComp::AbstractShapes,
        ] {
            let inst = generate(
                19,
                Settings {
                    steps: ValueSteps::Three,
                    comp,
                },
            );
            assert!(!inst.blocks.is_empty());
            assert!(inst.target_dark_pct <= 100);
        }
    }
}
