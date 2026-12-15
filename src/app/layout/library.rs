use xilem::{masonry::properties::AutoHideScrollBar, view::text_input};

use crate::workspace::{Location, Purpose};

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

fn folder_row(
    name: String,
    selected: bool,
    project_count: Option<usize>,
) -> impl WidgetView<App> + use<> {
    let pick_name = name.clone();
    let count_text = project_count.and_then(|n| match n {
        0 => None,
        1 => Some("1 project".to_owned()),
        _ => Some(format!("{n} projects")),
    });
    button(
        flex_row((
            sized_box(icons::tinted(
                Icon::Folder,
                "Folder",
                if selected { accent() } else { MUTED },
            ))
            .dims(16.px()),
            label(name)
                .text_size(13.)
                .color(if selected { accent() } else { FG })
                .line_break_mode(LineBreaking::Clip)
                .flex(1.),
            count_text.map(|text| label(text).text_size(11.).color(MUTED)),
            if selected {
                label("Current ✓")
                    .text_size(11.)
                    .color(accent())
                    .padding(Padding::from_vh(2.px(), 6.px()))
                    .background_color(accent().with_alpha(0.14))
                    .corner_radius(4.px())
                    .boxed()
            } else {
                label("Select ›").text_size(11.5).color(MUTED).boxed()
            },
        ))
        .gap(8.px()),
        move |a: &mut App| {
            a.io.library.folder = pick_name.clone();
            a.io.destinations.folders = None;
            a.notice.clear();
        },
    )
    .height(38.px())
    .padding(Padding::from_vh(5.px(), 10.px()))
    .background_color(if selected {
        selected_bg()
    } else {
        Color::TRANSPARENT
    })
    .border(
        if selected {
            accent().with_alpha(0.65)
        } else {
            Color::TRANSPARENT
        },
        1.px(),
    )
    .corner_radius(7.px())
}

