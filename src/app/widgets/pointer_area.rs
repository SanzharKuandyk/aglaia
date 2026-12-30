use std::cell::Cell;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

use xilem::core::{MessageCtx, MessageResult, Mut, View, ViewMarker};
use xilem::kurbo::{Axis, Point, Size, Vec2};
use xilem::masonry::accesskit::{Node, Role};
use xilem::masonry::core::CursorIcon;
use xilem::masonry::core::QueryCtx;
use xilem::masonry::core::pointer::{PointerId, PointerInfo, PointerType};
use xilem::masonry::core::{
    AccessCtx, ChildrenIds, EventCtx, LayoutCtx, MeasureCtx, PaintCtx, PointerButtonEvent,
    PointerEvent, PointerGesture, PointerGestureEvent, PointerScrollEvent, PointerState,
    PointerUpdate, PropertiesMut, PropertiesRef, RegisterCtx, ScrollDelta, Update, UpdateCtx,
    Widget,
};
use xilem::masonry::imaging::Painter;
use xilem::masonry::layout::{LenReq, Length};
use xilem::view::PointerButton;
use xilem::{Pod, ViewCtx};

use crate::{App, app::TouchMode, brush::Stylus};

mod cursor;
mod device;
mod motion;
mod touch;

pub use cursor::{PointerCursor, TipOutline, draw_tip_outline};
use motion::Motion;
use touch::{Finger, Touch};

const LOGICAL_PIXELS_PER_ZOOM_STEP: f64 = 40.0;
const MAX_ZOOM_STEPS_PER_EVENT: f64 = 8.0;
const ZOOM_FACTOR_PER_STEP: f64 = 1.1;
// Integrate pointer motion over at least 2 ms and smooth with a 35 ms time
// constant so coalesced OS timestamp jitter never creates velocity spikes.
const MIN_VELOCITY_DT_NS: u64 = 2_000_000;
const VELOCITY_TAU_MS: f64 = 35.0;

thread_local! {
    static LAST_CANVAS_POINTER: Cell<Option<Point>> = const { Cell::new(None) };
}

pub(crate) fn last_canvas_pointer() -> Option<Point> {
    LAST_CANVAS_POINTER.with(Cell::get)
}

#[derive(Debug, Clone, Copy)]
pub enum PointerAreaAction {
    Moved {
        point: Point,
        pressure: f64,
    },
    Zoom {
        anchor: Point,
        factor: f64,
    },
    PanPressed {
        point: Point,
    },
    TouchPressed {
        point: Point,
        pressure: f64,
    },
    Pressed {
        point: Point,
        pressure: f64,
    },
    EraserPressed {
        point: Point,
        pressure: f64,
    },
    SampleInk {
        point: Point,
    },
    Released {
        point: Point,
        pressure: f64,
    },
    Navigate {
        anchor: Point,
        delta: Vec2,
        factor: f64,
        radians: f64,
    },
    Cancelled,
}

#[derive(Debug, Clone, Copy)]
pub struct PointerSample {
    pub action: PointerAreaAction,
    pub stylus: Stylus,
}

impl From<PointerAreaAction> for PointerSample {
    fn from(action: PointerAreaAction) -> Self {
        Self {
            action,
            stylus: Stylus::default(),
        }
    }
}

// A packet is one application update, regardless of the device polling rate.
#[derive(Debug)]
pub enum PointerPacket {
    Single(PointerAreaAction, Stylus),
    Motion(Vec<PointerSample>),
    Down {
        source: PointerType,
        stylus: Stylus,
        cancel_previous: bool,
        action: Option<PointerAreaAction>,
    },
}

impl PointerPacket {
    fn dispatch(self, app: &mut App, mut callback: impl FnMut(&mut App, PointerAreaAction)) {
        match self {
            Self::Single(action, stylus) => {
                app.pen.stylus = stylus;
                callback(app, action);
            }
            Self::Motion(samples) => {
                for sample in samples {
                    app.pen.stylus = sample.stylus;
                    callback(app, sample.action);
                }
            }
            Self::Down {
                source,
                stylus,
                cancel_previous,
                action,
            } => {
                if cancel_previous {
                    callback(app, PointerAreaAction::Cancelled);
                }
                app.pen.source = Some(source);
                app.pen.stylus = stylus;
                if let Some(action) = action {
                    callback(app, action);
                }
            }
        }
    }
}

