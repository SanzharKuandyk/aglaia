//! Live display preferences. Use the actual application palette for the previews.
use crate::app::preferences::{Preferences, Scheme, Surround};

use super::*;

fn theme_card(scheme: Scheme, selected: bool) -> impl WidgetView<App> {
    let colors = scheme.palette();
    let sample = flex_row((
        sized_box(label(""))
            .dims(14.px())
            .corner_radius(7.px())
            .background_color(colors.accent),
        label(scheme.name()).text_size(13.).color(FG),
    ))
    .gap(7.px());
    button(sample, move |app: &mut App| {
        app.set_display(|p| p.scheme = scheme)
    })
    .height(44.px())
    .corner_radius(7.px())
    .background_color(if selected {
        colors.selected
    } else {
        colors.panel
    })
    .border(if selected { colors.accent } else { RAISED }, 1.px())
}

fn row(title: &'static str, options: impl WidgetView<App>) -> impl WidgetView<App> {
    flex_row((
        label(title).text_size(13.).color(FG),
        FlexSpacer::Flex(1.),
        options,
    ))
    .gap(8.px())
}

fn toggle(on: bool, update: fn(&mut Preferences, bool)) -> impl WidgetView<App> {
    flex_row(
        [("Off", false), ("On", true)]
            .into_iter()
            .map(|(label, value)| {
                sized_box(control(label, on == value, move |a| {
                    a.set_display(|p| update(p, value))
                }))
                .width(60.px())
            })
            .collect::<Vec<_>>(),
    )
    .gap(4.px())
}

pub(super) fn content(app: &App) -> impl WidgetView<App> + use<> {
    let prefs = app.display.current;
    let themes = Scheme::ALL
        .into_iter()
        .map(|scheme| theme_card(scheme, prefs.scheme == scheme).flex(1.))
        .collect::<Vec<_>>();
    let surround = Surround::ALL
        .into_iter()
        .map(|shade| {
            sized_box(control(shade.name(), prefs.surround == shade, move |a| {
                a.set_display(|p| p.surround = shade)
            }))
            .width(60.px())
        })
        .collect::<Vec<_>>();
    let outline = [("Black", false), ("White", true)]
        .into_iter()
        .map(|(label, light)| {
            sized_box(control(label, prefs.light_selection == light, move |a| {
                a.set_display(|p| p.light_selection = light)
            }))
            .width(60.px())
        })
        .collect::<Vec<_>>();
    let options = flex_col((
        row("Canvas surround", flex_row(surround).gap(4.px())),
        row("Selection outline", flex_row(outline).gap(4.px())),
        row(
            "Brush & eraser ring",
            toggle(prefs.show_ring, |p, on| p.show_ring = on),
        ),
        row(
            "Canvas status bar",
            toggle(prefs.show_footer, |p, on| p.show_footer = on),
        ),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(10.px())
    .padding(16.px())
    .background_color(panel_bg())
    .corner_radius(10.px());

    let body = flex_col((
        flex_row((
            label("Editor settings").text_size(21.).color(FG),
            FlexSpacer::Flex(1.),
            control("Reset display", false, |a| {
                a.set_display(|p| *p = Preferences::default())
            }),
            control("Canvas", true, |a| a.dispatch(Canvas)),
        ))
        .gap(8.px()),
        label("Theme").text_size(14.).color(MUTED),
        flex_row(themes).gap(8.px()),
        options,
        flex_row((
            control("Pen & touch", false, |a| a.dispatch(Tablet)),
            control("Quick keys", false, |a| a.dispatch(QuickKeys)),
            control("Edit layout", false, |a| a.dispatch(Layouts)),
        ))
        .gap(8.px()),
        label("Changes apply immediately. Your artwork stays the same.")
            .text_size(12.)
            .color(MUTED),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(if app.short { 10.px() } else { 16.px() });
    zstack(sized_box(body).dims((
        (app.window_width - 48.).clamp(460., 720.).px(),
        Dim::MaxContent,
    )))
}
