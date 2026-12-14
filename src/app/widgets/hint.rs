//! Delayed hover tooltip wrapper. Waits briefly before reporting a hint so
//! fast pointer motion across toolbars never flickers or triggers rebuilds.

use std::time::Duration;

use xilem::{
    Pod, ViewCtx, WidgetView,
    core::{MessageCtx, MessageResult, Mut, View, ViewId, ViewMarker, ViewPathTracker},
    kurbo::{Axis, Point, Rect, Size},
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

const CHILD_VIEW_ID: ViewId = ViewId::new(0x4849_4E54);
const SHOW_DELAY: Duration = Duration::from_millis(550);

#[derive(Clone, Debug, PartialEq)]
pub struct ActiveHint {
    pub title: String,
    pub detail: String,
    pub anchor: Rect,
}

#[derive(Clone, Debug)]
pub enum HintAction {
    Show(ActiveHint),
    Hide(String),
}

pub struct Hint<V> {
    pub child: V,
    pub title: String,
    pub detail: String,
}

pub struct HintChild {
    child: WidgetPod<dyn Widget>,
    title: String,
    detail: String,
    hovered: bool,
    shown: bool,
    elapsed: Duration,
    size: Size,
}

impl HintChild {
    fn child_mut<'a>(parent: &'a mut WidgetMut<'_, Self>) -> WidgetMut<'a, dyn Widget> {
        parent.ctx.get_mut(&mut parent.widget.child)
    }

    fn dismiss(&mut self, ctx: &mut UpdateCtx<'_>) {
        self.hovered = false;
        self.elapsed = Duration::ZERO;
        if self.shown {
            self.shown = false;
            ctx.submit_action::<HintAction>(HintAction::Hide(self.title.clone()));
        }
    }
}

impl Widget for HintChild {
    type Action = HintAction;

    fn accepts_pointer_interaction(&self) -> bool {
        false
    }

    fn update(&mut self, ctx: &mut UpdateCtx<'_>, _: &mut PropertiesMut<'_>, event: &Update) {
        match event {
            Update::ChildHoveredChanged(true) => {
                self.hovered = true;
                self.elapsed = Duration::ZERO;
                ctx.request_anim_frame();
            }
            Update::ChildHoveredChanged(false) | Update::DisabledChanged(true) => {
                self.dismiss(ctx);
            }
            Update::ChildActiveChanged(true) => {
                // Pressing a button immediately clears its tooltip so menus stay uncluttered.
                self.dismiss(ctx);
            }
            _ => {}
        }
    }

    fn on_anim_frame(&mut self, ctx: &mut UpdateCtx<'_>, _: &mut PropertiesMut<'_>, interval: u64) {
        if !self.hovered || self.shown {
            return;
        }
        self.elapsed += Duration::from_nanos(interval);
        if self.elapsed >= SHOW_DELAY {
            self.shown = true;
            let anchor = Rect::from_origin_size(ctx.to_window(Point::ORIGIN), self.size);
            ctx.submit_action::<HintAction>(HintAction::Show(ActiveHint {
                title: self.title.clone(),
                detail: self.detail.clone(),
                anchor,
            }));
        } else {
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
        self.size = size;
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

impl<V> ViewMarker for Hint<V> {}

impl<V: WidgetView<App>> View<App, (), ViewCtx> for Hint<V> {
    type Element = Pod<HintChild>;

    type ViewState = V::ViewState;

    fn build(&self, ctx: &mut ViewCtx, app: &mut App) -> (Self::Element, Self::ViewState) {
        let (child, state) = ctx.with_id(CHILD_VIEW_ID, |ctx| self.child.build(ctx, app));
        let pod = ctx.with_action_widget(|ctx| {
            ctx.create_pod(HintChild {
                child: child.new_widget.erased().to_pod(),
                title: self.title.clone(),
                detail: self.detail.clone(),
                hovered: false,
                shown: false,
                elapsed: Duration::ZERO,
                size: Size::ZERO,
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
        if element.widget.title != self.title {
            element.widget.title.clone_from(&self.title);
        }
        if element.widget.detail != self.detail {
            element.widget.detail.clone_from(&self.detail);
        }
        ctx.with_id(CHILD_VIEW_ID, |ctx| {
            self.child.rebuild(
                &prev.child,
                state,
                ctx,
                HintChild::child_mut(&mut element).downcast(),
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
                .teardown(state, ctx, HintChild::child_mut(&mut element).downcast());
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
                HintChild::child_mut(&mut element).downcast(),
                app,
            ),
            None => match message.take_message::<HintAction>().map(|b| *b) {
                Some(HintAction::Show(next)) => {
                    if app.hint.as_ref() != Some(&next) {
                        app.hint = Some(next);
                        MessageResult::Action(())
                    } else {
                        MessageResult::Nop
                    }
                }
                Some(HintAction::Hide(title)) => {
                    if app.hint.as_ref().is_some_and(|h| h.title == title) {
                        app.hint = None;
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

/// Non-interactive floating wrapper so a tooltip never steals pointer events.
pub struct Passive<V>(pub V);

pub struct PassiveChild {
    child: WidgetPod<dyn Widget>,
}

impl PassiveChild {
    fn child_mut<'a>(parent: &'a mut WidgetMut<'_, Self>) -> WidgetMut<'a, dyn Widget> {
        parent.ctx.get_mut(&mut parent.widget.child)
    }
}

impl Widget for PassiveChild {
    type Action = ();

    fn accepts_pointer_interaction(&self) -> bool {
        false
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
    }

    fn paint(&mut self, _: &mut PaintCtx<'_>, _: &PropertiesRef<'_>, _: &mut Painter<'_>) {}

    fn accessibility_role(&self) -> Role {
        Role::Tooltip
    }

    fn accessibility(&mut self, _: &mut AccessCtx<'_>, _: &PropertiesRef<'_>, _: &mut Node) {}
}

impl<V> ViewMarker for Passive<V> {}

impl<V: WidgetView<App>> View<App, (), ViewCtx> for Passive<V> {
    type Element = Pod<PassiveChild>;

    type ViewState = V::ViewState;

    fn build(&self, ctx: &mut ViewCtx, app: &mut App) -> (Self::Element, Self::ViewState) {
        let (child, state) = ctx.with_id(CHILD_VIEW_ID, |ctx| self.0.build(ctx, app));
        let pod = ctx.create_pod(PassiveChild {
            child: child.new_widget.erased().to_pod(),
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
        ctx.with_id(CHILD_VIEW_ID, |ctx| {
            self.0.rebuild(
                &prev.0,
                state,
                ctx,
                PassiveChild::child_mut(&mut element).downcast(),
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
            self.0
                .teardown(state, ctx, PassiveChild::child_mut(&mut element).downcast());
        });
    }

    fn message(
        &self,
        state: &mut Self::ViewState,
        message: &mut MessageCtx,
        mut element: Mut<'_, Self::Element>,
        app: &mut App,
    ) -> MessageResult<()> {
        match message.take_first() {
            Some(CHILD_VIEW_ID) => self.0.message(
                state,
                message,
                PassiveChild::child_mut(&mut element).downcast(),
                app,
            ),
            _ => MessageResult::Stale,
        }
    }
}