#[derive(Default)]
pub struct PointerArea {
    cursor: Option<PointerCursor>,
    cursor_at: Cell<Option<Point>>,
    travel_angle: f64,
    pointer_hover: bool,
    suppress_center: bool,
    contact: Option<PointerInfo>,
    contact_button: Option<PointerButton>,
    capture_interrupted: bool,
    pressure: f64,
    stylus: Stylus,
    last_motion: Option<(Point, u64)>,
    touch_mode: Option<TouchMode>,
    track_source: bool,
    window_coordinates: bool,
    wheel_zoom: bool,
    secondary_click: bool,
    touch: Touch,
    motion: Motion,
}

fn orientation_stylus(state: &PointerState, velocity: f64) -> Stylus {
    let altitude = f64::from(state.orientation.altitude);
    let azimuth = f64::from(state.orientation.azimuth);
    let tilt = if altitude.is_finite() {
        (1. - altitude.clamp(0., FRAC_PI_2) / FRAC_PI_2).clamp(0., 1.)
    } else {
        0.
    };
    Stylus {
        tilt,
        azimuth: if azimuth.is_finite() { azimuth } else { 0. },
        velocity: if velocity.is_finite() {
            velocity.clamp(0., 20.)
        } else {
            0.
        },
    }
}

fn pressure(pointer: PointerInfo, raw: f32) -> f64 {
    if pointer.pointer_type == PointerType::Mouse || !raw.is_finite() {
        1.
    } else {
        f64::from(raw.clamp(0., 1.))
    }
}

fn contact_source(event: &PointerButtonEvent) -> PointerType {
    if event.button == Some(PointerButton::PenEraser) {
        PointerType::Pen
    } else {
        event.pointer.pointer_type
    }
}

fn finger(ctx: &EventCtx<'_>, pointer: PointerInfo, state: &PointerState) -> Finger {
    Finger {
        pointer,
        at: ctx.local_position(state.position),
        pressure: pressure(pointer, state.pressure),
    }
}

impl PointerArea {
    fn submit_down(
        &self,
        ctx: &mut EventCtx<'_>,
        source: PointerType,
        cancel_previous: bool,
        action: Option<PointerAreaAction>,
    ) {
        let stylus = self.stylus;
        let packet = match (self.track_source, cancel_previous, action) {
            (true, cancel_previous, action) => PointerPacket::Down {
                source,
                stylus,
                cancel_previous,
                action,
            },
            (false, true, Some(action)) => PointerPacket::Motion(vec![
                PointerSample {
                    action: PointerAreaAction::Cancelled,
                    stylus,
                },
                PointerSample { action, stylus },
            ]),
            (false, true, None) => PointerPacket::Single(PointerAreaAction::Cancelled, stylus),
            (false, false, Some(action)) => PointerPacket::Single(action, stylus),
            (false, false, None) => return,
        };
        ctx.submit_action::<PointerPacket>(packet);
    }

    #[cfg(test)]
    pub(crate) fn footprint_position(&self) -> Option<Point> {
        self.cursor
            .as_ref()
            .filter(|c| c.has_footprint())
            .and(self.cursor_at.get())
    }

    /// Returns `None` while hovering or painting on the canvas with an active
    /// brush/eraser circle so Masonry hides the redundant OS crosshair.
    fn cursor_icon(&self) -> Option<CursorIcon> {
        if self
            .cursor
            .as_ref()
            .is_some_and(PointerCursor::has_footprint)
            && self.cursor_at.get().is_some()
        {
            return None;
        }
        if let (Some(PointerCursor::Transform(handles)), Some(at)) =
            (self.cursor.as_ref(), self.cursor_at.get())
        {
            return Some(handles.cursor(at));
        }
        if let (
            Some(PointerCursor::Selection {
                selection,
                inverse,
                outside,
            }),
            Some(at),
        ) = (self.cursor.as_ref(), self.cursor_at.get())
        {
            let local = *inverse * at;
            return Some(
                if selection.contains(local.x.floor() as i32, local.y.floor() as i32) {
                    CursorIcon::Move
                } else {
                    *outside
                },
            );
        }
        Some(
            self.cursor
                .as_ref()
                .map_or(CursorIcon::Crosshair, |cursor| {
                    cursor.icon(self.contact.is_some())
                }),
        )
    }

