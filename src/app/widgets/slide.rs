//! Animate a child in composition. UI state decides the destination once.
//! Masonry advances only the moving widget and stops scheduling frames at rest.
//! A captured pointer drives the source directly so it never trails the mouse.

use std::time::Duration;

use xilem::{
    Pod, ViewCtx, WidgetView,
    core::{MessageCtx, MessageResult, Mut, View, ViewMarker},
    kurbo::{Affine, Axis, Point, Size},
    masonry::{
        accesskit::{Node, Role},
        core::{
            AccessCtx, ChildrenIds, LayoutCtx, MeasureCtx, PaintCtx, PropertiesMut, PropertiesRef,
            RegisterCtx, Update, UpdateCtx, Widget, WidgetMut, WidgetPod,
        },
        imaging::Painter,
        layout::{LenReq, Length},
        properties::Dimensions,
    },
};

use crate::app::App;

const SETTLE: Duration = Duration::from_millis(120);
const MENU_LIFT: f64 = -5.;

#[derive(Clone, Copy, PartialEq)]
pub enum Offset {
    Follow(f64),
    Ease(f64),
    Enter,
}

impl Offset {
    fn target(self) -> f64 {
        match self {
            Self::Follow(y) | Self::Ease(y) => y,
            Self::Enter => 0.,
        }
    }
}

pub struct Slide<V>(pub V, pub Offset);

pub struct SlidingChild {
    child: WidgetPod<dyn Widget>,
    start: f64,
    target: f64,
    elapsed: Duration,
}

impl SlidingChild {
    fn child_mut<'a>(parent: &'a mut WidgetMut<'_, Self>) -> WidgetMut<'a, dyn Widget> {
        parent.ctx.get_mut(&mut parent.widget.child)
    }

    fn position(&self) -> f64 {
        let remaining = 1. - self.elapsed.as_secs_f64() / SETTLE.as_secs_f64();
        self.target + (self.start - self.target) * remaining.powi(3)
    }
}

impl Widget for SlidingChild {
    type Action = ();

    fn accepts_pointer_interaction(&self) -> bool {
        false
    }

    fn update(&mut self, ctx: &mut UpdateCtx<'_>, _: &mut PropertiesMut<'_>, event: &Update) {
        if matches!(event, Update::WidgetAdded) && self.start != self.target {
            ctx.set_transform(Affine::translate((0., self.start)));
            ctx.request_anim_frame();
        }
    }

    fn on_anim_frame(&mut self, ctx: &mut UpdateCtx<'_>, _: &mut PropertiesMut<'_>, interval: u64) {
        self.elapsed = (self.elapsed + Duration::from_nanos(interval)).min(SETTLE);
        ctx.set_transform(Affine::translate((0., self.position())));
        if self.elapsed < SETTLE {
            ctx.request_anim_frame();
        }
    }

    fn register_children(&mut self, ctx: &mut RegisterCtx<'_>) {
        ctx.register_child(&mut self.child);
    }

    fn children_ids(&self) -> ChildrenIds {
        ChildrenIds::from_slice(&[self.child.id()])
    }

    fn measure(
        &mut self,
        ctx: &mut MeasureCtx<'_>,
        _: &PropertiesRef<'_>,
        axis: Axis,
        _: LenReq,
        cross: Option<Length>,
    ) -> Length {
        ctx.redirect_measurement(&mut self.child, axis, cross)
    }

    fn layout(&mut self, ctx: &mut LayoutCtx<'_>, _: &PropertiesRef<'_>, size: Size) {
        ctx.run_layout(&mut self.child, size);
        ctx.place_child(&mut self.child, Point::ORIGIN);
        ctx.derive_baselines(&self.child);
    }

    fn paint(&mut self, _: &mut PaintCtx<'_>, _: &PropertiesRef<'_>, _: &mut Painter<'_>) {}

    fn accessibility_role(&self) -> Role {
        Role::GenericContainer
    }

    fn accessibility(&mut self, _: &mut AccessCtx<'_>, _: &PropertiesRef<'_>, _: &mut Node) {}
}

impl<V> ViewMarker for Slide<V> {}

impl<V: WidgetView<App>> View<App, (), ViewCtx> for Slide<V> {
    type Element = Pod<SlidingChild>;
    type ViewState = V::ViewState;

    fn build(&self, ctx: &mut ViewCtx, app: &mut App) -> (Self::Element, Self::ViewState) {
        let (child, state) = self.0.build(ctx, app);
        let target = self.1.target();
        let wrapper = SlidingChild {
            child: child.new_widget.erased().to_pod(),
            start: if self.1 == Offset::Enter {
                MENU_LIFT
            } else {
                0.
            },
            target,
            elapsed: Duration::ZERO,
        };
        (Pod::new_with_props(wrapper, Dimensions::MAX), state)
    }

    fn rebuild(
        &self,
        prev: &Self,
        state: &mut Self::ViewState,
        ctx: &mut ViewCtx,
        mut el: Mut<'_, Self::Element>,
        app: &mut App,
    ) {
        self.0.rebuild(
            &prev.0,
            state,
            ctx,
            SlidingChild::child_mut(&mut el).downcast(),
            app,
        );
        if self.1 == prev.1 {
            return;
        }
        let w = &mut el.widget;
        let target = self.1.target();
        // Pressing a row switches its neighbors into easing mode. Leave
        // stationary rows asleep until the pointer actually crosses them.
        if w.target == target && w.position() == target {
            return;
        }
        w.start = w.position();
        w.target = target;
        if matches!(self.1, Offset::Follow(_)) {
            w.elapsed = SETTLE;
            el.ctx.set_transform(Affine::translate((0., w.target)));
        } else {
            w.elapsed = Duration::ZERO;
            el.ctx.request_anim_frame();
        }
    }

    fn teardown(
        &self,
        state: &mut Self::ViewState,
        ctx: &mut ViewCtx,
        mut el: Mut<'_, Self::Element>,
    ) {
        self.0
            .teardown(state, ctx, SlidingChild::child_mut(&mut el).downcast());
    }

    fn message(
        &self,
        state: &mut Self::ViewState,
        msg: &mut MessageCtx,
        mut el: Mut<'_, Self::Element>,
        app: &mut App,
    ) -> MessageResult<()> {
        self.0
            .message(state, msg, SlidingChild::child_mut(&mut el).downcast(), app)
    }
}
