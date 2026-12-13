use super::*;

pub(super) fn rename(app: &App) -> impl WidgetView<App> + use<> {
    dialog(
        210.,
        flex_col((
            label("Rename layer").text_size(19.).color(FG),
            xilem::view::text_input(app.layer_name.clone(), |a: &mut App, s| a.layer_name = s),
            label(app.notice.clone()).text_size(13.).color(MINT),
            flex_row((
                control("Cancel", false, cancel),
                FlexSpacer::Flex(1.),
                control("Rename", true, |a| {
                    match a.editor.session.rename(&a.layer_name) {
                        Ok(()) => cancel(a),
                        Err(msg) => a.notice = msg.into(),
                    }
                }),
            )),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(12.px()),
    )
}

fn stack(names: Vec<&'static str>, redo: bool) -> impl WidgetView<App> {
    let verb = if redo { "Redo" } else { "Undo" };
    let title = format!("{verb}   {}", names.len());
    let entries = names
        .into_iter()
        .enumerate()
        .map(move |(i, name)| {
            control(format!("{}   {name}", i + 1), false, move |a| {
                a.editor.travel(redo, i + 1);
            })
        })
        .collect::<Vec<_>>();
    flex_col((
        label(title).text_size(15.).color(MINT),
        entries
            .is_empty()
            .then(|| label("No steps").text_size(13.).color(MUTED)),
        portal(
            flex_col(entries)
                .cross_axis_alignment(CrossAxisAlignment::Stretch)
                .gap(5.px()),
        )
        .constrain_horizontal(true)
        .flex(1.),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(10.px())
}

pub(super) fn timeline(app: &App) -> impl WidgetView<App> + use<> {
    let s = &app.editor.session;
    dialog(
        448.,
        flex_col((
            flex_row((
                label("History").text_size(19.).color(FG),
                label(save_state(app)).text_size(13.).color(MUTED),
                FlexSpacer::Flex(1.),
                control("Done", false, cancel),
            )),
            label("Choose a step to undo or redo through it. Closest steps first.")
                .text_size(13.)
                .color(MUTED),
            flex_row((
                stack(s.past().collect(), false).flex(1.),
                stack(s.future().collect(), true).flex(1.),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(14.px())
            .flex(1.),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(14.px()),
    )
}

pub(super) fn layers() -> impl WidgetView<App> {
    let options = [
        (NewLayer, "Raster", "Paint, fill and erase pixels"),
        (VectorLayer, "Vector ink", "Move and restyle smooth paths"),
        (ShadowLayer, "Shadows", "Multiply · 55% opacity"),
        (LightLayer, "Lights", "Screen · 65% opacity"),
    ]
    .into_iter()
    .map(|(command, title, detail)| {
        button(
            flex_row((
                label(title).text_size(14.).color(FG),
                FlexSpacer::Flex(1.),
                label(detail).text_size(12.).color(MUTED),
            )),
            move |a: &mut App| a.run_key(command),
        )
        .height(43.px())
        .padding(10.px())
        .border_width(0.px())
        .background_color(RAISED)
        .corner_radius(7.px())
    })
    .collect::<Vec<_>>();
    dialog(
        310.,
        flex_col((
            flex_row((
                label("Add layer").text_size(19.).color(FG),
                FlexSpacer::Flex(1.),
                control("Cancel", false, cancel),
            )),
            options,
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(10.px()),
    )
}
