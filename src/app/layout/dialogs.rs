use super::*;

pub(super) fn rename(app: &App) -> impl WidgetView<App> + use<> {
    dialog(
        flex_col((
            label("Rename layer").text_size(19.).color(FG),
            xilem::view::text_input(app.layer_ui.rename_text.clone(), |a: &mut App, s| {
                a.layer_ui.rename_text = s
            }),
            label(app.notice.clone()).text_size(13.).color(accent()),
            flex_row((
                control("Cancel", false, cancel),
                FlexSpacer::Flex(1.),
                control("Rename", true, |a| {
                    match a.editor.session.rename(&a.layer_ui.rename_text) {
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
        label(title).text_size(15.).color(accent()),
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
    modal(
        490.,
        448.px().into(),
        flex_col((
            flex_row((
                label("History").text_size(19.).color(FG),
                label(save_state(app)).text_size(13.).color(MUTED),
                control("Timelapse", false, App::show_replay),
                FlexSpacer::Flex(1.),
                control("Done", false, cancel),
            )),
            playback::recording_row(app),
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
        (PasteLayer, "Paste image", "Move, resize and rotate a copy"),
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

fn close_detail(app: &App) -> &'static str {
    match (
        app.dirty(),
        app.practice.as_ref().is_some_and(|p| p.unsaved()),
    ) {
        (true, true) => "Your canvas edits and unsaved practice sheet will be lost.",
        (false, true) => "Your unsaved practice sheet will be lost.",
        _ => "Edits made since the last canvas save will be lost.",
    }
}

pub(super) fn confirm(app: &App, intent: Intent) -> impl WidgetView<App> + use<> {
    let (title, detail, caption) = match intent {
        Intent::Overwrite => (
            "Replace saved draft?",
            "The existing quick-save draft will be overwritten.",
            "Replace draft",
        ),
        Intent::LoadNamed | Intent::LoadDisk => (
            "Open another file?",
            "Unsaved changes to this canvas will be lost.",
            "Open file",
        ),
        Intent::Close => (
            "Close without saving?",
            close_detail(app),
            "Discard and close",
        ),
        Intent::Preset(..) => (
            "Replace this canvas?",
            "A blank canvas will replace your unsaved drawing.",
            "Replace canvas",
        ),
        Intent::New => (
            "Create a new document?",
            "Creating it will discard unsaved changes to this canvas.",
            "Continue",
        ),
        Intent::Open => (
            "Open saved draft?",
            "Unsaved changes to this canvas will be lost.",
            "Open draft",
        ),
    };
    let discard = action(
        caption,
        Color::from_rgb8(100, 49, 53),
        false,
        false,
        move |s| s.proceed(intent),
    );
    modal(
        408.,
        Dim::MaxContent,
        flex_col((
            label(title).text_size(17.).color(FG),
            label(detail).text_size(13.).color(MUTED),
            FlexSpacer::Fixed(5.px()),
            flex_row((
                FlexSpacer::Flex(1.),
                control("Cancel", false, cancel),
                discard,
            ))
            .gap(8.px()),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(8.px()),
    )
}
