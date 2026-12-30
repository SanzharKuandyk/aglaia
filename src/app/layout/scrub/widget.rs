use xilem::{
    Color,
    kurbo::{Axis, Point, Rect, RoundedRect, Size},
    masonry::{
        accesskit::{Action, ActionData, Node, Orientation, Role},
        core::{
            AccessCtx, AccessEvent, ActionCtx, ChildrenIds, CursorIcon, ErasedAction, EventCtx,
            LayoutCtx, MeasureCtx, PaintCtx, PointerEvent, PropertiesMut, PropertiesRef, QueryCtx,
            RegisterCtx, StyleProperty, TextEvent, Update, UpdateCtx, Widget, WidgetId, WidgetPod,
            keyboard::{Key, NamedKey},
            pointer::{PointerButton, PointerType},
        },
        imaging::Painter,
        layout::{LenReq, Length, SizeDef},
        properties::ContentColor,
        widgets::{Label, TextAction, TextArea},
    },
};

use crate::app::layout::{FG, MUTED};

use super::Scale;
use super::geometry::{Drag, Geometry};

const LARGE_STEP: f64 = 10.;

pub(in crate::app::layout) struct Scrubber {
    pub(super) scale: Scale,
    pub(super) value: u32,
    pub(super) caption: WidgetPod<Label>,
    pub(super) readout: WidgetPod<Label>,
    pub(super) entry: Option<String>,
    input: WidgetPod<TextArea<true>>,
    geometry: Geometry,
    drag: Option<Drag>,
}

fn text(value: String, color: Color) -> WidgetPod<Label> {
    Label::new(value)
        .with_style(StyleProperty::FontSize(12.))
        .accessibility_hidden(true)
        .prepare()
        .with_props(ContentColor::new(color))
        .to_pod()
}

impl Scrubber {
    pub(super) fn new(scale: Scale, value: u32) -> Self {
        Self {
            scale,
            value,
            caption: text(scale.name.into(), MUTED),
            readout: text(scale.format(value), FG),
            entry: None,
            input: TextArea::new_editable("")
                .with_style(StyleProperty::FontSize(12.))
                .with_word_wrap(false)
                .prepare()
                .with_props(ContentColor::new(FG))
                .to_pod(),
            geometry: Geometry::default(),
            drag: None,
        }
    }

    fn begin_edit(&mut self, ctx: &mut EventCtx<'_>) {
        self.drag = None;
        let display = i64::from(self.value) + i64::from(self.scale.offset);
        let digits = display.to_string();
        self.entry = Some(digits.clone());
        ctx.set_stashed(&mut self.input, false);
        ctx.mutate_child_later(&mut self.input, move |mut input| {
            TextArea::reset_text(&mut input, &digits);
            TextArea::select_byte_range(&mut input, 0, digits.len());
        });
        ctx.set_focus(self.input.id());
        ctx.request_layout();
    }

    fn finish_edit(&mut self, commit: bool) -> Option<u32> {
        let digits = self.entry.take()?;
        if !commit {
            return None;
        }
        let entered = digits.parse::<i64>().ok()?;
        let raw = entered - i64::from(self.scale.offset);
        let next = self.scale.quantize(raw as f64);
        (next != self.value || self.scale.automatic).then_some(next)
    }

    fn set(&mut self, ctx: &mut EventCtx<'_>, value: f64) {
        let next = self.scale.quantize(value);
        if self.value != next || self.scale.automatic {
            self.scale.automatic = false;
            self.value = next;
            ctx.submit_action::<u32>(next);
            let display = self.scale.format(next);
            ctx.mutate_child_later(&mut self.readout, move |mut label| {
                Label::set_text(&mut label, display)
            });
            ctx.request_render();
        }
    }

    fn slide(&mut self, ctx: &mut EventCtx<'_>, x: f64) {
        if let Some(drag) = &self.drag {
            self.set(ctx, drag.value(x, self.geometry.track, self.scale));
        }
    }

