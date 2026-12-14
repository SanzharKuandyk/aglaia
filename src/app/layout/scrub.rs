//! A slider and a numeric editor sharing one value. Only committed values
//! reach the app. A partially typed number belongs to the text editor.
use std::ops::RangeInclusive;

use xilem::{
    Color, Pod, ViewCtx,
    core::{MessageCtx, MessageResult, Mut, View, ViewMarker},
    masonry::widgets::Label,
};

use crate::config::TOOL_DIAMETER;

use super::{App, accent, hairline, recessed_bg};

mod geometry;
mod widget;

pub(super) use widget::Scrubber;

#[derive(Clone, Copy, PartialEq)]
struct Scale {
    accent: Color,
    recessed: Color,
    hairline: Color,
    name: &'static str,
    unit: &'static str,
    min: u32,
    max: u32,
    step: u32,
    offset: i32,
    automatic: bool,
}

impl Scale {
    fn quantize(self, value: f64) -> u32 {
        let steps = ((value - f64::from(self.min)) / f64::from(self.step)).round();
        (f64::from(self.min) + steps * f64::from(self.step))
            .clamp(f64::from(self.min), f64::from(self.max)) as u32
    }

    fn fraction(self, value: u32) -> f64 {
        let linear = f64::from(value - self.min) / f64::from(self.max - self.min);
        if self.diameter() {
            linear.cbrt()
        } else {
            linear
        }
    }

    // Reserve half the rail for fine tips up to 65 px. Numeric entry,
    // label dragging and keyboard adjustments still use exact pixels.
    fn diameter(self) -> bool {
        self.unit == " px" && (self.min..=self.max) == TOOL_DIAMETER
    }

    fn format(self, value: u32) -> String {
        if self.automatic {
            return "Auto".into();
        }
        if self.offset != 0 {
            let signed = value as i32 + self.offset;
            if signed > 0 {
                return format!("+{signed}{}", self.unit);
            }
            return format!("{signed}{}", self.unit);
        }
        format!("{value}{}", self.unit)
    }
}

pub(super) struct ScrubView<F> {
    scale: Scale,
    value: u32,
    disabled: bool,
    change: F,
}

pub(super) fn scrub<F: Fn(&mut App, u32) + Send + Sync + 'static>(
    name: &'static str,
    value: u32,
    range: RangeInclusive<u32>,
    unit: &'static str,
    change: F,
) -> ScrubView<F> {
    let (min, max) = range.into_inner();
    debug_assert!(min < max);
    ScrubView {
        scale: Scale {
            accent: accent(),
            recessed: recessed_bg(),
            hairline: hairline(),
            name,
            unit,
            min,
            max,
            step: 1,
            offset: 0,
            automatic: false,
        },
        value: value.clamp(min, max),
        disabled: false,
        change,
    }
}

impl<F> ScrubView<F> {
    pub fn step(mut self, step: u32) -> Self {
        self.scale.step = step.max(1);
        self
    }

    pub fn automatic(mut self, automatic: bool) -> Self {
        self.scale.automatic = automatic;
        self
    }

    pub fn signed_offset(mut self, offset: i32) -> Self {
        self.scale.offset = offset;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl<F> ViewMarker for ScrubView<F> {}

impl<F: Fn(&mut App, u32) + Send + Sync + 'static> View<App, (), ViewCtx> for ScrubView<F> {
    type Element = Pod<Scrubber>;

    type ViewState = ();

    fn build(&self, ctx: &mut ViewCtx, _: &mut App) -> (Self::Element, ()) {
        let pod = ctx.with_action_widget(|ctx| {
            let mut pod = ctx.create_pod(Scrubber::new(self.scale, self.value));
            pod.new_widget.options.disabled = self.disabled;
            pod
        });
        (pod, ())
    }

    fn rebuild(
        &self,
        prev: &Self,
        _: &mut (),
        _: &mut ViewCtx,
        mut el: Mut<'_, Self::Element>,
        _: &mut App,
    ) {
        if prev.disabled != self.disabled {
            el.ctx.set_disabled(self.disabled);
        }
        let field = &mut el.widget;
        if field.scale != self.scale || field.value != self.value {
            if field.scale.name != self.scale.name {
                Label::set_text(&mut el.ctx.get_mut(&mut field.caption), self.scale.name);
            }
            field.scale = self.scale;
            field.value = self.value;
            field.entry = None;
            el.ctx.request_layout();
            Label::set_text(
                &mut el.ctx.get_mut(&mut field.readout),
                self.scale.format(self.value),
            );
            el.ctx.request_render();
        }
    }

    fn teardown(&self, _: &mut (), ctx: &mut ViewCtx, el: Mut<'_, Self::Element>) {
        ctx.teardown_action_source(el);
    }

    fn message(
        &self,
        _: &mut (),
        message: &mut MessageCtx,
        _: Mut<'_, Self::Element>,
        app: &mut App,
    ) -> MessageResult<()> {
        let Some(value) = message.take_message::<u32>() else {
            return MessageResult::Stale;
        };
        if !self.disabled {
            (self.change)(app, *value);
        }
        MessageResult::Action(())
    }
}