    // The contact keeps its original identity so motion and release still
    // match if the pen leaves proximity or the system recycles its ID.
    // On Windows winit 0.30 also delivers hovering stylus moves (WM_POINTERUPDATE)
    // as TouchPhase::Moved, so identify hovering pens via `is_pen` too.
    fn translated_pen(&self, event: &PointerEvent, is_pen: impl FnOnce(PointerId) -> bool) -> bool {
        if !self.track_source {
            return false;
        }
        match event {
            PointerEvent::Down(e) if e.pointer.pointer_type == PointerType::Touch => {
                e.button == Some(PointerButton::PenEraser)
                    || self.touch_mode == Some(TouchMode::AsPen)
                    || e.pointer.pointer_id.is_some_and(is_pen)
            }
            PointerEvent::Move(e) if e.pointer.pointer_type == PointerType::Touch => {
                self.contact == Some(e.pointer)
                    || self.touch_mode == Some(TouchMode::AsPen)
                    || e.pointer.pointer_id.is_some_and(is_pen)
            }
            PointerEvent::Up(e) => {
                e.pointer.pointer_type == PointerType::Touch && self.contact == Some(e.pointer)
            }
            PointerEvent::Cancel(pointer) => {
                pointer.pointer_type == PointerType::Touch && self.contact == Some(*pointer)
            }
            _ => false,
        }
    }

    fn update_cursor_position(&mut self, ctx: &mut EventCtx<'_>, event: &PointerEvent, pen: bool) {
        let Some(cursor) = self.cursor.as_ref() else {
            return;
        };
        // While a contact is active, ignore moves from other pointers (such as
        // Windows-synthesized mouse moves during a pen stroke) so the brush
        // ring never jumps away from the active drawing pointer.
        if let (Some(active), PointerEvent::Move(e)) = (self.contact, event)
            && e.pointer != active
        {
            return;
        }
        match event {
            PointerEvent::Move(e) => {
                self.pointer_hover = pen || e.pointer.pointer_type != PointerType::Touch;
            }
            PointerEvent::Down(e) | PointerEvent::Up(e) => {
                self.pointer_hover = pen || e.pointer.pointer_type != PointerType::Touch;
            }
            _ => {}
        }
        let at = match event {
            PointerEvent::Move(event)
                if pen || event.pointer.pointer_type != PointerType::Touch =>
            {
                Some(ctx.local_position(event.current.position))
            }
            // Only finger touch clears the hover ring on lift. Both mouse and
            // stylus keep their live footprint visible while adjusting size.
            PointerEvent::Up(event) if !pen && event.pointer.pointer_type == PointerType::Touch => {
                None
            }
            PointerEvent::Scroll(event) => Some(ctx.local_position(event.state.position)),
            PointerEvent::Down(event) | PointerEvent::Up(event)
                if pen || event.pointer.pointer_type != PointerType::Touch =>
            {
                Some(ctx.local_position(event.state.position))
            }
            PointerEvent::Cancel(_) | PointerEvent::Down(_) => None,
            _ => return,
        };
        // Keep the last position for tool changes without sending an App action for hover.
        let old_icon = self.cursor_icon();
        if let (Some(prev), Some(next)) = (self.cursor_at.get(), at) {
            let delta = next - prev;
            if delta.hypot2() >= 4. {
                let target = delta.atan2();
                let diff = (target - self.travel_angle + std::f64::consts::PI)
                    .rem_euclid(std::f64::consts::TAU)
                    - std::f64::consts::PI;
                self.travel_angle += diff * 0.35;
            }
        }
        if at.is_some() {
            self.suppress_center = true;
        }
        if self.wheel_zoom {
            LAST_CANVAS_POINTER.with(|slot| slot.set(at));
        }
        if self.cursor_at.replace(at) != at {
            if old_icon != self.cursor_icon() {
                ctx.request_cursor_icon_change();
            }
            if cursor.has_footprint() {
                ctx.request_paint_only();
            }
        }
    }

