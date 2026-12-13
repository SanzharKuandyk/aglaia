use xilem::view::text_input;

use super::*;

pub(super) fn project(app: &App) -> impl WidgetView<App> + use<> {
    let new = matches!(app.overlay, Overlay::Project(None));
    let busy = app.pending.is_some();
    let lib = &app.library;
    dialog(
        flex_col((
            label(if new {
                "Save project"
            } else {
                "Rename or move"
            })
            .text_size(19.)
            .color(FG),
            label("File name").text_size(13.).color(MUTED),
            text_input(lib.name.clone(), |a: &mut App, s| a.library.name = s).disabled(busy),
            label("Folder  ·  Type a new name to create a folder")
                .text_size(13.)
                .color(MUTED),
            text_input(lib.folder.clone(), |a: &mut App, s| a.library.folder = s).disabled(busy),
            new.then(|| {
                flex_row((
                    control("Standard", !lib.private, |a| a.library.private = false).flex(1.),
                    control("Private", lib.private, |a| a.library.private = true).flex(1.),
                ))
                .gap(5.px())
            }),
            label(if lib.private {
                "Private projects stay off Home."
            } else if new {
                "Standard projects appear in Recent work."
            } else {
                "This changes the path. Unsaved edits stay in the canvas."
            })
            .text_size(12.)
            .color(MUTED),
            label(app.notice.chars().take(58).collect::<String>())
                .text_size(12.)
                .color(accent()),
            flex_row((
                control(if busy { "Hide" } else { "Cancel" }, false, cancel),
                FlexSpacer::Flex(1.),
                action(
                    if new { "Save" } else { "Apply" },
                    accent(),
                    true,
                    busy,
                    App::apply_project,
                ),
            )),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(10.px()),
    )
}

pub(super) fn content(app: &App) -> impl WidgetView<App> + use<> {
    let lib = &app.library;
    let template = lib.template;
    dialog(
        flex_col((
            flex_row((
                label("Projects & templates").text_size(19.).color(FG),
                FlexSpacer::Flex(1.),
                control("Export PNG", false, |a| a.run_key(Export)),
            )),
            flex_row((
                control("Project", !template, |a| a.library.template = false).flex(1.),
                control("Template", template, |a| a.library.template = true).flex(1.),
            ))
            .gap(6.px()),
            flex_row((
                control("Private", lib.private, |a| a.library.private = true).flex(1.),
                control("Standard", !lib.private, |a| a.library.private = false).flex(1.),
            ))
            .gap(6.px()),
            label("Folder").text_size(13.).color(MUTED),
            text_input(lib.folder.clone(), |a: &mut App, s| a.library.folder = s)
                .placeholder("Sketches"),
            label("Name").text_size(13.).color(MUTED),
            text_input(lib.name.clone(), |a: &mut App, s| a.library.name = s)
                .placeholder("Character study"),
            label(if lib.private {
                "Private folders hide Home previews. Files are unencrypted."
            } else {
                "Standard projects appear in Recent work on Home."
            })
            .text_size(13.)
            .color(MUTED),
            label(app.notice.clone()).text_size(13.).color(accent()),
            flex_row((
                control("Cancel", false, cancel),
                FlexSpacer::Flex(1.),
                control(if template { "Use template" } else { "Open" }, false, |a| {
                    a.named_file(false)
                }),
                control(
                    if template { "Save template" } else { "Save as" },
                    true,
                    |a| a.named_file(true),
                ),
            ))
            .gap(8.px()),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(10.px()),
    )
}

pub(super) fn export(app: &App) -> impl WidgetView<App> + use<> {
    let busy = app.pending == Some(Export);
    dialog(
        flex_col((
            label("Export PNG").text_size(19.).color(FG),
            label("Full path in an existing folder")
                .text_size(13.)
                .color(MUTED),
            text_input(app.export_path.clone(), |a: &mut App, s| a.export_path = s)
                .placeholder(if cfg!(windows) {
                    r"C:\Art\study.png"
                } else {
                    "/home/artist/study.png"
                })
                .disabled(busy),
            flex_row((
                control("White paper", !app.transparent, move |a| {
                    if !busy {
                        a.transparent = false
                    }
                })
                .flex(1.),
                control("Transparent", app.transparent, move |a| {
                    if !busy {
                        a.transparent = true
                    }
                })
                .flex(1.),
            ))
            .gap(6.px()),
            label("Visible layers at full size. Existing files are preserved.")
                .text_size(13.)
                .color(MUTED),
            label(if busy {
                "Exporting…".into()
            } else {
                app.notice.chars().take(56).collect::<String>()
            })
            .text_size(13.)
            .color(accent()),
            flex_row((
                control(if busy { "Hide" } else { "Cancel" }, false, cancel),
                FlexSpacer::Flex(1.),
                (!busy).then(|| control("Export PNG", true, App::export)),
            )),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(10.px()),
    )
}
