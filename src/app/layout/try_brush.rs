use xilem::{
    kurbo::{Affine, Point, Size},
    masonry::{core::PointerType, imaging::Painter},
    view::canvas,
};

use crate::{
    app::tablet::{Calibration, TouchMode},
    app::widgets::{PointerAreaAction, PointerAreaView},
    brush::{Brush, Sample, Stylus},
    document::Document,
    editor::Session,
    render::Images,
};

use super::*;

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 880;
const PAD_SCALE: f64 = 0.5;
const INK: [u8; 4] = [232, 240, 242, 255];

pub(in crate::app) struct TestPad {
    pub(in crate::app) manual: bool,
    pub(super) pressure: f64,
    pub(super) calibration: Calibration,
    session: Session,
    images: Images,
    size: Size,
    recording: Vec<(PointerAreaAction, Stylus)>,
    last: Vec<(PointerAreaAction, Stylus)>,
}

fn test_session() -> Session {
    Session::new(Document::new("Brush test".into(), WIDTH, HEIGHT).expect("fixed test pad size"))
}

impl Default for TestPad {
    fn default() -> Self {
        Self {
            manual: false,
            pressure: 0.,
            calibration: Calibration::default(),
            session: test_session(),
            images: Images::default(),
            size: Size::ZERO,
            recording: Vec::new(),
            last: Vec::new(),
        }
    }
}

impl TestPad {
    pub(in crate::app) fn clear(&mut self) {
        self.pressure = 0.;
        self.calibration = Calibration::default();
        self.recording.clear();
        self.last.clear();
        self.session = test_session();
        self.images = Images::default();
    }

    pub(in crate::app) fn cancel(&mut self) {
        self.recording.clear();
        self.session.cancel();
        self.calibration.cancel();
    }

    fn transform(_size: Size) -> Affine {
        Affine::scale(PAD_SCALE)
    }

    fn point(&self, point: Point) -> Point {
        Self::transform(self.size).inverse() * point
    }

    pub(super) fn can_replay(&self) -> bool {
        !self.last.is_empty() && !self.session.drawing()
    }

