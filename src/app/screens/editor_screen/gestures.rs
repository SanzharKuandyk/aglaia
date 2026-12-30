//! One active drag owns the pointer. A released override consumes the rest of
//! that drag so a pan or rotation can never become an accidental pen stroke.
use xilem::kurbo::{BezPath, Point, Rect, Vec2};

use crate::{
    app::widgets::{PointerAreaAction, PointerSample},
    brush::{Sample, StrokeFilter, Stylus},
    document::MAX_PATH_POINTS,
    editor::{FillMode, Selection, Tool, TransformMode},
};

use super::{EditorScreen, transform::ImageDrag};

#[derive(Default)]
pub(super) enum Gesture {
    #[default]
    Idle,
    Pan(Point),
    DragZoom {
        anchor: Point,
        previous_x: f64,
    },
    Rotate(Point),
    Line(Tool, Point, Point),
    Select(Point, Point),
    Lasso(LassoTrace),
    Enclose(LassoTrace),
    LassoFill(LassoTrace),
    Ink {
        points: Vec<Point>,
        widths: Vec<f32>,
        filter: StrokeFilter,
    },
    Image(ImageDrag),
    Float(ImageDrag),
    Liquify(Point),
    MovePath {
        start: Point,
        offset: Vec2,
    },
    PinchPath {
        grab: Point,
        offset: Vec2,
        radius: f64,
    },
    ErasePath,
    Suppressed,
}

/// The preview grows with the pen. Only release closes the outline and
/// computes the selected spans, so there is no moving chord across the art.
pub(super) struct LassoTrace {
    pub path: BezPath,
    pub origin: Point,
    pub farthest: Point,
    farthest_d2: f64,
    points: Vec<Point>,
}

impl LassoTrace {
    fn new(start: Point) -> Self {
        let mut path = BezPath::new();
        path.move_to(start);
        Self {
            path,
            origin: start,
            farthest: start,
            farthest_d2: 0.,
            points: vec![start],
        }
    }

    fn extend(&mut self, point: Point, zoom: f64) -> Result<(), &'static str> {
        let previous = self.points.len();
        append(&mut self.points, point, 1. / zoom)?;
        if self.points.len() != previous {
            self.path.line_to(point);
            let d2 = (point - self.origin).hypot2();
            if d2 > self.farthest_d2 {
                self.farthest_d2 = d2;
                self.farthest = point;
            }
        }
        Ok(())
    }
}

