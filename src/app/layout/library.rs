use xilem::view::text_input;

use crate::workspace::Purpose;

use super::*;

fn folder(app: &App) -> impl WidgetView<App> + use<> {
    flex_col((
        label(if app.io.library.private {
            "Private library folder"
        } else {
            "Insomnia library folder"
        })
        .text_size(13.)
        .color(MUTED),
        flex_row((
            text_input(app.io.library.folder.clone(), |a: &mut App, name| {
                a.io.library.folder = name
            })
            .placeholder("Type a new folder name")
            .disabled(app.io.pending.is_some())
            .flex(1.),
            action(
                "Choose…",
                RAISED,
                false,
                app.io.pending.is_some(),
                App::list_folders,
            ),
        ))
        .gap(6.px()),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(5.px())
}

pub(super) fn folders(app: &App, names: &[String]) -> impl WidgetView<App> + use<> {
    let rows = names
        .iter()
        .map(|name| {
            let selected = app.io.library.folder == *name;
            let name = name.clone();
            control(name.clone(), selected, move |a| {
                a.io.library.folder = name.clone();
                a.io.destinations.folders = None;
            })
        })
        .collect::<Vec<_>>();
    dialog(
        flex_col((
            label(if app.io.library.private {
                "Private folders"
            } else {
                "Insomnia folders"
            })
            .text_size(18.)
            .color(FG),
            label("Type a new folder name in the save form to create it.")
                .text_size(12.)
                .color(MUTED),
            names
                .is_empty()
                .then(|| label("No folders here yet.").text_size(13.).color(FG)),
            (!names.is_empty()).then(|| {
                sized_box(
                    portal(
                        flex_col(rows)
                            .cross_axis_alignment(CrossAxisAlignment::Stretch)
                            .gap(4.px()),
                    )
                    .constrain_horizontal(true),
                )
                .height((names.len().min(7) as f64 * 36.).px())
            }),
            control("Back", false, |a| a.io.destinations.folders = None),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(10.px()),
    )
}

pub(super) fn project(app: &App) -> impl WidgetView<App> + use<> {
    let new = matches!(app.overlay, Overlay::Project(None));
    let busy = app.io.pending.is_some();
    let lib = &app.io.library;
    dialog(
        flex_col((
            label(if new {
                "Save project"
            } else {
                "Rename or move"
            })
            .text_size(19.)
            .color(FG),
            label("Project name").text_size(13.).color(MUTED),
            text_input(lib.name.clone(), |a: &mut App, s| a.io.library.name = s).disabled(busy),
            folder(app),
            new.then(|| {
                flex_row((
                    control("Standard", !lib.private, |a| a.io.library.private = false).flex(1.),
                    control("Private", lib.private, |a| a.io.library.private = true).flex(1.),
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
                action("Cancel", RAISED, false, busy, cancel),
                new.then(|| {
                    action("Save to PC…", RAISED, false, busy, |a| {
                        a.browse(Purpose::SaveProject)
                    })
                }),
                FlexSpacer::Flex(1.),
                action(
                    if new { "Save in library" } else { "Apply" },
                    accent(),
                    true,
                    busy,
                    App::apply_project,
                ),
            ))
            .gap(6.px()),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(10.px()),
    )
}

pub(super) fn content(app: &App) -> impl WidgetView<App> + use<> {
    let lib = &app.io.library;
    let template = lib.template;
    dialog(
        flex_col((
            flex_row((
                label("Files").text_size(19.).color(FG),
                FlexSpacer::Flex(1.),
                control("Export PNG", false, |a| a.run_key(Export)),
            )),
            flex_row((
                label("This PC").text_size(14.).color(FG),
                FlexSpacer::Flex(1.),
                control("Open .insomnia…", false, |a| {
                    a.browse(Purpose::OpenProject)
                }),
                control("Save to PC…", false, |a| a.browse(Purpose::SaveProject)),
            ))
            .gap(6.px())
            .padding(8.px())
            .background_color(BASE)
            .corner_radius(8.px()),
            label("Insomnia library").text_size(15.).color(FG),
            flex_row((
                control("Project", !template, |a| a.io.library.template = false).flex(1.),
                control("Template", template, |a| a.io.library.template = true).flex(1.),
            ))
            .gap(6.px()),
            flex_row((
                control("Private", lib.private, |a| a.io.library.private = true).flex(1.),
                control("Standard", !lib.private, |a| a.io.library.private = false).flex(1.),
            ))
            .gap(6.px()),
            folder(app),
            label("Name").text_size(13.).color(MUTED),
            text_input(lib.name.clone(), |a: &mut App, s| a.io.library.name = s)
                .placeholder("Character study"),
            label(if lib.private {
                "Private folders hide Home previews. Files are unencrypted."
            } else {
                "Standard projects appear in Recent work on Home."
            })
            .text_size(13.)
            .color(MUTED),
            label(app.notice.chars().take(58).collect::<String>())
                .text_size(12.)
                .color(accent()),
            flex_row((
                control("Cancel", false, cancel),
                FlexSpacer::Flex(1.),
                control(if template { "Use template" } else { "Open" }, false, |a| {
                    a.named_file(false)
                }),
                control(
                    if template {
                        "Save template"
                    } else {
                        "Save in library"
                    },
                    true,
                    |a| a.named_file(true),
                ),
            ))
            .gap(8.px()),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(7.px()),
    )
}

pub(super) fn export(app: &App) -> impl WidgetView<App> + use<> {
    let busy = app.io.pending.is_some();
    dialog(
        flex_col((
            label("Export PNG").text_size(19.).color(FG),
            label("This PC   ·   PNG file location")
                .text_size(13.)
                .color(MUTED),
            flex_row((
                text_input(app.io.export_path.clone(), |a: &mut App, s| {
                    a.io.export_path = s
                })
                .placeholder(if cfg!(windows) {
                    r"C:\Art\study.png"
                } else {
                    "/home/artist/study.png"
                })
                .disabled(busy)
                .flex(1.),
                action("Browse…", RAISED, false, busy, |a| {
                    a.browse(Purpose::ExportPng)
                }),
            ))
            .gap(6.px()),
            flex_row((
                control("White paper", !app.io.transparent, move |a| {
                    if !busy {
                        a.io.transparent = false
                    }
                })
                .flex(1.),
                control("Transparent", app.io.transparent, move |a| {
                    if !busy {
                        a.io.transparent = true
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
