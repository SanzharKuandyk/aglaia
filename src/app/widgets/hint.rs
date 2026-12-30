//! Delayed hover tooltip wrapper backed by a Masonry timer and attached
//! `Subwindow`. Hovering never polls `on_anim_frame` or triggers Xilem view
//! rebuilds, and the tooltip clamps against real measured card dimensions.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

use xilem::{
    Color, Pod, ViewCtx, WidgetView,
    core::{MessageCtx, MessageResult, Mut, View, ViewId, ViewMarker, ViewPathTracker},
    kurbo::{Axis, Point, Rect, Size},
    masonry::{
        accesskit::{Node, Role},
        core::{
            AccessCtx, ChildrenIds, EventCtx, LayoutCtx, MeasureCtx, NewWidget, NoAction, PaintCtx,
            PointerEvent, PropertiesMut, PropertiesRef, PropertySet, RegisterCtx, StyleProperty,
            Subwindow, SubwindowType, TimerKey, Update, UpdateCtx, Widget, WidgetMut, WidgetPod,
        },
        imaging::Painter,
        layout::{AsUnit, LenDef, LenReq, Length},
        properties::{
            Background, BorderColor, BorderWidth, BoxShadow, ContentColor, CornerRadius,
            LineBreaking, Padding, types::CrossAxisAlignment,
        },
        widgets::{Flex, Label},
    },
};

use crate::app::App;

const CHILD_VIEW_ID: ViewId = ViewId::new(0x4849_4E54);
const SHOW_TIMER: TimerKey = TimerKey::new(1);
const SHOW_DELAY: Duration = Duration::from_millis(550);
const TOOLTIP_MARGIN: f64 = 8.;
const TOOLTIP_NARROW_WIDTH: f64 = 200.;
const TOOLTIP_WIDE_WIDTH: f64 = 248.;
const TOOLTIP_WRAP_THRESHOLD: usize = 34;

#[derive(Clone, Copy, PartialEq)]
pub struct HintStyle {
    pub bg: Color,
    pub border: Color,
    pub fg: Color,
    pub muted: Color,
    pub shadow: BoxShadow,
}

pub struct Hint<V> {
    pub child: V,
    pub title: String,
    pub detail: String,
    pub style: HintStyle,
}

pub struct HintChild {
    child: WidgetPod<dyn Widget>,
    title: String,
    detail: String,
    style: HintStyle,
    size: Size,
    dismissed: Option<Arc<AtomicBool>>,
}

impl HintChild {
    fn child_mut<'a>(parent: &'a mut WidgetMut<'_, Self>) -> WidgetMut<'a, dyn Widget> {
        parent.ctx.get_mut(&mut parent.widget.child)
    }

    fn dismiss(&mut self, ctx: &mut UpdateCtx<'_>) {
        ctx.cancel_timer(SHOW_TIMER);
        if let Some(id) = ctx.get_attached_subwindow::<HintTooltip>() {
            let already = self
                .dismissed
                .take()
                .is_some_and(|flag| flag.swap(true, Ordering::Relaxed));
            if !already {
                ctx.remove_subwindow(id);
            }
        } else {
            self.dismissed = None;
        }
    }
}

impl Widget for HintChild {
    type Action = NoAction;

    fn accepts_pointer_interaction(&self) -> bool {
        false
    }