    fn on_touch(&mut self, ctx: &mut EventCtx<'_>, event: &PointerEvent, mode: TouchMode) -> bool {
        let pointer = match event {
            PointerEvent::Down(event) | PointerEvent::Up(event) => event.pointer,
            PointerEvent::Move(event) => event.pointer,
            PointerEvent::Cancel(pointer) => *pointer,
            _ => return false,
        };
        if pointer.pointer_type != PointerType::Touch {
            return false;
        }
        ctx.set_handled();
        let captured = ctx.is_pointer_capture_target();
        if self.contact.is_some() {
            if matches!(event, PointerEvent::Up(_) | PointerEvent::Cancel(_)) {
                // Masonry releases its single capture even for a different pointer.
                // Continue the real contact for events still routed to this widget.
                self.capture_interrupted = true;
            }
            return true;
        }
        match event {
            PointerEvent::Down(event) => {
                let cancel_previous = !captured && self.touch.end(None).is_some();
                let action = self.touch.press(finger(ctx, pointer, &event.state), mode);
                if self.touch.active() {
                    ctx.capture_pointer();
                }
                self.motion.flush(ctx);
                self.submit_down(ctx, PointerType::Touch, cancel_previous, action);
            }
            PointerEvent::Move(update) if captured => {
                for sample in update
                    .coalesced
                    .iter()
                    .chain(std::iter::once(&update.current))
                {
                    if let Some(action) = self.touch.motion(finger(ctx, pointer, sample)) {
                        self.motion.push(ctx, action);
                    }
                }
            }
            PointerEvent::Up(event) => {
                let up = captured.then(|| finger(ctx, pointer, &event.state));
                self.motion
                    .finish(ctx, self.touch.end(up).map(PointerSample::from));
            }
            PointerEvent::Cancel(_) => self
                .motion
                .finish(ctx, self.touch.end(None).map(PointerSample::from)),
            _ => {}
        }
        true
    }
}

impl Widget for PointerArea {
    type Action
        = PointerPacket
    where
        Self: Sized;

    fn get_cursor(&self, ctx: &QueryCtx<'_>, position: Point) -> Option<CursorIcon> {
        // Dismissing a modal retargets hover without a mouse move. Masonry
        // queries the cursor with the current window point on that same pass.
        if self.pointer_hover && self.cursor.is_some() && ctx.is_hovered() {
            self.cursor_at.set(Some(ctx.to_local(position)));
        }
        self.cursor_icon()
    }