    fn key(&mut self, ctx: &mut EventCtx<'_>, key: &Key, shift: bool) -> bool {
        use NamedKey::*;
        let step = f64::from(self.scale.step) * if shift { LARGE_STEP } else { 1. };
        let current = f64::from(self.value);
        match key {
            Key::Named(ArrowRight | ArrowUp) => self.set(ctx, current + step),
            Key::Named(ArrowLeft | ArrowDown) => self.set(ctx, current - step),
            Key::Named(Home) => self.set(ctx, f64::from(self.scale.min)),
            Key::Named(End) => self.set(ctx, f64::from(self.scale.max)),
            Key::Named(Enter) => self.begin_edit(ctx),
            _ => return false,
        }
        true
    }

    #[cfg(test)]
    pub(in crate::app::layout) fn track(&self) -> Rect {
        self.geometry.track
    }
}

impl Widget for Scrubber {
    type Action = u32;

    fn accepts_focus(&self) -> bool {
        true
    }

    fn get_cursor(&self, ctx: &QueryCtx<'_>, pos: Point) -> Option<CursorIcon> {
        if self.drag.is_none() && !ctx.is_hovered() {
            return Some(CursorIcon::Default);
        }
        Some(if self.geometry.field.contains(ctx.to_local(pos)) {
            CursorIcon::Text
        } else {
            CursorIcon::EwResize
        })
    }

    fn on_pointer_event(
        &mut self,
        ctx: &mut EventCtx<'_>,
        _: &mut PropertiesMut<'_>,
        event: &PointerEvent,
    ) {
        if ctx.is_disabled() || ctx.target() == self.input.id() {
            return;
        }
        match event {
            PointerEvent::Down(e) => {
                let point = ctx.local_position(e.state.position);
                let fine = e.state.modifiers.shift();
                let primary = e.button.is_none() || e.button == Some(PointerButton::Primary);
                if e.button == Some(PointerButton::Secondary)
                    || (primary && !fine && self.geometry.field.contains(point))
                {
                    self.begin_edit(ctx);
                } else if primary {
                    if self.entry.take().is_some() {
                        ctx.request_layout();
                    }
                    ctx.request_focus();
                    self.drag = Some(self.geometry.drag(point, self.scale, self.value, fine));
                    ctx.capture_pointer();
                    self.slide(ctx, point.x);
                }
            }
            PointerEvent::Move(e) if ctx.is_active() => {
                if e.pointer.pointer_type == PointerType::Mouse
                    && !e.current.buttons.contains(PointerButton::Primary)
                {
                    self.drag = None;
                    ctx.request_cursor_icon_change();
                } else {
                    self.slide(ctx, ctx.local_position(e.current.position).x);
                }
            }
            PointerEvent::Up(e) if ctx.is_active() => {
                self.slide(ctx, ctx.local_position(e.state.position).x);
                self.drag = None;
                ctx.request_cursor_icon_change();
            }
            PointerEvent::Cancel(_) => {
                self.drag = None;
                ctx.request_cursor_icon_change();
            }
            _ => return,
        }
        ctx.set_handled();
    }

    fn on_action(
        &mut self,
        ctx: &mut ActionCtx<'_>,
        _: &mut PropertiesMut<'_>,
        action: &ErasedAction,
        source: WidgetId,
    ) {
        if source != self.input.id() {
            return;
        }
        ctx.set_handled();
        let Some(action) = action.downcast_ref::<TextAction>() else {
            return;
        };
        match action {
            TextAction::Changed(text) => {
                let Some(previous) = &mut self.entry else {
                    return;
                };
                let allow_sign = self.scale.offset < 0;
                let max_len = (i64::from(self.scale.min) + i64::from(self.scale.offset))
                    .to_string()
                    .len()
                    .max(
                        (i64::from(self.scale.max) + i64::from(self.scale.offset))
                            .to_string()
                            .len(),
                    );
                let digits = if allow_sign {
                    text.strip_prefix('-').unwrap_or(text)
                } else {
                    text.as_str()
                };
                if digits.bytes().all(|b| b.is_ascii_digit()) && text.len() <= max_len {
                    previous.clone_from(text);
                } else {
                    let restore = previous.clone();
                    ctx.mutate_child_later(&mut self.input, move |mut input| {
                        TextArea::reset_text(&mut input, &restore)
                    });
                }
            }
            TextAction::Entered(_) | TextAction::Cancelled => {
                if let Some(next) = self.finish_edit(matches!(action, TextAction::Entered(_))) {
                    ctx.submit_action::<u32>(next);
                }
                ctx.resign_focus();
                ctx.request_layout();
            }
        }
    }

