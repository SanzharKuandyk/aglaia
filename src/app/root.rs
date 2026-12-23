// Main root widget for app
// Made to be the main source of events app can handle
// For example app-wide hotkeys handling

use xilem::core::{MessageCtx, MessageResult, Mut, View, ViewId, ViewMarker, ViewPathTracker};
use xilem::kurbo::{Axis, Point, Size};
use xilem::masonry::accesskit::{Node, Role};
use xilem::masonry::core::{
    AccessCtx, ChildrenIds, EventCtx, KeyboardEvent, LayoutCtx, MeasureCtx, NewWidget, PaintCtx,
    PropertiesMut, PropertiesRef, RegisterCtx, TextEvent, Widget, WidgetMut, WidgetPod,
};
use xilem::masonry::imaging::Painter;
use xilem::masonry::layout::{LenReq, Length};
use xilem::{Pod, ViewCtx, WidgetView};

use super::App;

#[derive(Debug, Clone)]
pub enum AppEvents {
    KeyboardEvent(KeyboardEvent),
    FocusChanged(bool),
}

impl AppEvents {
    pub(crate) fn from_text_event(event: &TextEvent) -> Option<Self> {
        match event {
            TextEvent::Keyboard(event) => Some(Self::KeyboardEvent(event.clone())),
            TextEvent::WindowFocusChange(changed) => Some(Self::FocusChanged(*changed)),
            _ => None,
        }
    }
}

pub struct AppRoot {
    child: WidgetPod<dyn Widget>,
    canvas_keys: bool,
}

impl AppRoot {
    fn new(child: NewWidget<impl Widget + ?Sized>, canvas_keys: bool) -> Self {
        Self {
            child: child.erased().to_pod(),
            canvas_keys,
        }
    }

    pub(crate) fn canvas_keys(&self) -> bool {
        self.canvas_keys
    }

    fn child_mut<'a>(root: &'a mut WidgetMut<'_, Self>) -> WidgetMut<'a, dyn Widget> {
        root.ctx.get_mut(&mut root.widget.child)
    }
}

impl Widget for AppRoot {
    type Action
        = AppEvents
    where
        Self: Sized;

    fn on_text_event(
        &mut self,
        ctx: &mut EventCtx<'_>,
        _props: &mut PropertiesMut<'_>,
        event: &TextEvent,
    ) {
        match event {
            TextEvent::Keyboard(key) => {
                use xilem::masonry::core::keyboard::{Key, NamedKey};
                let let_masonry_tab = !self.canvas_keys
                    && key.state.is_down()
                    && key.key == Key::Named(NamedKey::Tab);
                if self.canvas_keys && key.state.is_down() {
                    if key.key == Key::Named(NamedKey::Tab) {
                        ctx.set_handled();
                    }
                    // A focused button would also activate on the space bar's key-up.
                    if matches!(&key.key, Key::Character(c) if c == " ") && ctx.has_focus_target() {
                        ctx.resign_focus();
                    }
                }
                if let Some(action) = AppEvents::from_text_event(event) {
                    ctx.submit_action::<Self::Action>(action);
                    // Mark handled so RenderRoot does not emit a duplicate
                    // UnhandledTextEvent to RootDriver::on_root_text_event.
                    if !let_masonry_tab {
                        ctx.set_handled();
                    }
                }
            }
            TextEvent::WindowFocusChange(_) => {
                if let Some(action) = AppEvents::from_text_event(event) {
                    ctx.submit_action::<Self::Action>(action);
                    ctx.set_handled();
                }
            }
            _ => {}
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

    fn layout(&mut self, ctx: &mut LayoutCtx<'_>, _: &PropertiesRef<'_>, size: Size) {
        ctx.run_layout(&mut self.child, size);
        ctx.place_child(&mut self.child, Point::ORIGIN);
    }

    fn paint(&mut self, _: &mut PaintCtx<'_>, _: &PropertiesRef<'_>, _: &mut Painter<'_>) {}

    fn accessibility_role(&self) -> Role {
        Role::Canvas
    }

    fn accessibility(&mut self, _: &mut AccessCtx<'_>, _: &PropertiesRef<'_>, _: &mut Node) {}
}

pub struct AppRootView<V, F>(pub V, pub F);

// Took this piece from ResizeObserver
// This is a randomly generated 32 bit number - 782812694 in decimal.
const APP_ROOT_CONTENT_VIEW_ID: ViewId = ViewId::new(0x2EA8C616);

impl<V, F> ViewMarker for AppRootView<V, F> {}

impl<V, F> View<App, (), ViewCtx> for AppRootView<V, F>
where
    V: WidgetView<App>,
    F: Fn(&mut App, AppEvents) -> bool + Send + Sync + 'static,
{
    type Element = Pod<AppRoot>;

    type ViewState = V::ViewState;

    fn build(&self, ctx: &mut ViewCtx, app: &mut App) -> (Self::Element, Self::ViewState) {
        let (screen, screen_state) =
            ctx.with_id(APP_ROOT_CONTENT_VIEW_ID, |ctx| self.0.build(ctx, app));

        let root = ctx.with_action_widget(|ctx| {
            ctx.create_pod(AppRoot::new(screen.new_widget, app.canvas_keys()))
        });

        (root, screen_state)
    }

    fn rebuild(
        &self,
        prev: &Self,
        view_state: &mut Self::ViewState,
        ctx: &mut ViewCtx,
        mut element: Mut<'_, Self::Element>,
        app: &mut App,
    ) {
        element.widget.canvas_keys = app.canvas_keys();
        ctx.with_id(APP_ROOT_CONTENT_VIEW_ID, |ctx| {
            self.0.rebuild(
                &prev.0,
                view_state,
                ctx,
                AppRoot::child_mut(&mut element).downcast(),
                app,
            );
        });
    }

    fn teardown(
        &self,
        view_state: &mut Self::ViewState,
        ctx: &mut ViewCtx,
        mut element: Mut<'_, Self::Element>,
    ) {
        ctx.with_id(APP_ROOT_CONTENT_VIEW_ID, |ctx| {
            self.0
                .teardown(view_state, ctx, AppRoot::child_mut(&mut element).downcast());
        });

        ctx.teardown_action_source(element);
    }

    fn message(
        &self,
        view_state: &mut Self::ViewState,
        message: &mut MessageCtx,
        mut element: Mut<'_, Self::Element>,
        app: &mut App,
    ) -> MessageResult<()> {
        match message.take_first() {
            Some(APP_ROOT_CONTENT_VIEW_ID) => self.0.message(
                view_state,
                message,
                AppRoot::child_mut(&mut element).downcast(),
                app,
            ),
            None => match message.take_message::<AppEvents>() {
                Some(action) => {
                    if (self.1)(app, *action) {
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
