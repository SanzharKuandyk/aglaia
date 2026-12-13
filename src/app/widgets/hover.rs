//! Report child hover changes to app state without intercepting pointer clicks.
//! Used for live canvas previews when browsing options such as blend modes.

use xilem::{
    Pod, ViewCtx, WidgetView,
    core::{MessageCtx, MessageResult, Mut, View, ViewId, ViewMarker, ViewPathTracker},
    kurbo::{Axis, Point, Size},
    masonry::{
        accesskit::{Node, Role},
        core::{
            AccessCtx, ChildrenIds, LayoutCtx, MeasureCtx, PaintCtx, PropertiesMut, PropertiesRef,
            RegisterCtx, Update, UpdateCtx, Widget, WidgetMut, WidgetPod,
        },
        imaging::Painter,
        layout::{LenReq, Length},
    },
};

use crate::app::App;

const CHILD_VIEW_ID: ViewId = ViewId::new(0x484F_5652);

pub struct Hover<V, F> {
    pub child: V,
    pub active: bool,
    pub on_hover: F,
}

pub struct HoverChild {
    child: WidgetPod<dyn Widget>,
    active: bool,
    hovered: bool,
}

impl HoverChild {
    fn child_mut<'a>(parent: &'a mut WidgetMut<'_, Self>) -> WidgetMut<'a, dyn Widget> {
        parent.ctx.get_mut(&mut parent.widget.child)
    }
}

impl Widget for HoverChild {
    type Action = bool;

    fn accepts_pointer_interaction(&self) -> bool {
        false
    }

    fn update(&mut self, ctx: &mut UpdateCtx<'_>, _: &mut PropertiesMut<'_>, event: &Update) {
        if let Update::ChildHoveredChanged(hovered) = event {
            let next = *hovered && self.active;
            if self.hovered != next {
                self.hovered = next;
                ctx.submit_action::<bool>(next);
            }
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

impl<V, F> ViewMarker for Hover<V, F> {}

impl<V, F> View<App, (), ViewCtx> for Hover<V, F>
where
    V: WidgetView<App>,
    F: Fn(&mut App, bool) -> bool + Send + Sync + 'static,
{
    type Element = Pod<HoverChild>;

    type ViewState = V::ViewState;

    fn build(&self, ctx: &mut ViewCtx, app: &mut App) -> (Self::Element, Self::ViewState) {
        let (child, state) = ctx.with_id(CHILD_VIEW_ID, |ctx| self.child.build(ctx, app));
        let pod = ctx.with_action_widget(|ctx| {
            ctx.create_pod(HoverChild {
                child: child.new_widget.erased().to_pod(),
                active: self.active,
                hovered: false,
            })
        });
        (pod, state)
    }

    fn rebuild(
        &self,
        prev: &Self,
        state: &mut Self::ViewState,
        ctx: &mut ViewCtx,
        mut element: Mut<'_, Self::Element>,
        app: &mut App,
    ) {
        element.widget.active = self.active;
        ctx.with_id(CHILD_VIEW_ID, |ctx| {
            self.child.rebuild(
                &prev.child,
                state,
                ctx,
                HoverChild::child_mut(&mut element).downcast(),
                app,
            );
        });
    }

    fn teardown(
        &self,
        state: &mut Self::ViewState,
        ctx: &mut ViewCtx,
        mut element: Mut<'_, Self::Element>,
    ) {
        ctx.with_id(CHILD_VIEW_ID, |ctx| {
            self.child
                .teardown(state, ctx, HoverChild::child_mut(&mut element).downcast());
        });
        ctx.teardown_action_source(element);
    }

    fn message(
        &self,
        state: &mut Self::ViewState,
        message: &mut MessageCtx,
        mut element: Mut<'_, Self::Element>,
        app: &mut App,
    ) -> MessageResult<()> {
        match message.take_first() {
            Some(CHILD_VIEW_ID) => self.child.message(
                state,
                message,
                HoverChild::child_mut(&mut element).downcast(),
                app,
            ),
            None => match message.take_message::<bool>() {
                Some(hovered) => {
                    if (self.on_hover)(app, *hovered) {
                        MessageResult::Action(())
                    } else {
                        MessageResult::Nop
                    }
                }
                None => MessageResult::Stale,
            },
            Some(_) => MessageResult::Stale,
        }
    }
}