    fn on_text_event(
        &mut self,
        ctx: &mut EventCtx<'_>,
        _: &mut PropertiesMut<'_>,
        event: &TextEvent,
    ) {
        if let TextEvent::Keyboard(e) = event
            && !ctx.is_disabled()
            && e.state.is_down()
        {
            if self.entry.is_some() {
                if e.key == Key::Named(NamedKey::Tab) {
                    if let Some(next) = self.finish_edit(true) {
                        ctx.submit_action::<u32>(next);
                    }
                    ctx.resign_focus();
                    ctx.request_layout();
                }
                ctx.set_handled();
            } else if ctx.is_focus_target() && self.key(ctx, &e.key, e.modifiers.shift()) {
                ctx.set_handled();
            }
        }
    }

    fn update(&mut self, ctx: &mut UpdateCtx<'_>, _: &mut PropertiesMut<'_>, event: &Update) {
        if matches!(
            event,
            Update::ChildFocusChanged(false) | Update::DisabledChanged(true)
        ) {
            self.drag = None;
            if self.entry.is_some() {
                if let Some(next) = self.finish_edit(!ctx.is_disabled()) {
                    ctx.submit_action::<u32>(next);
                }
                ctx.request_layout();
            }
        }
        if matches!(
            event,
            Update::ChildFocusChanged(_)
                | Update::HoveredChanged(_)
                | Update::ActiveChanged(_)
                | Update::DisabledChanged(_)
        ) {
            ctx.request_paint_only();
        }
    }

    fn children_ids(&self) -> ChildrenIds {
        ChildrenIds::from_slice(&[self.caption.id(), self.readout.id(), self.input.id()])
    }

    fn register_children(&mut self, ctx: &mut RegisterCtx<'_>) {
        ctx.register_child(&mut self.caption);
        ctx.register_child(&mut self.readout);
        ctx.register_child(&mut self.input);
    }

    fn measure(
        &mut self,
        _: &mut MeasureCtx<'_>,
        _: &PropertiesRef<'_>,
        axis: Axis,
        req: LenReq,
        _: Option<Length>,
    ) -> Length {
        match (axis, req) {
            (Axis::Horizontal, LenReq::FitContent(width)) => width,
            (Axis::Horizontal, _) => Length::const_px(110.),
            _ => Length::const_px(24.),
        }
    }

    fn layout(&mut self, ctx: &mut LayoutCtx<'_>, _: &PropertiesRef<'_>, size: Size) {
        let label = ctx.compute_size(&mut self.caption, SizeDef::fit(size), size.into());
        self.geometry = Geometry::new(size, label);
        ctx.run_layout(&mut self.caption, label);
        ctx.place_child(&mut self.caption, self.geometry.caption);

        let editing = self.entry.is_some();
        ctx.set_stashed(&mut self.input, !editing);
        ctx.set_stashed(&mut self.readout, editing);
        let field = self.geometry.field;
        let place = |s: Size| field.center() - s.to_vec2() / 2.;
        if editing {
            let value = ctx.compute_size(&mut self.input, SizeDef::fit(size), size.into());
            ctx.run_layout(&mut self.input, value);
            ctx.place_child(&mut self.input, place(value));
        } else {
            let value = ctx.compute_size(&mut self.readout, SizeDef::fit(size), size.into());
            ctx.run_layout(&mut self.readout, value);
            ctx.place_child(&mut self.readout, place(value));
        }
    }

