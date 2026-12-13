use xilem::{
    Color,
    kurbo::{Axis, Circle, Point, Rect, Size},
    masonry::{
        accesskit::{Action, ActionData, Node, Orientation, Role},
        core::{
            AccessCtx, AccessEvent, ChildrenIds, CursorIcon, EventCtx, LayoutCtx, MeasureCtx,
            PaintCtx, PointerEvent, PropertiesMut, PropertiesRef, QueryCtx, RegisterCtx,
            StyleProperty, TextEvent, Update, UpdateCtx, Widget, WidgetPod,
            keyboard::{Key, NamedKey},
            pointer::PointerButton,
        },
        imaging::Painter,
        layout::{LenReq, Length, SizeDef},
        properties::ContentColor,
        widgets::Label,
    },
};

use crate::app::layout::{BASE, FG, MUTED, RAISED};

use super::Scale;

const INSET: f64 = 8.;
const VALUE_WIDTH: f64 = 48.;
// Reserve the lower strip for direct track clicks, even below the readout.
const TRACK_HEIGHT: f64 = 8.;
const FINE_SPEED: f64 = 0.1;
const LARGE_STEP: f64 = 10.;

struct Drag {
    start: f64,
    initial: u32,
    fine: bool,
    on_value: bool,
    moved: bool,
}

pub(in crate::app::layout) struct Scrubber {
    pub(super) scale: Scale,
    pub(super) value: u32,
    pub(super) caption: WidgetPod<Label>,
    pub(super) readout: WidgetPod<Label>,
    pub(super) entry: Option<String>,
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
            drag: None,
        }
    }

    fn display(&self) -> String {
        match &self.entry {
            Some(digits) if !digits.is_empty() => format!("{digits}│"),
            _ => self.scale.format(self.value),
        }
    }

    fn refresh(&mut self, ctx: &mut EventCtx<'_>) {
        ctx.request_cursor_icon_change();
        let display = self.display();
        ctx.mutate_child_later(&mut self.readout, move |mut label| {
            Label::set_text(&mut label, display)
        });
        ctx.request_render();
    }

    fn set(&mut self, ctx: &mut EventCtx<'_>, value: f64) {
        let next = self.scale.quantize(value);
        let editing = self.entry.take().is_some();
        if self.value != next || self.scale.automatic {
            self.scale.automatic = false;
            self.value = next;
            ctx.submit_action::<u32>(next);
            self.refresh(ctx);
        } else if editing {
            self.refresh(ctx);
        }
    }

    fn slide(&mut self, ctx: &mut EventCtx<'_>, x: f64) {
        let Some(drag) = &mut self.drag else { return };
        let width = ctx.content_box().width().max(1.);
        let delta = x - drag.start;
        let span = f64::from(self.scale.max - self.scale.min);
        let value = if drag.fine {
            f64::from(drag.initial) + delta / width * span * FINE_SPEED
        } else if drag.on_value {
            // A short tap selects the number. A drag scrubs from its current value.
            const TAP_SLOP: f64 = 3.;
            drag.moved |= delta.abs() >= TAP_SLOP;
            if !drag.moved {
                return;
            }
            f64::from(drag.initial) + delta / width * span
        } else {
            let fraction = (x - INSET) / (width - 2. * INSET).max(1.);
            f64::from(self.scale.min) + fraction * span
        };
        self.set(ctx, value);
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
            Key::Named(Enter) if self.entry.is_none() => {
                self.entry = Some(String::new());
                self.refresh(ctx);
            }
            Key::Named(Enter | Escape) if self.entry.is_some() => {
                let typed = self.entry.take().unwrap_or_default();
                if *key == Key::Named(Enter)
                    && let Ok(value) = typed.parse::<u32>()
                {
                    self.set(ctx, f64::from(value));
                }
                self.refresh(ctx);
                ctx.resign_focus();
            }
            Key::Named(Backspace) if self.entry.is_some() => {
                if let Some(digits) = &mut self.entry {
                    digits.pop();
                }
                self.refresh(ctx);
            }
            Key::Character(s)
                if self.entry.is_some() && s.len() == 1 && s.as_bytes()[0].is_ascii_digit() =>
            {
                let digits = self.entry.get_or_insert_default();
                if digits.len() < self.scale.max.to_string().len() {
                    digits.push_str(s);
                    self.refresh(ctx);
                }
            }
            Key::Named(Tab) => return false,
            _ => return self.entry.is_some(),
        }
        true
    }
}

impl Widget for Scrubber {
    type Action = u32;

    fn accepts_focus(&self) -> bool {
        true
    }

    fn propagates_pointer_interaction(&self) -> bool {
        false
    }

    fn get_cursor(&self, _: &QueryCtx<'_>, _: Point) -> CursorIcon {
        if self.entry.is_some() {
            CursorIcon::Text
        } else {
            CursorIcon::EwResize
        }
    }