pub(super) fn folders(app: &App, names: &[String]) -> impl WidgetView<App> + use<> {
    let private = app.io.library.private;
    let count_badge = match names.len() {
        0 => "Empty".to_owned(),
        1 => "1 folder".to_owned(),
        n => format!("{n} folders"),
    };
    let rows = names
        .iter()
        .map(|name| {
            let selected = app.io.library.folder == *name;
            let count = (!private).then(|| {
                app.collection
                    .catalog
                    .entries
                    .iter()
                    .filter(|entry| {
                        matches!(
                            &entry.location,
                            Location::Named {
                                folder,
                                private: false,
                                ..
                            } if folder == name
                        )
                    })
                    .count()
            });
            folder_row(name.clone(), selected, count)
        })
        .collect::<Vec<_>>();

    let list_height = (names.len().clamp(1, 6) as f64 * 42. + 14.).min(266.);
    let well = if names.is_empty() {
        sized_box(
            flex_col((
                FlexSpacer::Flex(1.),
                label("No folders yet").text_size(13.5).color(FG),
                label("Create your first in-app folder below.")
                    .text_size(12.)
                    .color(MUTED),
                FlexSpacer::Flex(1.),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Center)
            .gap(4.px())
            .padding(14.px()),
        )
        .height(92.px())
        .background_color(recessed_bg())
        .border(hairline(), 1.px())
        .corner_radius(9.px())
        .boxed()
    } else {
        sized_box(
            portal(
                flex_col(rows)
                    .cross_axis_alignment(CrossAxisAlignment::Stretch)
                    .gap(4.px())
                    .padding(Padding {
                        left: 6.px(),
                        top: 6.px(),
                        right: 10.px(),
                        bottom: 6.px(),
                    }),
            )
            .constrain_horizontal(true)
            .prop(AutoHideScrollBar(true)),
        )
        .height(list_height.px())
        .background_color(recessed_bg())
        .border(hairline(), 1.px())
        .corner_radius(9.px())
        .boxed()
    };

    dialog(
        flex_col((
            flex_row((
                sized_box(icons::tinted(Icon::Folder, "Insomnia folders", accent())).dims(18.px()),
                label(if private {
                    "Private folders"
                } else {
                    "Insomnia folders"
                })
                .text_size(17.)
                .color(FG),
                label(count_badge)
                    .text_size(11.)
                    .color(MUTED)
                    .padding(Padding::from_vh(2.px(), 7.px()))
                    .background_color(recessed_bg())
                    .border(hairline(), 1.px())
                    .corner_radius(5.px()),
                FlexSpacer::Flex(1.),
                button(label("← Back").text_size(12.).color(FG), |a: &mut App| {
                    a.io.destinations.folders = None;
                    a.notice.clear();
                })
                .height(28.px())
                .padding(Padding::from_vh(4.px(), 10.px()))
                .background_color(raised_bg())
                .border(hairline(), 1.px())
                .corner_radius(6.px()),
            ))
            .gap(7.px()),
            label(if private {
                "Stored inside Insomnia's private library — hidden from Home and separate from your PC folders."
            } else {
                "Stored inside Insomnia's app library — separate from your PC folders."
            })
            .text_size(12.)
            .color(MUTED)
            .line_break_mode(LineBreaking::WordWrap),
            well,
            flex_col((
                label("Or use a new folder name").text_size(12.).color(MUTED),
                flex_row((
                    text_input(app.io.library.folder.clone(), |a: &mut App, name| {
                        a.io.library.folder = name;
                    })
                    .placeholder("e.g. Characters, Studies")
                    .flex(1.),
                    control("Use folder", true, |a| {
                        let folder = a.io.library.folder.trim().to_owned();
                        match Location::named(&folder, "x", a.io.library.private, false) {
                            Ok(_) => {
                                a.io.library.folder = folder;
                                a.io.destinations.folders = None;
                                a.notice.clear();
                            }
                            Err(msg) => a.notice = msg.into(),
                        }
                    }),
                ))
                .gap(6.px()),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(5.px()),
            (!app.notice.is_empty()).then(|| {
                label(app.notice.chars().take(58).collect::<String>())
                    .text_size(12.)
                    .color(accent())
            }),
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
    let format = app.io.export_format;
    let is_psd = format == crate::workspace::ExportFormat::Psd;
    let switch_format = |a: &mut App, next: crate::workspace::ExportFormat| {
        if a.io.pending.is_some() || a.io.export_format == next {
            return;
        }
        a.io.export_format = next;
        let current = a.io.export_path.trim().to_owned();
        if !current.is_empty() {
            let mut path = std::path::PathBuf::from(current);
            path.set_extension(next.extension());
            a.io.export_path = path.to_string_lossy().into_owned();
        }
    };
    let browse_purpose = if is_psd {
        Purpose::ExportPsd
    } else {
        Purpose::ExportPng
    };
    dialog(
        flex_col((
            label(if is_psd {
                "Export PSD (Layered)"
            } else {
                "Export PNG"
            })
            .text_size(19.)
            .color(FG),
            flex_row((
                control("PNG (Flattened)", !is_psd, move |a| {
                    switch_format(a, crate::workspace::ExportFormat::Png)
                })
                .flex(1.),
                control("PSD (Layered)", is_psd, move |a| {
                    switch_format(a, crate::workspace::ExportFormat::Psd)
                })
                .flex(1.),
            ))
            .gap(6.px()),
            label(if is_psd {
                "This PC   ·   Layered Photoshop (.psd) file"
            } else {
                "This PC   ·   PNG file location"
            })
            .text_size(13.)
            .color(MUTED),
            flex_row((
                text_input(app.io.export_path.clone(), |a: &mut App, s| {
                    a.io.export_path = s
                })
                .placeholder(if cfg!(windows) {
                    if is_psd {
                        r"C:\Art\study.psd"
                    } else {
                        r"C:\Art\study.png"
                    }
                } else if is_psd {
                    "/home/artist/study.psd"
                } else {
                    "/home/artist/study.png"
                })
                .disabled(busy)
                .flex(1.),
                action("Browse…", RAISED, false, busy, move |a| {
                    a.browse(browse_purpose)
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
            label(if is_psd {
                "Preserves layers, folders, clipping, blends and visibility."
            } else {
                "Visible layers at full size. Existing files are preserved."
            })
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
                (!busy).then(|| {
                    control(
                        if is_psd { "Export PSD" } else { "Export PNG" },
                        true,
                        App::export,
                    )
                }),
            )),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(10.px()),
    )
}