    fn paint(&mut self, ctx: &mut PaintCtx<'_>, _: &PropertiesRef<'_>, painter: &mut Painter<'_>) {
        let bounds = Rect::new(0., 0., self.geometry.field.x1, self.geometry.field.y1);
        let inner = bounds.inset(-1.);
        let accent = self.scale.accent;
        let highlighted = ctx.is_active() || ctx.is_hovered() || ctx.is_focus_target();
        let editing = self.entry.is_some();

        let border = if editing {
            accent
        } else if highlighted {
            accent.with_alpha(0.75)
        } else {
            self.scale.hairline
        };
        painter.fill(bounds.to_rounded_rect(6.), border).draw();
        painter
            .fill(inner.to_rounded_rect(5.), self.scale.recessed)
            .draw();

        if !self.scale.automatic && inner.width() > 0. {
            let fraction = self.scale.fraction(self.value).clamp(0., 1.);
            let fill_w = inner.width() * fraction;
            if fill_w > 0.5 {
                let fill_x1 = inner.x0 + fill_w;
                let fill_rect = Rect::new(inner.x0, inner.y0, fill_x1, inner.y1);
                let fill_alpha = if ctx.is_active() {
                    0.34
                } else if highlighted {
                    0.28
                } else {
                    0.22
                };
                let right_r = (fill_x1 - (inner.x1 - 5.)).clamp(0., 5.);
                let fill_shape = RoundedRect::from_rect(fill_rect, (5., right_r, right_r, 5.));
                painter
                    .fill(fill_shape, accent.with_alpha(fill_alpha))
                    .draw();

                // Crisp bottom accent rail shows the exact fill position clearly
                // without cutting a bright vertical line across centered text.
                let bar_y0 = (inner.y1 - 2.0).max(inner.y0);
                let bar_rect = Rect::new(inner.x0, bar_y0, fill_x1.min(inner.x1), inner.y1);
                let bar_shape = RoundedRect::from_rect(bar_rect, (0., 0., right_r, 5.));
                let bar_color = if ctx.is_active() {
                    FG
                } else if highlighted {
                    accent
                } else {
                    accent.with_alpha(0.75)
                };
                painter.fill(bar_shape, bar_color).draw();

                if fraction < 0.995 {
                    let edge_x0 = (fill_x1 - 1.0).max(inner.x0);
                    let edge = Rect::new(edge_x0, inner.y0, fill_x1.min(inner.x1), bar_y0);
                    let edge_alpha = if highlighted { 0.38 } else { 0.22 };
                    painter.fill(edge, accent.with_alpha(edge_alpha)).draw();
                }
            }
        }

        if editing {
            let field = self.geometry.field;
            painter.fill(field.to_rounded_rect(5.), accent).draw();
            painter
                .fill(field.inset(-1.).to_rounded_rect(4.), self.scale.recessed)
                .draw();
        }
    }

    fn accessibility_role(&self) -> Role {
        Role::Slider
    }

    fn accessibility(&mut self, _: &mut AccessCtx<'_>, _: &PropertiesRef<'_>, node: &mut Node) {
        node.set_label(self.scale.name);
        node.set_orientation(Orientation::Horizontal);
        node.set_value(self.scale.format(self.value));
        node.set_numeric_value(f64::from(self.value));
        node.set_min_numeric_value(f64::from(self.scale.min));
        node.set_max_numeric_value(f64::from(self.scale.max));
        node.set_numeric_value_step(f64::from(self.scale.step));
        for action in [Action::SetValue, Action::Increment, Action::Decrement] {
            node.add_action(action)
        }
    }

    fn on_access_event(
        &mut self,
        ctx: &mut EventCtx<'_>,
        _: &mut PropertiesMut<'_>,
        event: &AccessEvent,
    ) {
        if ctx.is_disabled() {
            return;
        }
        let value = f64::from(self.value);
        let step = f64::from(self.scale.step);
        match (&event.action, &event.data) {
            (Action::Increment, _) => self.set(ctx, value + step),
            (Action::Decrement, _) => self.set(ctx, value - step),
            (Action::SetValue, Some(ActionData::NumericValue(n))) if n.is_finite() => {
                self.set(ctx, *n)
            }
            (Action::SetValue, Some(ActionData::Value(s))) => {
                if let Ok(v) = s.parse::<u32>() {
                    self.set(ctx, f64::from(v))
                }
            }
            _ => {}
        }
    }
}