impl EditorScreen {
    /// An input packet shares a single camera transform. Keep all the bends
    /// in a lasso, but a rectangle only needs the latest opposite corner.
    pub fn selection_motion(
        &mut self,
        moves: &[PointerSample],
        adjust_pressure: impl Fn(f64) -> f64,
    ) -> Result<bool, &'static str> {
        let last = moves.last().map(|sample| &sample.action);
        match &mut self.gesture {
            Gesture::Lasso(trace) | Gesture::Enclose(trace) | Gesture::LassoFill(trace) => {
                let inverse = self.canvas.transform().inverse();
                let zoom = self.canvas.viewport.zoom();
                for event in moves {
                    if let PointerAreaAction::Moved { point, .. } = &event.action {
                        trace.extend(inverse * *point, zoom)?;
                    }
                }
            }
            Gesture::Pan(previous) => {
                if let Some(PointerAreaAction::Moved { point, .. }) = last {
                    self.canvas.pan(*point - *previous);
                    *previous = *point;
                }
            }
            Gesture::DragZoom { anchor, previous_x } => {
                if let Some(PointerAreaAction::Moved { point, .. }) = last {
                    const PIXELS_PER_DOUBLING: f64 = 180.;
                    let factor = ((point.x - *previous_x) / PIXELS_PER_DOUBLING).exp2();
                    self.canvas.zoom(*anchor, factor);
                    *previous_x = point.x;
                }
            }
            Gesture::Rotate(previous) => {
                if let Some(PointerAreaAction::Moved { point, .. }) = last {
                    let center = self.canvas.viewport.view_rect().center();
                    let (a, b) = (*previous - center, *point - center);
                    if a.hypot() > 3. && b.hypot() > 3. {
                        self.canvas.turn(b.atan2() - a.atan2());
                    }
                    *previous = *point;
                }
            }
            Gesture::Image(drag) | Gesture::Float(drag) => {
                if let Some(PointerAreaAction::Moved { point, .. }) = last {
                    drag.update(self.canvas.document_point(*point));
                }
            }
            Gesture::Liquify(previous) => {
                if let Some(PointerAreaAction::Moved { point, pressure }) = last {
                    let next = self.canvas.document_point(*point);
                    self.session
                        .liquify_dab(*previous, next, adjust_pressure(*pressure));
                    *previous = next;
                }
            }
            Gesture::Select(_, corner) => {
                if let Some(PointerAreaAction::Moved { point, .. }) = last {
                    *corner = self.canvas.document_point(*point);
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    #[cfg(test)]
    pub fn handle(&mut self, event: PointerAreaAction) -> Result<(), &'static str> {
        self.handle_with_stylus(event, Stylus::default())
    }

    pub fn handle_with_stylus(
        &mut self,
        event: PointerAreaAction,
        stylus: Stylus,
    ) -> Result<(), &'static str> {
        use PointerAreaAction::*;
        let doc_stylus = Stylus {
            azimuth: self.canvas.document_azimuth(stylus.azimuth),
            ..stylus
        };
        match event {
            PanPressed { point } if !self.busy() => self.gesture = Gesture::Pan(point),
            Pressed { point, pressure } if !self.busy() => {
                self.gesture = self.press(point, pressure, doc_stylus)?
            }
            Moved { point, pressure } => self.drag(point, pressure, doc_stylus, false)?,
            Released { point, pressure } => self.drag(point, pressure, doc_stylus, true)?,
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

    fn press(
        &mut self,
        point: Point,
        pressure: f64,
        stylus: Stylus,
    ) -> Result<Gesture, &'static str> {
        let at = self.canvas.document_point(point);
        let inside = self.session.document.paint_bounds().contains(at);
        let tool = self.tool();
        if !matches!(tool, Tool::Zoom | Tool::Hand | Tool::Rotate)
            && self.session.finish_draft().is_some()
        {
            return Err("Apply or cancel Finish before drawing");
        }
        if !matches!(tool, Tool::Zoom | Tool::Hand | Tool::Rotate)
            && self.session.liquify_draft().is_some()
        {
            self.session.liquify_dab(at, at, pressure);
            return Ok(Gesture::Liquify(at));
        }
        if !matches!(tool, Tool::Zoom | Tool::Hand | Tool::Rotate)
            && let Some(floating) = self.session.floating()
        {
            if floating.mode == TransformMode::Move {
                if floating.original_selection().is_none() || floating.contains(at) {
                    return Ok(Gesture::Float(ImageDrag::begin_floating_move(floating, at)));
                }
                self.session.commit_transform()?;
                return Ok(Gesture::Suppressed);
            }
            if let Some(drag) = ImageDrag::begin_floating(floating, at, self.canvas.viewport.zoom())
            {
                return Ok(Gesture::Float(drag));
            }
            self.session.commit_transform()?;
            return Ok(Gesture::Suppressed);
        }
        let layer = self.session.current_layer();
        match tool {
            Tool::Zoom => Ok(Gesture::DragZoom {
                anchor: point,
                previous_x: point.x,
            }),
            Tool::Hand => Ok(Gesture::Pan(point)),
            Tool::Rotate => Ok(Gesture::Rotate(point)),
            Tool::Lasso | Tool::Select => {
                // Dragging inside an active selection lifts painted pixels for
                // free move with only the selection outline (no transform cage).
                if let Some(selection) = &self.session.selection
                    && selection.contains(at.x.floor() as i32, at.y.floor() as i32)
                    && layer.is_raster()
                    && layer.visible
                    && !layer.locked
                    && !layer.alpha_locked
                    && self.session.begin_move().is_ok()
                {
                    let floating = self.session.floating().expect("just created");
                    return Ok(Gesture::Float(ImageDrag::begin_floating_move(floating, at)));
                }
                if tool == Tool::Lasso {
                    Ok(Gesture::Lasso(LassoTrace::new(at)))
                } else {
                    Ok(Gesture::Select(at, at))
                }
            }
            Tool::Fill if self.session.fill_options.mode == FillMode::Enclose => {
                Ok(Gesture::Enclose(LassoTrace::new(at)))
            }
            Tool::Fill if self.session.fill_options.mode == FillMode::Lasso => {
                self.session
                    .validate_lasso_fill(self.session.fill_options.lasso_mode)?;
                Ok(Gesture::LassoFill(LassoTrace::new(at)))
            }
            Tool::Fill => Ok(Gesture::Idle), // The worker accepts a snapshot in App::pointer.
            Tool::Object if let Some(image) = layer.image() => {
                if layer.locked || !layer.visible {
                    return Err("Show and unlock the image first");
                }
                let focused = self.image_focused();
                if let Some(drag) =
                    ImageDrag::begin(image, at, self.canvas.viewport.zoom(), focused)
                {
                    self.focus_image(true);
                    Ok(Gesture::Image(drag))
                } else {
                    self.clear_image_focus();
                    Ok(Gesture::Idle)
                }
            }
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
            Tool::Object if layer.is_raster() => {
                if self.session.begin_move().is_ok() {
                    let floating = self.session.floating().expect("just created");
                    Ok(Gesture::Float(ImageDrag::begin_floating_move(floating, at)))
                } else {
                    Err("No painted pixels on this layer to move")
                }
            }
            Tool::Object => self.pick_path(at),
            _ if layer.image().is_some() => Err("Rasterize the image or paint on a new layer"),
            Tool::Eraser if layer.is_vector() => {
                let _ = self
                    .session
                    .erase_path_segment(at, 4. / self.canvas.viewport.zoom())?;
                Ok(Gesture::ErasePath)
            }
            _ if layer.is_vector() && self.session.selection.is_some() => {
                Err("Deselect before drawing a vector path")
            }
            tool @ (Tool::Line | Tool::Rectangle | Tool::Ellipse) => {
                Ok(Gesture::Line(tool, at, at))
            }
            Tool::Brush if layer.is_vector() => {
                let zoom = self.canvas.viewport.zoom();
                let mut filter = StrokeFilter::default();
                let mut start = Sample::with_stylus(at, pressure, stylus);
                if zoom > 1. {
                    start.velocity /= zoom;
                }
                let out = filter.push(start, self.session.brush.smoothing, zoom);
                let width = (self.session.brush.radius(out.pressure, out.velocity) * 2.) as f32;
                Ok(Gesture::Ink {
                    points: vec![at],
                    widths: vec![width],
                    filter,
                })
            }
            Tool::Brush | Tool::Eraser => {
                self.session.begin_sample(
                    Sample::with_stylus(at, pressure, stylus),
                    self.canvas.viewport.zoom(),
                )?;
                Ok(Gesture::Idle)
            }
        }
    }

    fn pick_path(&mut self, at: Point) -> Result<Gesture, &'static str> {
        if !self.session.current_layer().is_vector() {
            return Err("Select an image or vector layer");
        }
        if self
            .session
            .select_path(at, 4. / self.canvas.viewport.zoom())
        {
            if self.pinch_path {
                let radius = (self.session.brush.diameter as f64 * 2.5).max(36.);
                Ok(Gesture::PinchPath {
                    grab: at,
                    offset: Vec2::ZERO,
                    radius,
                })
            } else {
                Ok(Gesture::MovePath {
                    start: at,
                    offset: Vec2::ZERO,
                })
            }
        } else {
            Ok(Gesture::Idle)
        }
    }

    fn drag(
        &mut self,
        point: Point,
        pressure: f64,
        stylus: Stylus,
        end: bool,
    ) -> Result<(), &'static str> {
        use Gesture::*;
        let at = self.canvas.document_point(point);
        let bounds = self.session.document.paint_bounds();
        let zoom = self.canvas.viewport.zoom();
        let mut gesture = std::mem::take(&mut self.gesture);
        match &mut gesture {
            DragZoom { anchor, previous_x } => {
                const PIXELS_PER_DOUBLING: f64 = 180.;
                let factor = ((point.x - *previous_x) / PIXELS_PER_DOUBLING).exp2();
                self.canvas.zoom(*anchor, factor);
                *previous_x = point.x;
            }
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
            Lasso(trace) => {
                trace.extend(at, zoom)?;
                if end {
                    if trace.points.len() < 3 && self.session.selection.is_some() {
                        self.session.set_selection("Deselect", None);
                    } else {
                        let selection = Selection::lasso(&trace.points, bounds)?;
                        self.session.set_selection("Select", Some(selection));
                    }
                }
            }
            Enclose(trace) => {
                trace.extend(at, zoom)?;
                if end {
                    self.pending_enclose = Some(Selection::lasso(&trace.points, bounds)?);
                }
            }
            LassoFill(trace) => {
                trace.extend(at, zoom)?;
                if end {
                    self.session
                        .commit_lasso_fill(&trace.points, self.session.fill_options.lasso_mode)?;
                }
            }
            Select(start, p) => {
                *p = at;
                if end {
                    let region = Rect::from_points(*start, at).expand().intersect(bounds);
                    let next = (region.area() > 0.).then(|| region.into());
                    let label = if next.is_some() { "Select" } else { "Deselect" };
                    self.session.set_selection(label, next);
                }
            }
            Ink {
                points,
                widths,
                filter,
            } => {
                let mut next = Sample::with_stylus(at, pressure, stylus);
                if zoom > 1. {
                    next.velocity /= zoom;
                }
                if end && self.session.brush.smoothing > 0 && filter.last().is_some() {
                    for step in filter.drain_release(next, zoom) {
                        let prev_len = points.len();
                        append(points, step.position, 0.001)?;
                        let w =
                            (self.session.brush.radius(step.pressure, step.velocity) * 2.) as f32;
                        if points.len() != prev_len {
                            widths.push(w);
                        } else if points.len() > 1
                            && let Some(last_w) = widths.last_mut()
                        {
                            *last_w = last_w.min(w);
                        }
                    }
                } else {
                    let out = filter.push(next, self.session.brush.smoothing, zoom);
                    let prev_len = points.len();
                    append(points, out.position, if end { 0.001 } else { 0.45 / zoom })?;
                    let w = (self.session.brush.radius(out.pressure, out.velocity) * 2.) as f32;
                    if points.len() != prev_len {
                        widths.push(w);
                    } else if end
                        && points.len() > 1
                        && let Some(last_w) = widths.last_mut()
                    {
                        *last_w = last_w.min(w);
                    }
                }
                if end {
                    self.session.add_path_with_widths(
                        std::mem::take(points),
                        Some(std::mem::take(widths)),
                    )?
                }
            }
            Image(drag) => {
                drag.update(at);
                if end {
                    self.session.transform_image(drag.preview)?;
                }
            }
            Float(drag) => {
                drag.update(at);
                if end {
                    self.session
                        .apply_floating_drag(drag.preview, drag.scale_x, drag.scale_y);
                }
            }
            Liquify(previous) => {
                self.session.liquify_dab(*previous, at, pressure);
                *previous = at;
                if end {
                    self.session.end_liquify_stroke();
                }
            }
            MovePath { start, offset } => {
                *offset = at - *start;
                if end {
                    self.session.adjust_path(Some(*offset))?
                }
            }
            PinchPath {
                grab,
                offset,
                radius,
            } => {
                *offset = at - *grab;
                if end {
                    self.session.pinch_selected_path(*grab, *offset, *radius)?
                }
            }
            ErasePath => {
                let _ = self.session.erase_path_segment(at, 4. / zoom)?;
            }
            Idle => {
                self.session
                    .input_sample(Sample::with_stylus(at, pressure, stylus), end)?;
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
