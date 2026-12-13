use xilem::core::{MessageCtx, MessageResult, Mut, View, ViewMarker};
use xilem::kurbo::{Axis, Point, Size};
use xilem::masonry::accesskit::{Node, Role};
use xilem::masonry::core::pointer::{PointerInfo, PointerType};
use xilem::masonry::core::{
    AccessCtx, ChildrenIds, EventCtx, LayoutCtx, MeasureCtx, PaintCtx, PointerButtonEvent,
    PointerEvent, PointerScrollEvent, PointerUpdate, PropertiesMut, PropertiesRef, RegisterCtx,
    ScrollDelta, Update, UpdateCtx, Widget,
};
use xilem::masonry::imaging::Painter;
use xilem::masonry::layout::{LenReq, Length};
use xilem::view::PointerButton;
use xilem::{Pod, ViewCtx};

use crate::App;

const LOGICAL_PIXELS_PER_ZOOM_STEP: f64 = 40.0;
const MAX_ZOOM_STEPS_PER_EVENT: f64 = 8.0;
const ZOOM_FACTOR_PER_STEP: f64 = 1.1;

#[derive(Debug, Clone, Copy)]
pub enum PointerAreaAction {
    Moved { point: Point, pressure: f64 },
    Zoom { anchor: Point, factor: f64 },
    Pressed { point: Point, pressure: f64 },
    Released { point: Point, pressure: f64 },
    Cancelled,
}

// Dispatch each OS event once, retaining every pen sample in time order.
// Most moves have no coalesced samples and take the allocation-free branch.
#[derive(Debug)]
pub enum PointerPacket {
    Single(PointerAreaAction),
    Motion(Vec<PointerAreaAction>),
}

#[derive(Default)]
pub struct PointerArea {
    cursor_radius: Option<f64>,
    cursor_at: Option<Point>,
    contact: Option<PointerInfo>,
    pressure: f64,
}

fn pressure(pointer: PointerInfo, raw: f32) -> f64 {
    if pointer.pointer_type == PointerType::Mouse || !raw.is_finite() {
        1.
    } else {
        f64::from(raw.clamp(0., 1.))
    }
}

impl Widget for PointerArea {
    type Action
        = PointerPacket
    where
        Self: Sized;

    fn get_cursor(
        &self,
        _: &xilem::masonry::core::QueryCtx<'_>,
        _: Point,
    ) -> xilem::masonry::core::CursorIcon {
        xilem::masonry::core::CursorIcon::Crosshair
    }

