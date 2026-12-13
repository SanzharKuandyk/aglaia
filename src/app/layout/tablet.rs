use crate::app::tablet::{Response, TouchMode};
use crate::brush::Brush as BrushSettings;
use crate::brush::Tip;
use crate::workspace::Request;

use super::*;

pub(super) fn content(app: &App) -> impl WidgetView<App> + use<> {
    let settings = app.pen.draft;
    let modes = [
        ("Navigate", TouchMode::Navigate),
        ("Draw", TouchMode::Draw),
        ("Ignore", TouchMode::Ignore),
    ]
    .into_iter()
    .map(|(name, mode)| {
        control(name, settings.touch == mode, move |a| {
            a.pen.draft.touch = mode
        })
        .flex(1.)
    })
    .collect::<Vec<_>>();
    let curves = [
        ("Soft", Response::Soft),
        ("Linear", Response::Linear),
        ("Firm", Response::Firm),
    ]
    .into_iter()
    .map(|(name, curve)| {
        control(name, settings.curve == curve, move |a| {
            a.pen.draft.curve = curve
        })
        .flex(1.)
    })
    .collect::<Vec<_>>();
    let touch_hint = match settings.touch {
        TouchMode::Navigate => "One finger pans. Pinch with two fingers to zoom.",
        TouchMode::Draw => "One contact draws. A second switches to navigation.",
        TouchMode::Ignore => "Ignore raw touch contacts on the canvas.",
    };
    dialog(
        478.,
        flex_col((
            label("Pen & touch").text_size(19.).color(FG),
            label("Touch on canvas").text_size(13.).color(MUTED),
            flex_row(modes).gap(6.px()),
            label(touch_hint).text_size(12.).color(FG),
            label("If your pen pans instead of drawing, try Draw.")
                .text_size(12.)
                .color(MUTED),
            flex_row((
                label("Rotation gestures").text_size(13.).color(FG),
                FlexSpacer::Flex(1.),
                control(
                    if settings.rotate { "On" } else { "Off" },
                    settings.rotate,
                    |a| a.pen.draft.rotate = !a.pen.draft.rotate,
                ),
            )),
            label("Pressure response").text_size(13.).color(MUTED),
            flex_row(curves).gap(6.px()),
            flex_row((
                label(format!(
                    "Test stroke    /    Input pressure   {:.0}%",
                    app.test_pad.pressure * 100.
                ))
                .text_size(12.)
                .color(MUTED),
                FlexSpacer::Flex(1.),
                control("Clear", false, |a| a.test_pad.clear()),
            )),
            try_brush::pad(BrushSettings::default().preset(Tip::Nib)),
            FlexSpacer::Flex(1.),
            flex_row((
                control("Cancel", false, cancel),
                FlexSpacer::Flex(1.),
                control("Apply", true, |a| {
                    let data = a.pen.apply();
                    cancel(a);
                    if !a
                        .jobs
                        .as_ref()
                        .is_some_and(|tx| tx.send(Request::WriteTablet(data)).is_ok())
                    {
                        a.notice = "Pen settings available this session only".into()
                    }
                }),
            )),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(9.px()),
    )
}