    fn on_pointer_event(
        &mut self,
        ctx: &mut EventCtx<'_>,
        _: &mut PropertiesMut<'_>,
        event: &PointerEvent,
    ) {
        let window_coordinates = self.window_coordinates;
        let position = |ctx: &EventCtx<'_>, point: Point| {
            if window_coordinates {
                ctx.to_window(point)
            } else {
                point
            }
        };
        let pen = self.translated_pen(event, device::is_pen);
        self.update_cursor_position(ctx, event, pen);
        if !pen
            && let Some(mode) = self.touch_mode
            && self.on_touch(ctx, event, mode)
        {
            return;
        }
        match event {
            PointerEvent::Move(PointerUpdate {
                current,
                pointer,
                coalesced,
                ..
            }) if (ctx.is_pointer_capture_target() || self.capture_interrupted)
                && self.contact == Some(*pointer) =>
            {
                let released_outside = (self.capture_interrupted
                    || pointer.pointer_type == PointerType::Mouse)
                    && !self.contact_button.map_or(current.pressure > 0., |button| {
                        current.buttons.contains(button)
                    });
                if released_outside {
                    self.contact = None;
                    self.contact_button = None;
                    self.capture_interrupted = false;
                    self.last_motion = None;
                    self.motion
                        .finish(ctx, Some(PointerAreaAction::Cancelled.into()));
                    return;
                }
                self.pressure = pressure(*pointer, current.pressure);
                for sample in coalesced.iter().chain(std::iter::once(current)) {
                    let pt = position(ctx, ctx.local_position(sample.position));
                    let velocity = match self.last_motion {
                        Some((prev, prev_time)) => {
                            let dt_ns = sample.time.saturating_sub(prev_time);
                            if dt_ns >= MIN_VELOCITY_DT_NS {
                                let dt_ms = dt_ns as f64 / 1_000_000.;
                                let instant = pt.distance(prev) / dt_ms;
                                let alpha = 1. - (-dt_ms / VELOCITY_TAU_MS).exp();
                                self.last_motion = Some((pt, sample.time));
                                self.stylus.velocity + (instant - self.stylus.velocity) * alpha
                            } else {
                                self.stylus.velocity
                            }
                        }
                        None => {
                            self.last_motion = Some((pt, sample.time));
                            0.
                        }
                    };
                    self.stylus = orientation_stylus(sample, velocity);
                    let action = PointerAreaAction::Moved {
                        point: pt,
                        pressure: pressure(*pointer, sample.pressure),
                    };
                    self.motion.push_with_stylus(ctx, action, self.stylus);
                }
            }
            PointerEvent::Move(PointerUpdate {
                current, pointer, ..
            }) if self.contact.is_some()
                && pointer.pointer_type == PointerType::Mouse
                && current.buttons.is_empty() =>
            {
                self.contact = None;
                self.contact_button = None;
                self.capture_interrupted = false;
                self.last_motion = None;
                self.motion
                    .finish(ctx, Some(PointerAreaAction::Cancelled.into()));
            }
            PointerEvent::Gesture(PointerGestureEvent { state, gesture, .. })
                if self.wheel_zoom && self.contact.is_none() && !self.touch.active() =>
            {
                let (factor, radians) = match *gesture {
                    PointerGesture::Pinch(delta) if delta.is_finite() => {
                        ((1. + f64::from(delta)).clamp(0.25, 4.), 0.)
                    }
                    PointerGesture::Rotate(radians) if radians.is_finite() => {
                        (1., f64::from(radians))
                    }
                    _ => return,
                };
                let anchor = ctx.local_position(state.position);
                self.motion.push(
                    ctx,
                    PointerAreaAction::Navigate {
                        anchor,
                        delta: Vec2::ZERO,
                        factor,
                        radians,
                    },
                );
                ctx.set_handled();
            }
            PointerEvent::Scroll(PointerScrollEvent { state, delta, .. }) if self.wheel_zoom => {
                let steps = match delta {
                    ScrollDelta::LineDelta(_, y) => f64::from(*y),
                    ScrollDelta::PixelDelta(pixels) => {
                        pixels.y / (LOGICAL_PIXELS_PER_ZOOM_STEP * ctx.scale_factor())
                    }
                    ScrollDelta::PageDelta(..) => return,
                };

                if steps.is_finite() && steps != 0.0 {
                    let anchor = ctx.local_position(state.position);
                    let factor = ZOOM_FACTOR_PER_STEP
                        .powf(steps.clamp(-MAX_ZOOM_STEPS_PER_EVENT, MAX_ZOOM_STEPS_PER_EVENT));
                    self.motion
                        .push(ctx, PointerAreaAction::Zoom { anchor, factor });
                    ctx.set_handled();
                }
            }
            PointerEvent::Down(PointerButtonEvent {
                button,
                pointer,
                state,
            }) if *button == Some(PointerButton::Secondary)
                && (self.secondary_click
                    || (self.touch_mode.is_some()
                        && (pen || pointer.pointer_type == PointerType::Pen)))
                && self.contact.is_none()
                && !self.touch.active() =>
            {
                let point = position(ctx, ctx.local_position(state.position));
                let source = if pen {
                    PointerType::Pen
                } else {
                    pointer.pointer_type
                };
                self.submit_down(
                    ctx,
                    source,
                    false,
                    Some(PointerAreaAction::SampleInk { point }),
                );
                ctx.set_handled();
            }
            PointerEvent::Down(
                event @ PointerButtonEvent {
                    button,
                    pointer,
                    state,
                },
            ) if (self.contact.is_none() || !ctx.is_pointer_capture_target())
                && (*button == Some(PointerButton::Primary)
                    || (self.wheel_zoom
                        && *button == Some(PointerButton::Auxiliary)
                        && pointer.pointer_type == PointerType::Mouse)
                    || (self.touch_mode.is_some()
                        && *button == Some(PointerButton::PenEraser))
                    || (button.is_none()
                        && matches!(
                            pointer.pointer_type,
                            PointerType::Touch | PointerType::Pen
                        ))) =>
            {
                let source = if pen {
                    PointerType::Pen
                } else {
                    contact_source(event)
                };
                if self.touch.active()
                    && source != PointerType::Pen
                    && ctx.is_pointer_capture_target()
                {
                    return;
                }
                self.motion.flush(ctx);
                let cancelled = self.touch.end(None).is_some() || self.contact.is_some();
                ctx.capture_pointer();
                self.contact = Some(*pointer);
                self.contact_button = *button;
                self.capture_interrupted = false;
                self.pressure = pressure(*pointer, state.pressure);
                let point = position(ctx, ctx.local_position(state.position));
                self.stylus = orientation_stylus(state, 0.);
                self.last_motion = Some((point, state.time));
                let action = if *button == Some(PointerButton::Auxiliary) {
                    PointerAreaAction::PanPressed { point }
                } else if *button == Some(PointerButton::PenEraser) {
                    PointerAreaAction::EraserPressed {
                        point,
                        pressure: self.pressure,
                    }
                } else {
                    PointerAreaAction::Pressed {
                        pressure: self.pressure,
                        point,
                    }
                };
                self.submit_down(ctx, source, cancelled, Some(action));
            }
            PointerEvent::Down(event) if self.contact.is_none() && !self.touch.active() => {
                self.submit_down(ctx, contact_source(event), false, None);
            }
            PointerEvent::Up(PointerButtonEvent {
                button,
                pointer,
                state,
            }) if self.contact == Some(*pointer)
                && (button.is_none() || *button == self.contact_button) =>
            {
                self.contact = None;
                self.contact_button = None;
                self.capture_interrupted = false;
                self.last_motion = None;
                let point = position(ctx, ctx.local_position(state.position));
                self.motion.finish(
                    ctx,
                    Some(PointerSample {
                        action: PointerAreaAction::Released {
                            pressure: self.pressure,
                            point,
                        },
                        stylus: self.stylus,
                    }),
                );
            }
            PointerEvent::Up(_) if self.touch.active() => self
                .motion
                .finish(ctx, self.touch.end(None).map(PointerSample::from)),
            PointerEvent::Cancel(pointer)
                if pointer.pointer_id.is_none() || self.contact == Some(*pointer) =>
            {
                let touch_cancelled = self.touch.end(None).is_some();
                let was_drawing = self.contact.is_some() || touch_cancelled;
                self.contact = None;
                self.contact_button = None;
                self.capture_interrupted = false;
                self.motion.finish(
                    ctx,
                    was_drawing.then_some(PointerAreaAction::Cancelled.into()),
                );
            }
            _ => {}
        }
    }

    fn on_anim_frame(&mut self, ctx: &mut UpdateCtx<'_>, _: &mut PropertiesMut<'_>, _: u64) {
        self.motion.on_anim_frame(ctx);
    }

    fn register_children(&mut self, _: &mut RegisterCtx<'_>) {}

    fn children_ids(&self) -> ChildrenIds {
        ChildrenIds::new()
    }

    fn measure(
        &mut self,
        _: &mut MeasureCtx<'_>,
        _: &PropertiesRef<'_>,
        _: Axis,
        len_req: LenReq,
        _: Option<Length>,
    ) -> Length {
        match len_req {
            LenReq::FitContent(available) => available,
            _ => Length::px(0.0),
        }
    }

    fn layout(&mut self, _: &mut LayoutCtx<'_>, _: &PropertiesRef<'_>, _: Size) {}

    fn update(&mut self, ctx: &mut UpdateCtx<'_>, _: &mut PropertiesMut<'_>, event: &Update) {
        if let Update::HoveredChanged(hovered) = event
            && !hovered
            && self.wheel_zoom
        {
            LAST_CANVAS_POINTER.with(|slot| slot.set(None));
        }
        if let Update::HoveredChanged(hovered) = event
            && self.cursor.is_some()
        {
            if !hovered {
                self.cursor_at.set(None);
            }
            ctx.request_cursor_icon_change();
            ctx.request_paint_only();
        }
    }

    fn paint(&mut self, ctx: &mut PaintCtx<'_>, _: &PropertiesRef<'_>, painter: &mut Painter<'_>) {
        let Some(cursor) = self.cursor.as_ref() else {
            return;
        };
        let bounds = ctx.border_box();
        let angle = if self.travel_angle == 0. {
            FRAC_PI_4
        } else {
            self.travel_angle
        };
        if let Some(center) = self.cursor_at.get() {
            cursor.paint(
                painter,
                bounds,
                center,
                angle,
                self.stylus.tilt,
                self.stylus.azimuth,
            );
        } else if cursor.preview_at_center() && !self.suppress_center {
            cursor.paint(
                painter,
                bounds,
                bounds.center(),
                angle,
                self.stylus.tilt,
                self.stylus.azimuth,
            );
        }
    }

    fn accessibility_role(&self) -> Role {
        Role::Canvas
    }

    fn accessibility(&mut self, _: &mut AccessCtx<'_>, _: &PropertiesRef<'_>, _: &mut Node) {}
}

