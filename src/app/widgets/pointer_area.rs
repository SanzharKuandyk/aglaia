use xilem::core::{MessageCtx, MessageResult, Mut, View, ViewMarker};
use xilem::kurbo::{Axis, Point, Size};
use xilem::masonry::accesskit::{Node, Role};
use xilem::masonry::core::{
    AccessCtx, ChildrenIds, EventCtx, LayoutCtx, MeasureCtx, PaintCtx, PointerEvent,
    PointerScrollEvent, PointerUpdate, PropertiesMut, PropertiesRef, RegisterCtx, ScrollDelta,
    Widget,
};
use xilem::masonry::imaging::Painter;
use xilem::masonry::layout::{LenReq, Length};
use xilem::{Pod, ViewCtx};

use crate::App;

const LOGICAL_PIXELS_PER_ZOOM_STEP: f64 = 40.0;
const MAX_ZOOM_STEPS_PER_EVENT: f64 = 8.0;
const ZOOM_FACTOR_PER_STEP: f64 = 1.1;

#[derive(Debug, Clone, Copy)]
pub enum PointerAreaAction {
    Moved(Point),
    Zoom { anchor: Point, factor: f64 },
}

pub struct PointerArea;

impl Widget for PointerArea {
    type Action
        = PointerAreaAction
    where
        Self: Sized;

    fn on_pointer_event(
        &mut self,
        ctx: &mut EventCtx<'_>,
        _: &mut PropertiesMut<'_>,
        event: &PointerEvent,
    ) {
        match event {
            PointerEvent::Move(PointerUpdate { current, .. }) => {
                let point = ctx.local_position(current.position);
                ctx.submit_action::<Self::Action>(PointerAreaAction::Moved(point));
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
                    ctx.submit_action::<Self::Action>(PointerAreaAction::Zoom { anchor, factor });
                    ctx.set_handled();
                }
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

    fn paint(&mut self, _: &mut PaintCtx<'_>, _: &PropertiesRef<'_>, _: &mut Painter<'_>) {}

    fn accessibility_role(&self) -> Role {
        Role::Canvas
    }

    fn accessibility(&mut self, _: &mut AccessCtx<'_>, _: &PropertiesRef<'_>, _: &mut Node) {}
}

pub struct PointerAreaView<F>(pub F);

impl<F> ViewMarker for PointerAreaView<F> {}

impl<F> View<App, (), ViewCtx> for PointerAreaView<F>
where
    F: Fn(&mut App, PointerAreaAction) + Send + Sync + 'static,
{
    type Element = Pod<PointerArea>;
    type ViewState = ();

    fn build(&self, ctx: &mut ViewCtx, _: &mut App) -> (Self::Element, ()) {
        (
            ctx.with_action_widget(|ctx| ctx.create_pod(PointerArea)),
            (),
        )
    }

    fn rebuild(
        &self,
        _: &Self,
        _: &mut (),
        _: &mut ViewCtx,
        _: Mut<'_, Self::Element>,
        _: &mut App,
    ) {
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
        match message.take_message::<PointerAreaAction>() {
            Some(action) => {
                (self.0)(app, *action);
                MessageResult::Action(())
            }
            None => MessageResult::Stale,
        }
    }
}
