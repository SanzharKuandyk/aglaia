//! White-paper brush specimen sheet for the Cookbook: renders three horizontal
//! pressure waves (fine, default, broad) alongside two vertical strokes so
//! artists can judge tooth, edge pooling, taper, and chisel angle at a glance.

use std::f64::consts::{PI, TAU};

use xilem::{
    Color, WidgetView,
    kurbo::{Affine, Line, Point, Size, Stroke},
    masonry::imaging::Painter,
    view::canvas,
};

use crate::{
    brush::{Brush, Tip},
    document::Document,
    editor::Session,
    render::Images,
};

use super::super::{App, hairline};

pub(super) const PAPER: Color = Color::from_rgb8(250, 250, 248);
pub(super) const SPECIMEN_INK: [u8; 4] = [24, 40, 60, 255];
const SPECIMEN_SECONDARY: [u8; 4] = [96, 148, 214, 255];
const GUIDE_COLOR: Color = Color::from_rgba8(24, 40, 60, 32);

const SHEET_SIZE: Size = Size::new(640., 210.);
const H_START_X: f64 = 28.;
const H_END_X: f64 = 438.;
const DIVIDER_X: f64 = 466.;
const V_STRAIGHT_X: f64 = 516.;
const V_CURVE_X: f64 = 588.;
const V_TOP_Y: f64 = 24.;
const V_BOTTOM_Y: f64 = 186.;
const STEPS: usize = 72;
const MIN_PRESSURE: f64 = 0.05;

pub(super) struct SpecimenCache {
    brush: Brush,
    doc: Document,
    images: Images,
}

impl SpecimenCache {
    pub(super) fn get(&mut self, brush: Brush) -> (&Document, &mut Images) {
        if self.brush != brush {
            self.doc = render_sheet(brush);
            self.images = Images::default();
            self.brush = brush;
        }
        (&self.doc, &mut self.images)
    }

    pub(super) fn new(brush: Brush) -> Self {
        Self {
            doc: render_sheet(brush),
            images: Images::default(),
            brush,
        }
    }
}

fn specimen_brush(brush: Brush, scale: f64) -> Brush {
    let scaled = (f64::from(brush.diameter) * scale).round().clamp(2., 84.) as u32;
    Brush {
        diameter: scaled,
        ink: SPECIMEN_INK,
        ..brush
    }
}

fn stroke_wave(s: &mut Session, y_center: f64, amplitude: f64) {
    let travel = H_END_X - H_START_X;
    for i in 0..=STEPS {
        let t = i as f64 / STEPS as f64;
        let p = Point::new(
            H_START_X + travel * t,
            y_center - (t * TAU).sin() * amplitude,
        );
        let pressure = (t * PI).sin().max(MIN_PRESSURE);
        if i == 0 {
            let _ = s.begin_pressure(p, pressure);
        } else {
            let _ = s.extend_pressure(p, pressure);
        }
    }
    s.finish_sample();
}

fn stroke_vertical(s: &mut Session, x_center: f64, amplitude: f64) {
    let travel = V_BOTTOM_Y - V_TOP_Y;
    for i in 0..=STEPS {
        let t = i as f64 / STEPS as f64;
        let p = Point::new(x_center + (t * TAU).sin() * amplitude, V_TOP_Y + travel * t);
        let pressure = (t * PI).sin().max(MIN_PRESSURE);
        if i == 0 {
            let _ = s.begin_pressure(p, pressure);
        } else {
            let _ = s.extend_pressure(p, pressure);
        }
    }
    s.finish_sample();
}