type MotionHandler = fn(&mut App, &[PointerSample]) -> bool;

pub struct PointerAreaView<F> {
    callback: F,
    motion: Option<MotionHandler>,
    cursor: Option<PointerCursor>,
    touch_mode: Option<TouchMode>,
    track_source: bool,
    window_coordinates: bool,
    wheel_zoom: bool,
    secondary_click: bool,
}

impl<F> PointerAreaView<F> {
    pub fn new(callback: F) -> Self {
        Self {
            callback,
            motion: None,
            cursor: None,
            touch_mode: None,
            track_source: false,
            window_coordinates: false,
            wheel_zoom: false,
            secondary_click: false,
        }
    }

    pub fn secondary_click(mut self) -> Self {
        self.secondary_click = true;
        self
    }

    /// Dragging a panel moves its own coordinate system. Keep the pointer
    /// in window coordinates throughout the drag to avoid feedback jitter.
    pub fn window_drag(mut self, icon: CursorIcon) -> Self {
        self.window_coordinates = true;
        self.with_icon(icon)
    }

    /// Only zoomable surfaces should intercept the wheel. Handles and rows
    /// must let scroll events reach the enclosing list.
    pub fn wheel_zoom(mut self) -> Self {
        self.wheel_zoom = true;
        self
    }