    // Repeat the same short pressure trace when comparing tips or stabilization.
    // Only the test area is replaced. Never replay a partial recording.
    pub(super) fn replay(&mut self, brush: Brush) -> Result<(), &'static str> {
        if !self.can_replay() {
            return Ok(());
        }
        let mut sample = Self {
            size: self.size,
            ..Self::default()
        };
        for &(event, stylus) in &self.last {
            sample.apply(event, stylus, brush)?;
        }
        self.session = sample.session;
        self.images = Images::default();
        Ok(())
    }

    #[cfg(test)]
    fn pointer(&mut self, action: PointerAreaAction, brush: Brush) -> Result<(), &'static str> {
        self.pointer_with_stylus(action, Stylus::default(), brush)
    }

    fn pointer_with_stylus(
        &mut self,
        action: PointerAreaAction,
        stylus: Stylus,
        brush: Brush,
    ) -> Result<(), &'static str> {
        use PointerAreaAction::*;
        self.apply(action, stylus, brush)?;
        match action {
            Pressed { .. } | TouchPressed { .. } => {
                self.recording.clear();
                self.recording.push((action, stylus));
            }
            Moved { .. } | Released { .. } if !self.recording.is_empty() => {
                if self.recording.len() >= 512 {
                    self.recording.clear();
                    self.last.clear();
                } else {
                    self.recording.push((action, stylus));
                    if matches!(action, Released { .. }) {
                        self.last.clear();
                        std::mem::swap(&mut self.recording, &mut self.last);
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn apply(
        &mut self,
        action: PointerAreaAction,
        stylus: Stylus,
        brush: Brush,
    ) -> Result<(), &'static str> {
        use PointerAreaAction::*;
        if matches!(action, Cancelled) {
            self.cancel();
            return Ok(());
        }
        if self.size.width <= 0. || self.size.height <= 0. {
            return Ok(());
        }
        match action {
            Pressed { point, pressure } | TouchPressed { point, pressure } => {
                self.session.brush = brush;
                self.session.begin_sample(
                    Sample::with_stylus(self.point(point), pressure, stylus),
                    PAD_SCALE,
                )
            }
            Moved { point, pressure } => self.session.input_sample(
                Sample::with_stylus(self.point(point), pressure, stylus),
                false,
            ),
            Released { point, pressure } => {
                self.session.input_sample(
                    Sample::with_stylus(self.point(point), pressure, stylus),
                    true,
                )?;
                self.session.finish_sample();
                Ok(())
            }
            PanPressed { .. }
            | Navigate { .. }
            | SampleInk { .. }
            | EraserPressed { .. }
            | Zoom { .. }
            | Cancelled => Ok(()),
        }
    }
}

pub(super) fn pad(brush: Brush, touch: TouchMode) -> impl WidgetView<App> + use<> {
    drawing_pad_on(Brush { ink: INK, ..brush }, 80., false, touch, BASE)
}

pub(super) fn drawing_pad(
    brush: Brush,
    height: f64,
    empty: bool,
    touch: TouchMode,
) -> impl WidgetView<App> + use<> {
    drawing_pad_on(Brush { ink: INK, ..brush }, height, empty, touch, BASE)
}

pub(super) fn drawing_pad_on(
    brush: Brush,
    height: f64,
    empty: bool,
    touch: TouchMode,
    paper: Color,
) -> impl WidgetView<App> + use<> {
    sized_box(resize_observer(
        |app: &mut App, size| app.brushes.test_pad.size = size,
        zstack((
            canvas(move |app: &mut App, ctx, scene, size| {
                let mut painter = Painter::new(scene);
                painter.fill_rect(size.to_rect(), paper);
                if size.width <= 0. || size.height <= 0. {
                    return;
                }
                let pad = &mut app.brushes.test_pad;
                pad.images.draw(
                    &mut painter,
                    &pad.session.document,
                    TestPad::transform(size),
                    size.to_rect(),
                    ctx.scale_factor(),
                );
            })
            .alt_text("Brush test area. Draw with your current brush settings."),
            empty.then(|| label("Draw here with your pen").text_size(14.).color(MUTED)),
            PointerAreaView::new(move |app: &mut App, action| {
                use PointerAreaAction::*;
                if let Pressed { pressure, .. } | Moved { pressure, .. } = action {
                    app.brushes.test_pad.pressure = pressure
                }
                let adjusted = if matches!(app.overlay, Overlay::Tablet) {
                    if matches!(action, Pressed { .. }) {
                        app.notice.clear();
                    }
                    if app.pen.source == Some(PointerType::Pen) {
                        app.brushes.test_pad.calibration.record(action);
                    }
                    app.pen.draft.adjust(action)
                } else {
                    app.pen.settings.adjust(action)
                };
                if let Err(error) =
                    app.brushes
                        .test_pad
                        .pointer_with_stylus(adjusted, app.pen.stylus, brush)
                {
                    app.brushes.test_pad.cancel();
                    app.notice = error.into();
                }
            })
            .track_source(touch),
        )),
    ))
    .height(height.px())
    .border(RAISED, 1.px())
    .corner_radius(6.px())
}

#[cfg(test)]
mod tests {
    use super::*;
    use PointerAreaAction::{Cancelled, Pressed, Released};

    fn test_pad() -> TestPad {
        TestPad {
            size: Size::new(442., 80.),
            ..TestPad::default()
        }
    }

    fn alpha(pad: &TestPad, x: i32, y: i32) -> u8 {
        pad.session.current_layer().pixel(x, y).unwrap_or_default()[3]
    }

    #[test]
    fn uses_pressure_and_retains_marks_across_brush_changes() {
        let mut pad = test_pad();
        let mut brush = Brush {
            diameter: 32,
            sensitivity: 100,
            ..Brush::default()
        };
        for (point, pressure) in [(Point::new(20., 40.), 1.), (Point::new(150., 40.), 0.2)] {
            pad.pointer(Pressed { point, pressure }, brush).unwrap();
            pad.pointer(Released { point, pressure }, brush).unwrap();
            brush.diameter = 24;
        }
        assert!(alpha(&pad, 49, 80) > 0);
        assert!(alpha(&pad, 300, 80) > 0);
        assert_eq!(alpha(&pad, 309, 80), 0);
        pad.clear();
        assert_eq!(alpha(&pad, 49, 80), 0);
        assert_eq!(alpha(&pad, 300, 80), 0);
    }

    #[test]
    fn replay_reuses_input_with_a_different_tip_size_without_adding_history() {
        let mut pad = test_pad();
        let brush = Brush::default();
        let point = Point::new(44., 20.);
        pad.pointer(
            Pressed {
                point,
                pressure: 1.,
            },
            brush,
        )
        .unwrap();
        pad.pointer(
            Released {
                point,
                pressure: 1.,
            },
            brush,
        )
        .unwrap();
        assert!(pad.can_replay());
        assert_eq!(alpha(&pad, 100, 40), 0);
        pad.replay(Brush {
            diameter: 40,
            ..brush
        })
        .unwrap();
        assert!(alpha(&pad, 100, 40) > 0);
        assert_eq!(pad.session.past().len(), 0);
        pad.replay(brush).unwrap();
        assert_eq!(alpha(&pad, 100, 40), 0);
        pad.clear();
        assert!(!pad.can_replay());
    }

    #[test]
    fn cancellation_rolls_back_the_live_sample() {
        let mut pad = test_pad();
        let brush = Brush::default();
        pad.pointer(
            Pressed {
                point: Point::new(40., 40.),
                pressure: 1.,
            },
            brush,
        )
        .unwrap();
        assert!(alpha(&pad, 80, 80) > 0);
        pad.pointer(Cancelled, brush).unwrap();
        assert!(!pad.session.drawing());
        assert_eq!(alpha(&pad, 80, 80), 0);
    }
}
