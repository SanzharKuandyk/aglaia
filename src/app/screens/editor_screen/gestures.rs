//! One active drag owns the pointer. A released override consumes the rest of
//! that drag so a pan or rotation can never become an accidental pen stroke.
use super::EditorScreen;
use crate::{
    app::widgets::PointerAreaAction,
    brush::Sample,
    document::MAX_PATH_POINTS,
    editor::{Selection, Tool},
};
use xilem::kurbo::{Point, Vec2};

#[derive(Default)]
pub(super) enum Gesture {
    #[default]
    Idle,
    Pan(Point),
    Rotate(Point),
    Line(Tool, Point, Point),
    Select(Point, Point),
    Lasso(Vec<Point>),
    Ink(Vec<Point>),
    MovePath {
        start: Point,
        offset: Vec2,
    },
    Suppressed,
}

impl EditorScreen {
    pub fn handle(&mut self, event: PointerAreaAction) -> Result<(), &'static str> {
        use PointerAreaAction::*;
        match event {
            Pressed { point, pressure } if !self.busy() => {
                self.gesture = self.press(point, pressure)?
            }
            Moved { point, pressure } => self.drag(point, pressure, false)?,
            Released { point, pressure } => self.drag(point, pressure, true)?,
            Navigate {
                anchor,
                delta,
                factor,
                radians,
            } if !self.busy() => self.canvas.navigate(anchor, delta, factor, radians),
            SampleInk { point } if !self.busy() => {
                let at = self.canvas.document_point(point);
                if self.session.document.paint_bounds().contains(at) {
                    self.session.brush.ink = self
                        .session
                        .document
                        .sample(at.x.floor() as i32, at.y.floor() as i32);
                }
            }
            Zoom { anchor, factor } if !self.busy() => self.canvas.zoom(anchor, factor),
            Cancelled => self.cancel(),
            _ => {}
        }
        Ok(())
    }

    fn press(&mut self, point: Point, pressure: f64) -> Result<Gesture, &'static str> {
        let at = self.canvas.document_point(point);
        let inside = self.session.document.paint_bounds().contains(at);
        let layer = self.session.current_layer();
        match self.tool() {
            Tool::Hand => Ok(Gesture::Pan(point)),
            Tool::Rotate => Ok(Gesture::Rotate(point)),
            Tool::Lasso => Ok(Gesture::Lasso(vec![at])),
            Tool::Select => Ok(Gesture::Select(at, at)),
            Tool::Fill => Ok(Gesture::Idle), // The worker accepts a snapshot in App::pointer.
            _ if !inside => Ok(Gesture::Idle),
            Tool::Picker => {
                self.session.brush.ink = self
                    .session
                    .document
                    .sample(at.x.floor() as i32, at.y.floor() as i32);
                if self.held.is_none() {
                    self.session.tool = Tool::Brush
                }
                Ok(Gesture::Idle)
            }
            _ if layer.locked => Err("Unlock the layer first"),
            _ if !layer.visible => Err("Show the selected layer first"),
            Tool::Object => self.pick_path(at),
            Tool::Eraser if layer.is_vector() => {
                if self
                    .session
                    .select_path(at, 2. / self.canvas.viewport.zoom())
                {
                    self.session.remove_path()?
                }
                Ok(Gesture::Suppressed)
            }
            _ if layer.is_vector() && self.session.selection.is_some() => {
                Err("Deselect before drawing a vector path")
            }
            tool @ (Tool::Line | Tool::Rectangle | Tool::Ellipse) => {
                Ok(Gesture::Line(tool, at, at))
            }
            Tool::Brush if layer.is_vector() => Ok(Gesture::Ink(vec![at])),
            Tool::Brush | Tool::Eraser => {
                self.session
                    .begin_at_scale(at, pressure, self.canvas.viewport.zoom())?;
                Ok(Gesture::Idle)
            }
        }
    }

    fn pick_path(&mut self, at: Point) -> Result<Gesture, &'static str> {
        if !self.session.current_layer().is_vector() {
            return Err("Pick a vector layer to edit paths");
        }
        if self
            .session
            .select_path(at, 4. / self.canvas.viewport.zoom())
        {
            Ok(Gesture::MovePath {
                start: at,
                offset: Vec2::ZERO,
            })
        } else {
            Ok(Gesture::Idle)
        }
    }

    fn drag(&mut self, point: Point, pressure: f64, end: bool) -> Result<(), &'static str> {
        use Gesture::*;
        let at = self.canvas.document_point(point);
        let bounds = self.session.document.paint_bounds();
        let zoom = self.canvas.viewport.zoom();
        let mut gesture = std::mem::take(&mut self.gesture);
        match &mut gesture {
            Pan(previous) => {
                self.canvas.pan(point - *previous);
                *previous = point;
            }
            Rotate(previous) => {
                let center = self.canvas.viewport.view_rect().center();
                let (a, b) = (*previous - center, point - center);
                if a.hypot() > 3. && b.hypot() > 3. {
                    self.canvas.turn(b.atan2() - a.atan2())
                }
                *previous = point;
            }
            Line(tool, start, p) => {
                *p = at;
                if end {
                    self.session.commit_outline(*tool, *start, *p)?;
                }
            }
            Lasso(points) => {
                append(points, at, 1. / zoom)?;
                if end {
                    self.session.selection = Some(Selection::lasso(points, bounds)?);
                    self.session.tool = Tool::Brush;
                }
            }
            Select(start, p) => {
                *p = at;
                if end {
                    let region = xilem::kurbo::Rect::from_points(*start, at)
                        .expand()
                        .intersect(bounds);
                    self.session.selection = (region.area() > 0.).then(|| region.into());
                    self.session.tool = Tool::Brush;
                }
            }
            Ink(points) => {
                let last = *points.last().expect("press starts a path");
                let target = if end {
                    at
                } else {
                    let next = Sample {
                        position: at,
                        pressure,
                    };
                    next.stabilized(
                        Sample {
                            position: last,
                            pressure,
                        },
                        self.session.brush.smoothing,
                        zoom,
                    )
                    .position
                };
                append(points, target, if end { 0.001 } else { 0.45 / zoom })?;
                if end {
                    self.session.add_path(std::mem::take(points))?
                }
            }
            MovePath { start, offset } => {
                *offset = at - *start;
                if end {
                    self.session.adjust_path(Some(*offset))?
                }
            }
            Idle => {
                self.session.input(at, pressure, end)?;
                if end {
                    self.session.finish()
                }
            }
            Suppressed => {}
        }
        if !end {
            self.gesture = gesture
        }
        Ok(())
    }
}
fn append(points: &mut Vec<Point>, point: Point, spacing: f64) -> Result<(), &'static str> {
    if points
        .last()
        .is_some_and(|last| last.distance(point) < spacing)
    {
        return Ok(());
    }
    if points.len() >= MAX_PATH_POINTS {
        return Err("Path too long. Use a shorter stroke.");
    }
    points.push(point);
    Ok(())
}