    pub fn with_icon(mut self, icon: CursorIcon) -> Self {
        self.cursor = Some(PointerCursor::Icon(icon));
        self
    }

    pub fn canvas(
        callback: F,
        motion: MotionHandler,
        cursor: PointerCursor,
        touch_mode: TouchMode,
    ) -> Self {
        Self {
            callback,
            motion: Some(motion),
            cursor: Some(cursor),
            touch_mode: Some(touch_mode),
            track_source: true,
            wheel_zoom: true,
            window_coordinates: false,
            secondary_click: false,
        }
    }

    pub fn track_source(mut self, touch: TouchMode) -> Self {
        self.track_source = true;
        // Test pads never pan. Only the explicit device override is relevant.
        self.touch_mode = (touch == TouchMode::AsPen).then_some(touch);
        self
    }
}

impl<F> ViewMarker for PointerAreaView<F> {}

impl<F> View<App, (), ViewCtx> for PointerAreaView<F>
where
    F: Fn(&mut App, PointerAreaAction) + Send + Sync + 'static,
{
    type Element = Pod<PointerArea>;

    type ViewState = ();

    fn build(&self, ctx: &mut ViewCtx, _: &mut App) -> (Self::Element, ()) {
        (
            ctx.with_action_widget(|ctx| {
                ctx.create_pod(PointerArea {
                    cursor: self.cursor.clone(),
                    touch_mode: self.touch_mode,
                    track_source: self.track_source,
                    window_coordinates: self.window_coordinates,
                    wheel_zoom: self.wheel_zoom,
                    secondary_click: self.secondary_click,
                    ..Default::default()
                })
            }),
            (),
        )
    }

    fn rebuild(
        &self,
        _: &Self,
        _: &mut (),
        _: &mut ViewCtx,
        mut element: Mut<'_, Self::Element>,
        _: &mut App,
    ) {
        element.widget.touch_mode = self.touch_mode;
        element.widget.track_source = self.track_source;
        element.widget.window_coordinates = self.window_coordinates;
        element.widget.wheel_zoom = self.wheel_zoom;
        element.widget.secondary_click = self.secondary_click;
        if element.widget.cursor != self.cursor {
            element.widget.cursor = self.cursor.clone();
            element.widget.suppress_center = false;
            element.ctx.request_cursor_icon_change();
            element.ctx.request_paint_only();
        }
    }

    fn teardown(&self, _: &mut (), ctx: &mut ViewCtx, element: Mut<'_, Self::Element>) {
        ctx.teardown_action_source(element);
    }

    fn message(
        &self,
        _: &mut (),
        message: &mut MessageCtx,
        _: Mut<'_, Self::Element>,
        app: &mut App,
    ) -> MessageResult<()> {
        match message.take_message::<PointerPacket>() {
            Some(action) => {
                match action.as_ref() {
                    PointerPacket::Motion(samples) => {
                        if let Some(handle) = self.motion
                            && handle(app, samples)
                        {
                            return MessageResult::Action(());
                        }
                    }
                    PointerPacket::Single(sample @ PointerAreaAction::Moved { .. }, stylus) => {
                        if let Some(handle) = self.motion
                            && handle(
                                app,
                                &[PointerSample {
                                    action: *sample,
                                    stylus: *stylus,
                                }],
                            )
                        {
                            return MessageResult::Action(());
                        }
                    }
                    _ => {}
                }
                action.dispatch(app, &self.callback);
                MessageResult::Action(())
            }
            None => MessageResult::Stale,
        }
    }
}