fn seed_wet_pools(s: &mut Session) {
    let seed_color = |s: &mut Session, ink: [u8; 4], from: Point, to: Point, diameter: u32| {
        s.brush = Brush {
            tip: Tip::Air,
            diameter,
            opacity: 80,
            hardness: 14,
            ink,
            ..Brush::default()
        };
        let _ = s.begin_pressure(from, 1.);
        let _ = s.extend_pressure(to, 1.);
        s.finish_sample();
    };
    let blue = [110, 152, 218, 255];
    let coral = [228, 134, 118, 255];
    for y in [42., 106., 170.] {
        seed_color(s, blue, Point::new(115., y), Point::new(190., y), 46);
        seed_color(s, coral, Point::new(265., y), Point::new(345., y), 46);
    }
    seed_color(
        s,
        blue,
        Point::new(V_STRAIGHT_X, 60.),
        Point::new(V_STRAIGHT_X, 110.),
        42,
    );
    seed_color(
        s,
        coral,
        Point::new(V_CURVE_X, 100.),
        Point::new(V_CURVE_X, 150.),
        42,
    );
}

fn render_sheet(brush: Brush) -> Document {
    let mut s = Session::new(
        Document::new(
            "Specimen".into(),
            SHEET_SIZE.width as u32,
            SHEET_SIZE.height as u32,
        )
        .unwrap(),
    );
    s.secondary_ink = SPECIMEN_SECONDARY;

    if brush.is_wet() {
        seed_wet_pools(&mut s);
    }

    // Three horizontal sizes (fine, default, broad) showing taper & texture across scale.
    s.brush = specimen_brush(brush, 0.5);
    stroke_wave(&mut s, 40., 13.);

    s.brush = specimen_brush(brush, 1.0);
    stroke_wave(&mut s, 105., 18.);

    s.brush = specimen_brush(brush, 1.75);
    stroke_wave(&mut s, 170., 21.);

    // Two vertical strokes (straight + curved) exposing flat/wedge angle & vertical taper.
    s.brush = specimen_brush(brush, 1.0);
    stroke_vertical(&mut s, V_STRAIGHT_X, 0.);
    stroke_vertical(&mut s, V_CURVE_X, 15.);

    s.document
}

pub(super) fn view(brush: Brush, name: String) -> impl WidgetView<App> + use<> {
    let normalized = specimen_brush(brush, 1.0);
    let border_color = hairline();
    canvas(move |app: &mut App, ctx, scene, size| {
        let mut painter = Painter::new(scene);
        let rect = size.to_rect();
        painter.push_fill_clip(rect);
        painter.fill_rect(rect, PAPER);

        let scale = (size.width / SHEET_SIZE.width).min(size.height / SHEET_SIZE.height);
        if scale > 0. {
            let origin = rect.center().to_vec2();
            let transform = Affine::translate(origin)
                * Affine::scale(scale)
                * Affine::translate(-SHEET_SIZE.to_rect().center().to_vec2());

            // Subtle hairline divider between horizontal and vertical specimen zones.
            let divider_x = origin.x + (DIVIDER_X - SHEET_SIZE.width * 0.5) * scale;
            let top = origin.y + (16. - SHEET_SIZE.height * 0.5) * scale;
            let bottom = origin.y + (SHEET_SIZE.height - 16. - SHEET_SIZE.height * 0.5) * scale;
            painter
                .stroke(
                    Line::new((divider_x, top), (divider_x, bottom)),
                    &Stroke::new(1.),
                    GUIDE_COLOR,
                )
                .draw();

            // Subtle baseline guides for the three horizontal size sweeps.
            for row_y in [40., 105., 170.] {
                let y = origin.y + (row_y - SHEET_SIZE.height * 0.5) * scale;
                let left = origin.x + (H_START_X - SHEET_SIZE.width * 0.5) * scale;
                let right = origin.x + (H_END_X - SHEET_SIZE.width * 0.5) * scale;
                painter
                    .stroke(
                        Line::new((left, y), (right, y)),
                        &Stroke::new(0.75).with_dashes(0., [3., 4.]),
                        GUIDE_COLOR,
                    )
                    .draw();
            }

            let cache = app
                .cookbook
                .specimen
                .get_or_insert_with(|| SpecimenCache::new(normalized));
            let (doc, images) = cache.get(normalized);
            images.draw(&mut painter, doc, transform, rect, ctx.scale_factor());
        }
        let _ = border_color;
        painter.pop_clip();
    })
    .alt_text(name)
}