    fn update(&mut self, ctx: &mut UpdateCtx<'_>, _: &mut PropertiesMut<'_>, event: &Update) {
        match event {
            Update::ChildHoveredChanged(true) => {
                if !ctx.is_disabled() && ctx.is_window_focused() {
                    ctx.set_timer(SHOW_TIMER, SHOW_DELAY);
                }
            }
            Update::ChildHoveredChanged(false)
            | Update::DisabledChanged(true)
            | Update::ChildActiveChanged(true) => {
                self.dismiss(ctx);
            }
            Update::TimerFired(key)
                if *key == SHOW_TIMER
                    && ctx.has_hovered()
                    && !ctx.is_disabled()
                    && ctx.is_window_focused() =>
            {
                let anchor = Rect::from_origin_size(ctx.to_window(Point::ORIGIN), self.size);
                let dismissed = Arc::new(AtomicBool::new(false));
                let tooltip = HintTooltip::new(
                    &self.title,
                    &self.detail,
                    self.style,
                    anchor,
                    dismissed.clone(),
                );
                self.dismissed = Some(dismissed);
                let summary = if self.detail.is_empty() {
                    self.title.clone()
                } else {
                    format!("{} — {}", self.title, self.detail)
                };
                ctx.create_attached_subwindow(
                    SubwindowType::Tooltip(summary),
                    tooltip.prepare(),
                    Point::ZERO,
                );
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

struct HintTooltip {
    card: WidgetPod<dyn Widget>,
    anchor: Rect,
    max_width: f64,
    title: String,
    dismissed: Arc<AtomicBool>,
}

impl HintTooltip {
    fn new(
        title: &str,
        detail: &str,
        style: HintStyle,
        anchor: Rect,
        dismissed: Arc<AtomicBool>,
    ) -> Self {
        let max_width = if detail.len() > TOOLTIP_WRAP_THRESHOLD {
            TOOLTIP_WIDE_WIDTH
        } else {
            TOOLTIP_NARROW_WIDTH
        };
        let mut column = Flex::column()
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_fixed(tooltip_label(title, 12., style.fg));
        if !detail.is_empty() {
            column = column.with_fixed_spacer(2.px()).with_fixed(tooltip_label(
                detail,
                11.,
                style.muted,
            ));
        }
        let card = column.prepare().with_props(
            PropertySet::new()
                .with(Padding::from_vh(6.px(), 9.px()))
                .with(Background::Color(style.bg))
                .with(BorderColor::new(style.border))
                .with(BorderWidth::all(1.px()))
                .with(CornerRadius::all(7.px()))
                .with(style.shadow),
        );
        Self {
            card: card.erased().to_pod(),
            anchor,
            max_width,
            title: title.to_owned(),
            dismissed,
        }
    }
}

fn tooltip_label(text: &str, size: f32, color: Color) -> NewWidget<Label> {
    Label::new(text)
        .with_style(StyleProperty::FontSize(size))
        .prepare()
        .with_props(
            PropertySet::new()
                .with(ContentColor::new(color))
                .with(LineBreaking::WordWrap),
        )
}

impl Widget for HintTooltip {
    type Action = NoAction;

    fn accepts_pointer_interaction(&self) -> bool {
        false
    }

    fn propagates_pointer_interaction(&self) -> bool {
        false
    }

    fn as_subwindow(&mut self) -> Option<&mut dyn Subwindow> {
        Some(self)
    }

    fn register_children(&mut self, ctx: &mut RegisterCtx<'_>) {
        ctx.register_child(&mut self.card);
    }

    fn children_ids(&self) -> ChildrenIds {
        ChildrenIds::from_slice(&[self.card.id()])
    }

    fn measure(
        &mut self,
        ctx: &mut MeasureCtx<'_>,
        _: &PropertiesRef<'_>,
        axis: Axis,
        _: LenReq,
        _: Option<Length>,
    ) -> Length {
        ctx.context_size().length(axis).unwrap_or(Length::ZERO)
    }

    fn layout(&mut self, ctx: &mut LayoutCtx<'_>, _: &PropertiesRef<'_>, size: Size) {
        // Measure the card with `MaxContent` instead of `SizeDef::fit`: in Masonry,
        // `Flex::measure` treats `FitContent(space)` as `space.max(MinContent)`,
        // which would stretch the tooltip column to fill the entire window height.
        let max_width = self
            .max_width
            .min((size.width - 2. * TOOLTIP_MARGIN).max(0.));
        let max_height = (size.height - 2. * TOOLTIP_MARGIN).max(0.);
        let card_width = ctx
            .compute_length(
                &mut self.card,
                LenDef::MaxContent,
                size.into(),
                Axis::Horizontal,
                None,
            )
            .get()
            .min(max_width);
        let card_height = ctx
            .compute_length(
                &mut self.card,
                LenDef::MaxContent,
                size.into(),
                Axis::Vertical,
                Some(card_width.px()),
            )
            .get()
            .min(max_height);
        let card_size = Size::new(card_width, card_height);
        ctx.run_layout(&mut self.card, card_size);

        let anchor = self.anchor;
        let below_or_above = || {
            let below = anchor.y1 + 6.;
            let y = if below + card_size.height <= size.height - TOOLTIP_MARGIN {
                below
            } else {
                anchor.y0 - card_size.height - 6.
            };
            (anchor.center().x - card_size.width * 0.5, y)
        };
        let (mut x, mut y) = if anchor.x0 < 56. {
            (anchor.x1 + TOOLTIP_MARGIN, anchor.y0)
        } else if anchor.y0 < 76. {
            (anchor.center().x - card_size.width * 0.5, anchor.y1 + 6.)
        } else if anchor.y1 > size.height - 84. {
            (
                anchor.center().x - card_size.width * 0.5,
                anchor.y0 - card_size.height - 6.,
            )
        } else if anchor.x0 > size.width * 0.55 {
            (anchor.x0 - card_size.width - TOOLTIP_MARGIN, anchor.y0)
        } else {
            below_or_above()
        };
        x = x.clamp(
            TOOLTIP_MARGIN,
            (size.width - card_size.width - TOOLTIP_MARGIN).max(TOOLTIP_MARGIN),
        );
        y = y.clamp(
            TOOLTIP_MARGIN,
            (size.height - card_size.height - TOOLTIP_MARGIN).max(TOOLTIP_MARGIN),
        );
        ctx.place_child(&mut self.card, Point::new(x, y));
    }

    fn paint(&mut self, _: &mut PaintCtx<'_>, _: &PropertiesRef<'_>, _: &mut Painter<'_>) {}

    fn accessibility_role(&self) -> Role {
        Role::Tooltip
    }

    fn accessibility(&mut self, _: &mut AccessCtx<'_>, _: &PropertiesRef<'_>, _: &mut Node) {}

    fn get_debug_text(&self) -> Option<String> {
        Some(self.title.clone())
    }
}

impl Subwindow for HintTooltip {
    fn capture_pointer_event(
        &mut self,
        ctx: &mut EventCtx<'_>,
        _: &mut PropertiesMut<'_>,
        event: &PointerEvent,
    ) {
        if matches!(
            event,
            PointerEvent::Down(_) | PointerEvent::Leave(_) | PointerEvent::Cancel(_)
        ) && !self.dismissed.swap(true, Ordering::Relaxed)
            && let Some(id) = ctx.subwindow_id()
        {
            ctx.remove_subwindow(id);
        }
    }
}

impl<V> ViewMarker for Hint<V> {}

impl<V: WidgetView<App>> View<App, (), ViewCtx> for Hint<V> {
    type Element = Pod<HintChild>;

    type ViewState = V::ViewState;

    fn build(&self, ctx: &mut ViewCtx, app: &mut App) -> (Self::Element, Self::ViewState) {
        let (child, state) = ctx.with_id(CHILD_VIEW_ID, |ctx| self.child.build(ctx, app));
        let pod = ctx.create_pod(HintChild {
            child: child.new_widget.erased().to_pod(),
            title: self.title.clone(),
            detail: self.detail.clone(),
            style: self.style,
            size: Size::ZERO,
            dismissed: None,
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
        let mut changed = false;
        if element.widget.title != self.title {
            element.widget.title.clone_from(&self.title);
            changed = true;
        }
        if element.widget.detail != self.detail {
            element.widget.detail.clone_from(&self.detail);
            changed = true;
        }
        if element.widget.style != self.style {
            element.widget.style = self.style;
            changed = true;
        }
        if changed && let Some(id) = element.ctx.get_attached_subwindow::<HintTooltip>() {
            let already = element
                .widget
                .dismissed
                .take()
                .is_some_and(|flag| flag.swap(true, Ordering::Relaxed));
            if !already {
                element.ctx.remove_subwindow(id);
            }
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
            _ => MessageResult::Stale,
        }
    }
}

/// Non-interactive floating wrapper so a toast never steals pointer events.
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

    fn propagates_pointer_interaction(&self) -> bool {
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