    fn on_pointer_event(
        &mut self,
        ctx: &mut EventCtx<'_>,
        _: &mut PropertiesMut<'_>,
        event: &PointerEvent,
    ) {
        if ctx.is_disabled() {
            return;
        }
        match event {
            PointerEvent::Down(e) => {
                ctx.request_focus();
                if e.button == Some(PointerButton::Secondary) {
                    self.entry = Some(String::new());
                    self.refresh(ctx);
                } else if e.button.is_none() || e.button == Some(PointerButton::Primary) {
                    if self.entry.take().is_some() {
                        self.refresh(ctx)
                    }
                    let point = ctx.local_position(e.state.position);
                    let x = point.x;
                    let width = ctx.content_box().width();
                    self.drag = Some(Drag {
                        start: x,
                        initial: self.value,
                        fine: e.state.modifiers.shift(),
                        on_value: x >= width - VALUE_WIDTH.min(width * 0.4)
                            && point.y < ctx.content_box().height() - TRACK_HEIGHT,
                        moved: false,
                    });
                    ctx.capture_pointer();
                    self.slide(ctx, x);
                }
            }
            PointerEvent::Move(e) if ctx.is_active() => {
                self.slide(ctx, ctx.local_position(e.current.position).x)
            }
            PointerEvent::Up(e) if ctx.is_active() => {
                self.slide(ctx, ctx.local_position(e.state.position).x);
                if self
                    .drag
                    .take()
                    .is_some_and(|d| d.on_value && !d.moved && !d.fine)
                {
                    self.entry = Some(String::new());
                    self.refresh(ctx);
                }
            }
            PointerEvent::Cancel(_) => self.drag = None,
            _ => return,
        }
        ctx.set_handled();
    }

    fn on_text_event(
        &mut self,
        ctx: &mut EventCtx<'_>,
        _: &mut PropertiesMut<'_>,
        event: &TextEvent,
    ) {
        if let TextEvent::Keyboard(e) = event
            && ctx.is_focus_target()
            && !ctx.is_disabled()
            && e.state.is_down()
            && self.key(ctx, &e.key, e.modifiers.shift())
        {
            ctx.set_handled();
        }
    }

    fn update(&mut self, ctx: &mut UpdateCtx<'_>, _: &mut PropertiesMut<'_>, event: &Update) {
        if matches!(
            event,
            Update::FocusChanged(false) | Update::DisabledChanged(true)
        ) {
            self.drag = None;
            if self.entry.take().is_some() {
                ctx.request_cursor_icon_change();
                let value = self.display();
                ctx.mutate_child_later(&mut self.readout, move |mut label| {
                    Label::set_text(&mut label, value)
                });
            }
        }
        if matches!(
            event,
            Update::FocusChanged(_)
                | Update::HoveredChanged(_)
                | Update::ActiveChanged(_)
                | Update::DisabledChanged(_)
        ) {
            ctx.request_paint_only();
        }
    }

    fn children_ids(&self) -> ChildrenIds {
        ChildrenIds::from_slice(&[self.caption.id(), self.readout.id()])
    }

    fn register_children(&mut self, ctx: &mut RegisterCtx<'_>) {
        ctx.register_child(&mut self.caption);
        ctx.register_child(&mut self.readout);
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
        let value = ctx.compute_size(&mut self.readout, SizeDef::fit(size), size.into());
        ctx.run_layout(&mut self.readout, value);
        ctx.place_child(
            &mut self.readout,
            Point::new(
                size.width - value.width - INSET,
                (size.height - TRACK_HEIGHT - value.height) / 2.,
            ),
        );
        let name = ctx.compute_size(&mut self.caption, SizeDef::fit(size), size.into());
        let show = name.width + value.width + 3. * INSET <= size.width;
        ctx.set_stashed(&mut self.caption, !show);
        if show {
            ctx.run_layout(&mut self.caption, name);
            ctx.place_child(
                &mut self.caption,
                Point::new(INSET, (size.height - TRACK_HEIGHT - name.height) / 2.),
            );
        }
    }

    fn paint(&mut self, ctx: &mut PaintCtx<'_>, _: &PropertiesRef<'_>, painter: &mut Painter<'_>) {
        let bounds = ctx.border_box();
        let width = bounds.width();
        let hot = ctx.is_active() || ctx.is_hovered() || ctx.is_focus_target();
        let accent = self.scale.accent;
        let y = bounds.height() - TRACK_HEIGHT / 2. - 1.;
        let right = (width - INSET).max(INSET);
        let thumb = INSET + (right - INSET) * self.scale.fraction(self.value);

        painter.push_fill_clip(bounds.to_rounded_rect(5.));
        painter.fill_rect(
            bounds,
            if hot {
                Color::from_rgb8(50, 55, 64)
            } else {
                RAISED
            },
        );
        // The tool locks during a stroke. Keep its value visible and stable.
        let rail = |to| Rect::new(INSET, y - 1.5, to, y + 1.5).to_rounded_rect(1.5);
        painter
            .fill(rail(right), Color::from_rgb8(86, 94, 107))
            .draw();
        if !self.scale.automatic {
            painter.fill(rail(thumb), accent).draw();
            painter
                .fill(Circle::new((thumb, y), 4.), if hot { FG } else { accent })
                .draw();
        }
        if self.entry.is_some() {
            let field = Rect::new(width - VALUE_WIDTH, 1., width - 2., y - 5.);
            painter.fill_rect(field, BASE);
        }
        painter.pop_clip();
    }

    fn accessibility_role(&self) -> Role {
        Role::Slider
    }

    fn accessibility(&mut self, _: &mut AccessCtx<'_>, _: &PropertiesRef<'_>, node: &mut Node) {
        node.set_label(self.scale.name);
        node.set_orientation(Orientation::Horizontal);
        node.set_value(self.display());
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