    fn on_pointer_event(
        &mut self,
        ctx: &mut EventCtx<'_>,
        _: &mut PropertiesMut<'_>,
        event: &PointerEvent,
    ) {
        // Hover repaints only this overlay. It never dispatches an App action.
        if self.cursor_radius.is_some()
            && let PointerEvent::Move(update) = event
        {
            self.cursor_at = Some(ctx.local_position(update.current.position));
            ctx.request_paint_only()
        }
        match event {
            PointerEvent::Move(PointerUpdate {
                current,
                pointer,
                coalesced,
                ..
            }) if ctx.is_pointer_capture_target() && self.contact == Some(*pointer) => {
                self.pressure = pressure(*pointer, current.pressure);
                let packet = if coalesced.is_empty() {
                    PointerPacket::Single(PointerAreaAction::Moved {
                        point: ctx.local_position(current.position),
                        pressure: self.pressure,
                    })
                } else {
                    let moves = coalesced
                        .iter()
                        .chain(std::iter::once(current))
                        .map(|sample| PointerAreaAction::Moved {
                            point: ctx.local_position(sample.position),
                            pressure: pressure(*pointer, sample.pressure),
                        })
                        .collect();
                    PointerPacket::Motion(moves)
                };
                ctx.submit_action::<Self::Action>(packet);
            }
            PointerEvent::Scroll(PointerScrollEvent { state, delta, .. }) => {
                let steps = match delta {
                    ScrollDelta::LineDelta(_, y) => f64::from(*y),
                    ScrollDelta::PixelDelta(pixels) => {
                        pixels.y / (LOGICAL_PIXELS_PER_ZOOM_STEP * ctx.scale_factor())
                    }
                    ScrollDelta::PageDelta(..) => return,
                };

                if steps != 0.0 {
                    let anchor = ctx.local_position(state.position);
                    let factor = ZOOM_FACTOR_PER_STEP
                        .powf(steps.clamp(-MAX_ZOOM_STEPS_PER_EVENT, MAX_ZOOM_STEPS_PER_EVENT));
                    ctx.submit_action::<Self::Action>(PointerPacket::Single(
                        PointerAreaAction::Zoom { anchor, factor },
                    ));
                    ctx.set_handled();
                }
            }
            PointerEvent::Down(PointerButtonEvent {
                button,
                pointer,
                state,
            }) if (self.contact.is_none() || !ctx.is_pointer_capture_target())
                && (*button == Some(PointerButton::Primary)
                    || (button.is_none()
                        && matches!(
                            pointer.pointer_type,
                            PointerType::Touch | PointerType::Pen
                        ))) =>
            {
                ctx.capture_pointer();
                self.contact = Some(*pointer);
                self.pressure = pressure(*pointer, state.pressure);
                let point = ctx.local_position(state.position);
                ctx.submit_action::<Self::Action>(PointerPacket::Single(
                    PointerAreaAction::Pressed {
                        pressure: self.pressure,
                        point,
                    },
                ));
            }
            PointerEvent::Up(PointerButtonEvent {
                button,
                pointer,
                state,
            }) if self.contact == Some(*pointer)
                && (button.is_none() || *button == Some(PointerButton::Primary)) =>
            {
                self.contact = None;
                let point = ctx.local_position(state.position);
                ctx.submit_action::<Self::Action>(PointerPacket::Single(
                    PointerAreaAction::Released {
                        pressure: self.pressure,
                        point,
                    },
                ));
            }
            PointerEvent::Cancel(pointer) if self.contact == Some(*pointer) => {
                self.contact = None;
                ctx.submit_action::<Self::Action>(PointerPacket::Single(
                    PointerAreaAction::Cancelled,
                ));
            }
            _ => {}
        }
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
        if matches!(event, Update::HoveredChanged(false)) && self.cursor_at.take().is_some() {
            ctx.request_paint_only()
        }
    }

    fn paint(&mut self, ctx: &mut PaintCtx<'_>, _: &PropertiesRef<'_>, painter: &mut Painter<'_>) {
        use xilem::{
            Color,
            kurbo::{Circle, Stroke},
        };
        if let (Some(center), Some(radius)) = (self.cursor_at, self.cursor_radius)
            && radius >= 2.
        {
            painter.push_fill_clip(ctx.border_box());
            for (width, color) in [
                (2.5, Color::from_rgba8(0, 0, 0, 155)),
                (1., Color::from_rgba8(255, 255, 255, 218)),
            ] {
                painter
                    .stroke(Circle::new(center, radius), &Stroke::new(width), color)
                    .draw();
            }
            painter.pop_clip();
        }
    }

    fn accessibility_role(&self) -> Role {
        Role::Canvas
    }

    fn accessibility(&mut self, _: &mut AccessCtx<'_>, _: &PropertiesRef<'_>, _: &mut Node) {}
}

pub struct PointerAreaView<F>(pub F, pub Option<f64>);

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
                    cursor_radius: self.1,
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
        if element.widget.cursor_radius != self.1 {
            element.widget.cursor_radius = self.1;
            if self.1.is_none() {
                element.widget.cursor_at = None;
            }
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
                match *action {
                    PointerPacket::Single(action) => (self.0)(app, action),
                    PointerPacket::Motion(moves) => {
                        for action in moves {
                            (self.0)(app, action)
                        }
                    }
                }
                MessageResult::Action(())
            }
            None => MessageResult::Stale,
        }
    }
}
