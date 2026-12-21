use std::collections::BTreeSet;

use xilem::{
    kurbo::{Affine, Circle, Rect, Stroke},
    peniko::ImageBrush,
    view::canvas,
};

use crate::workspace::{Location, ProjectPreview};

use super::*;

fn preset(name: &'static str, (width, height): (u32, u32), tint: Color) -> impl WidgetView<App> {
    let dimensions = format!("{width} × {height} px");
    let paper = canvas(move |_: &mut App, _, scene, size| {
        let ratio = f64::from(width) / f64::from(height);
        let height = (size.width / ratio).min(size.height) - 6.;
        let page = Rect::from_center_size(size.to_rect().center(), (height * ratio, height));
        let mut painter = Painter::new(scene);
        let shape = page.to_rounded_rect(4.);
        painter.fill(shape, tint.with_alpha(0.13)).draw();
        painter.stroke(shape, &Stroke::new(1.5), tint).draw();
        painter
            .fill(Circle::new((page.x1 - 7., page.y0 + 7.), 2.4), tint)
            .draw();
        let horizon = Rect::new(page.x0 + 4., page.y1 - 7., page.x1 - 4., page.y1 - 4.);
        painter.fill(horizon.to_rounded_rect(1.5), tint).draw();
    })
    .alt_text(name);
    let child = flex_row((
        sized_box(paper).dims((46.px(), 38.px())),
        flex_col((
            label(name).text_size(15.).color(FG),
            label(dimensions).text_size(12.).color(MUTED),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Start)
        .gap(4.px()),
        FlexSpacer::Flex(1.),
    ))
    .gap(10.px());
    button(child, move |app: &mut App| {
        app.request(Intent::Preset(width, height))
    })
    .padding(10.px())
    .background_color(panel_bg())
    .corner_radius(10.px())
    .border_width(0.px())
}

fn custom_size() -> impl WidgetView<App> {
    button(
        flex_row((
            sized_box(sized_box(icons::symbol(Icon::Add, "Custom size", true)).dims(22.px()))
                .dims((46.px(), 38.px())),
            flex_col((
                label("Custom size").text_size(15.).color(FG),
                label("Size & DPI").text_size(12.).color(MUTED),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Start)
            .gap(4.px()),
            FlexSpacer::Flex(1.),
        ))
        .gap(10.px()),
        |a: &mut App| a.dispatch(New),
    )
    .padding(10.px())
    .background_color(selected_bg())
    .border(accent().with_alpha(0.55), 1.px())
    .corner_radius(10.px())
}

// A suggestion uses the same visibility rules as Recent work. Only a
// deliberate Reveal draws a thumbnail of the open canvas.
fn resume_row(app: &App) -> Option<impl WidgetView<App> + use<>> {
    let entries = &app.collection.catalog.entries;
    let current = app.dirty() || app.io.target.is_some() || app.io.generation > 0;
    let hidden = entries.iter().any(|e| {
        e.hidden
            && app
                .io
                .target
                .as_ref()
                .is_some_and(|t| t.same_file(&e.location))
    });
    let can_reveal = current && !app.is_private() && !hidden;
    let reveal = can_reveal && app.io.home_preview;
    let recent = entries
        .iter()
        .find(|e| !e.hidden)
        .map(|e| e.location.clone());
    let doc = &app.editor.session.document;
    let (caption, title, primary) = if current {
        (
            if app.dirty() {
                "UNSAVED WORK"
            } else {
                "ON YOUR CANVAS"
            },
            if can_reveal {
                doc.name.as_str()
            } else {
                "Current canvas"
            },
            "Resume",
        )
    } else if let Some(location) = &recent {
        let title = match location {
            Location::Named { name, .. } => name.as_str(),
            Location::Quick => "Quick draft",
            Location::Disk(_) => "PC project",
        };
        ("LAST OPENED DRAWING", title, "Open")
    } else {
        return None;
    };
    let preview = canvas(|a: &mut App, ctx, scene, size| {
        let editor = &mut a.editor;
        editor
            .canvas
            .preview(scene, size, &editor.session.document, ctx.scale_factor());
    })
    .alt_text("Current drawing");
    let compact = app.viewport.compact || app.viewport.short;
    let title = short(title, if compact { 14 } else { 22 });
    let actions = flex_row((
        control(primary, false, move |a| {
            if current {
                a.dispatch(Canvas);
            } else if let Some(location) = &recent {
                a.open_project(location.clone());
            }
        }),
        can_reveal.then(|| {
            control(if reveal { "Conceal" } else { "Reveal" }, false, |a| {
                a.io.home_preview = !a.io.home_preview
            })
        }),
    ))
    .gap(8.px());
    let heading = flex_row((
        reveal.then(|| sized_box(preview).dims(56.px())),
        flex_col((
            label(caption).text_size(11.5).color(accent()),
            label(title)
                .text_size(if compact { 16. } else { 18. })
                .color(FG),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Start)
        .gap(4.px()),
    ))
    .gap(12.px());
    let row = flex_row((heading, actions, FlexSpacer::Flex(1.))).gap(12.px());
    Some(
        sized_box(row)
            .padding(9.px())
            .background_color(panel_bg())
            .corner_radius(10.px()),
    )
}

pub(super) fn content(app: &App) -> impl WidgetView<App> + use<> {
    let compact = app.viewport.compact || app.viewport.short;
    let custom = custom_size().flex(1.);
    let portrait = preset("Portrait", (1600, 2000), Color::from_rgb8(204, 175, 243)).flex(1.);
    let square = preset("Square", (1600, 1600), Color::from_rgb8(244, 179, 139)).flex(1.);
    let landscape = preset("Landscape", (1600, 1000), Color::from_rgb8(129, 205, 182)).flex(1.);
    let presets = if app.viewport.compact {
        flex_col((
            flex_row((custom, portrait)).gap(10.px()),
            flex_row((square, landscape)).gap(10.px()),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(10.px())
        .boxed()
    } else {
        flex_row((custom, portrait, square, landscape))
            .gap(12.px())
            .boxed()
    };
    let create = flex_col((
        flex_row((
            label("New canvas").text_size(22.).color(FG),
            FlexSpacer::Flex(1.),
            control("Open files", false, |a| a.dispatch(Library)),
            control("Templates", false, |a| {
                a.dispatch(Library);
                a.io.library.template = true;
                a.io.library.name.clear();
            }),
        )),
        presets,
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(10.px());

    let side = activity::content(app);
    let projects = projects(app);
    let overview = if app.viewport.roomy {
        let activity_card = zstack((sized_box(side)
            .dims((Dim::Stretch, Dim::MaxContent))
            .alignment(UnitPoint::TOP_LEFT),));
        flex_row((projects.flex(1.15), activity_card.flex(1.)))
            .cross_axis_alignment(CrossAxisAlignment::Start)
            .gap(26.px())
            .boxed()
    } else {
        flex_col((projects, side))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(18.px())
            .boxed()
    };
    portal(
        flex_col((create, resume_row(app), overview))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(if compact { 12.px() } else { 20.px() })
            .padding(if compact { 16.px() } else { 30.px() }),
    )
    .constrain_horizontal(true)
}

// Keep widget construction bounded when an existing library is first imported.
const PROJECTS_PER_PAGE: usize = 12;

fn projects(app: &App) -> impl WidgetView<App> + use<> {
    let view = &app.collection;
    let hidden = view.hidden;
    let entries = &view.catalog.entries;
    let visible = entries.iter().filter(|e| e.hidden == hidden);
    let folders = visible
        .clone()
        .filter_map(|e| match &e.location {
            Location::Named { folder, .. } => Some(folder.clone()),
            Location::Quick | Location::Disk(_) => None,
        })
        .collect::<BTreeSet<_>>();
    let folder = view.folder.as_ref().filter(|f| folders.contains(*f));
    let filters = folders
        .into_iter()
        .map(|name| {
            let selected = folder == Some(&name);
            control(short(&name, 16), selected, move |a| {
                a.collection.extra_pages = 0;
                a.collection.folder = Some(name.clone())
            })
        })
        .collect::<Vec<_>>();
    let mut matches = visible.filter(|e| match &e.location {
        Location::Quick => folder.is_none(),
        Location::Disk(_) => false,
        Location::Named { folder: group, .. } => folder.is_none_or(|f| f == group),
    });
    let rows = matches
        .by_ref()
        .take(PROJECTS_PER_PAGE * (1 + view.extra_pages))
        .map(|entry| {
            project_row(
                entry.location.clone(),
                (!hidden).then_some(entry.preview.as_ref()).flatten(),
                hidden,
                app.viewport.narrow,
            )
        })
        .collect::<Vec<_>>();
    let empty = rows.is_empty();
    let title = if hidden { "Hidden work" } else { "Recent work" };
    let filters = (!filters.is_empty()).then(|| {
        let mut buttons = filters.into_iter();
        let mut groups = Vec::new();
        while buttons.len() > 0 {
            groups.push(flex_row(buttons.by_ref().take(2).collect::<Vec<_>>()).gap(6.px()));
        }
        flex_row((
            control("All", folder.is_none(), |a| {
                a.collection.folder = None;
                a.collection.extra_pages = 0;
            }),
            flex_col(groups).gap(5.px()),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Start)
        .gap(6.px())
    });
    flex_col((
        flex_row((
            label(title).text_size(18.).color(FG),
            FlexSpacer::Flex(1.),
            (!hidden && !empty).then(|| {
                hinted(
                    control("Clear recent", false, |a| {
                        if a.io.pending.is_none() {
                            a.overlay = Overlay::RemoveProject(None);
                        }
                    }),
                    "Clear recent",
                    "Move recent projects to Hidden. Files stay on disk.",
                )
            }),
            control(
                if hidden {
                    "Back to recent"
                } else {
                    "Hidden work"
                },
                hidden,
                move |a| {
                    a.collection.reset_view();
                    a.collection.hidden = !hidden;
                },
            ),
        ))
        .gap(6.px()),
        filters,
        empty.then(|| {
            label(if hidden {
                "No hidden projects."
            } else {
                "Save a standard project to see it here."
            })
            .text_size(14.)
            .color(MUTED)
            .padding(12.px())
        }),
        flex_col(rows)
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(6.px()),
        matches
            .next()
            .map(|_| control("Show more", false, |a| a.collection.extra_pages += 1)),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(12.px())
}

fn short(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    format!("{}…", text.chars().take(limit - 1).collect::<String>())
}

fn project_row(
    location: Location,
    preview: Option<&ProjectPreview>,
    hidden: bool,
    compact: bool,
) -> impl WidgetView<App> + use<> {
    let (name, folder) = match &location {
        Location::Quick => ("Quick draft", "Quick save"),
        Location::Disk(_) => ("PC project", "This PC"),
        Location::Named { name, folder, .. } => (name.as_str(), folder.as_str()),
    };
    let details = flex_col((
        label(name.to_owned())
            .text_size(14.)
            .color(FG)
            .line_break_mode(LineBreaking::Clip),
        label(preview.map_or_else(
            || folder.to_owned(),
            |p| format!("{folder} · {} × {}", p.size.0, p.size.1),
        ))
        .text_size(12.)
        .color(MUTED)
        .line_break_mode(LineBreaking::Clip),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Start)
    .gap(3.px());
    let open = location.clone();
    let edit = location.clone();
    let delete = location.clone();
    flex_row((
        button(
            flex_row((project_thumbnail(preview), details.flex(1.))).gap(12.px()),
            move |a: &mut App| a.open_project(open.clone()),
        )
        .background_color(raised_bg())
        .border_width(0.px())
        .corner_radius(7.px())
        .height(PROJECT_HEIGHT.px())
        .padding(6.px())
        .flex(1.),
        row_button(
            Icon::MoveProject,
            "Move",
            "Rename or move project",
            compact,
            false,
            move |a| a.edit_project(Some(edit.clone())),
        ),
        row_button(
            if hidden { Icon::Visible } else { Icon::Hidden },
            if hidden { "Restore" } else { "Hide" },
            if hidden {
                "Restore to recent work"
            } else {
                "Hide from recent work"
            },
            compact,
            false,
            move |a| a.toggle_hidden(&location),
        ),
        row_button(
            Icon::Bin,
            "Delete",
            "Permanently delete project file (confirmation required)",
            compact,
            true,
            move |a| {
                if a.io.pending.is_none() {
                    a.notice.clear();
                    a.overlay = Overlay::RemoveProject(Some(delete.clone()));
                }
            },
        ),
    ))
    .gap(4.px())
    .padding(4.px())
    .background_color(panel_bg())
    .corner_radius(9.px())
}

const PROJECT_HEIGHT: f64 = 46.;

fn row_button(
    glyph: Icon,
    label_text: &'static str,
    description: &'static str,
    compact: bool,
    destructive: bool,
    click: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    let tint = if destructive {
        Color::from_rgb8(228, 154, 158)
    } else {
        FG
    };
    hinted(
        button(
            flex_row((
                sized_box(icons::tinted(glyph, description, tint)).dims(16.px()),
                (!compact).then(|| label(label_text).text_size(11.).color(tint)),
            ))
            .gap(4.px()),
            click,
        )
        .background_color(panel_bg())
        .border_width(0.px())
        .corner_radius(7.px())
        .height(32.px())
        .padding(6.px()),
        label_text,
        description,
    )
}

fn project_thumbnail(preview: Option<&ProjectPreview>) -> impl WidgetView<App> + use<> {
    let image = preview
        .and_then(|preview| preview.image.clone())
        .map(ImageBrush::new);
    let fallback = image.is_none();
    sized_box(zstack((
        image.map(|brush| {
            canvas(move |_: &mut App, _, scene, size| {
                let data = &brush.image;
                let scale =
                    (size.width / f64::from(data.width)).min(size.height / f64::from(data.height));
                let offset = (
                    (size.width - f64::from(data.width) * scale) / 2.,
                    (size.height - f64::from(data.height) * scale) / 2.,
                );
                Painter::new(scene)
                    .draw_image(&brush, Affine::translate(offset) * Affine::scale(scale));
            })
            .alt_text("Saved drawing thumbnail")
        }),
        fallback.then(|| {
            sized_box(icons::tinted(Icon::Layers, "No preview available", MUTED)).dims(21.px())
        }),
    )))
    .dims((40.px(), 32.px()))
    .background_color(recessed_bg())
    .corner_radius(5.px())
}

pub(super) fn remove_dialog(
    app: &App,
    location: Option<&Location>,
) -> impl WidgetView<App> + use<> {
    let busy = app.io.pending.is_some();
    let title = match location {
        Some(Location::Disk(_)) => "Manage this file on your PC".into(),
        Some(Location::Quick) => "Delete the quick draft?".into(),
        Some(Location::Named { name, .. }) => format!("Delete “{}”?", short(name, 22)),
        None => "Clear recent work?".into(),
    };
    let detail = if location.is_none() {
        "Move all recent projects to Hidden. Restore them there at any time."
    } else if location == app.io.target.as_ref() {
        "The saved file will be deleted permanently. The canvas stays open."
    } else {
        "The saved file will be deleted permanently. This cannot be undone."
    };
    dialog(
        flex_col((
            label(title).text_size(18.).color(FG),
            label(detail).text_size(12.).color(MUTED),
            (!app.notice.is_empty())
                .then(|| label(short(&app.notice, 54)).text_size(12.).color(accent())),
            flex_row((
                control(if busy { "Close" } else { "Cancel" }, false, cancel),
                FlexSpacer::Flex(1.),
                action(
                    if location.is_some() {
                        "Delete file"
                    } else {
                        "Clear recent"
                    },
                    if location.is_some() {
                        Color::from_rgb8(122, 53, 59)
                    } else {
                        accent()
                    },
                    location.is_none(),
                    busy,
                    App::confirm_removal,
                ),
            )),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(16.px()),
    )
}