#[cfg(test)]
mod tests {
    use xilem::kurbo::Point;
    use xilem::masonry::core::pointer::PointerInfo;
    use xilem::masonry::core::{
        PointerButtonEvent, PointerEvent, PointerId, PointerState, PointerType,
    };
    use xilem::view::PointerButton;

    use crate::App;

    use super::{PointerArea, PointerAreaAction, PointerPacket, TouchMode, contact_source};

    #[test]
    fn recognition_uses_the_native_id_only_on_down() {
        let mut area = PointerArea {
            track_source: true,
            touch_mode: Some(TouchMode::Navigate),
            ..Default::default()
        };
        let contact = PointerButtonEvent {
            button: None,
            pointer: PointerInfo {
                pointer_type: PointerType::Touch,
                pointer_id: PointerId::new(43),
                persistent_device_id: None,
            },
            state: PointerState::default(),
        };
        let down = PointerEvent::Down(contact.clone());
        assert!(!area.translated_pen(&down, |_| false));
        assert!(area.translated_pen(&down, |id| Some(id) == contact.pointer.pointer_id));
        let hover = PointerEvent::Move(xilem::masonry::core::PointerUpdate {
            pointer: contact.pointer,
            current: PointerState::default(),
            coalesced: vec![],
            predicted: vec![],
        });
        assert!(!area.translated_pen(&hover, |_| false));
        assert!(area.translated_pen(&hover, |id| Some(id) == contact.pointer.pointer_id));
        area.contact = Some(contact.pointer);
        assert!(area.translated_pen(&PointerEvent::Up(contact), |_| panic!(
            "pen-up must keep the original source"
        )));
    }

    #[test]
    fn down_changes_the_source_after_cancelling_the_previous_contact() {
        let mut app = App::new();
        assert_eq!(app.pen.source, None);
        let event = PointerButtonEvent {
            button: Some(PointerButton::PenEraser),
            pointer: PointerInfo {
                pointer_type: PointerType::Unknown,
                pointer_id: None,
                persistent_device_id: None,
            },
            state: PointerState::default(),
        };
        app.pen.source = Some(PointerType::Touch);
        let packet = PointerPacket::Down {
            source: contact_source(&event),
            stylus: Default::default(),
            cancel_previous: true,
            action: Some(PointerAreaAction::EraserPressed {
                point: Point::ORIGIN,
                pressure: 1.,
            }),
        };
        let mut events = Vec::new();
        packet.dispatch(&mut app, |app, action| {
            let event = match action {
                PointerAreaAction::Cancelled => "cancel",
                PointerAreaAction::EraserPressed { .. } => "erase",
                _ => panic!("unexpected contact action"),
            };
            events.push((event, app.pen.source));
        });
        assert_eq!(
            events,
            [
                ("cancel", Some(PointerType::Touch)),
                ("erase", Some(PointerType::Pen)),
            ]
        );
        assert_eq!(app.pen.source, Some(PointerType::Pen));
    }
}
