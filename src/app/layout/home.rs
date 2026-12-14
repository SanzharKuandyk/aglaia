use std::collections::BTreeSet;

use xilem::{
    kurbo::{Circle, Rect, Stroke},
    view::canvas,
};

use crate::workspace::Location;

use super::*;

fn preset(name: &'static str, dimensions: Option<(u32, u32)>, tint: Color) -> impl WidgetView<App> {
    let size = match dimensions {
        None => "Choose a size".to_owned(),
        Some((width, height)) => format!("{width} × {height} px"),
    };
    let paper = canvas(move |_: &mut App, _, scene, size| {
        let ratio = dimensions.map_or(1., |(w, h)| w as f64 / h as f64);
        let height = (size.width / ratio).min(size.height) - 6.;
        let page = Rect::from_center_size(size.to_rect().center(), (height * ratio, height));
        let mut painter = Painter::new(scene);
        let shape = page.to_rounded_rect(4.);
        painter.fill(shape, tint.with_alpha(0.13)).draw();
        painter.stroke(shape, &Stroke::new(1.5), tint).draw();
        let center = page.center();
        if dimensions.is_none() {
            for (w, h) in [(12., 2.), (2., 12.)] {
                painter
                    .fill(
                        Rect::from_center_size(center, (w, h)).to_rounded_rect(1.),
                        tint,
                    )
                    .draw();
            }
        } else {
            painter
                .fill(Circle::new((page.x1 - 7., page.y0 + 7.), 2.4), tint)
                .draw();
            let horizon = Rect::new(page.x0 + 4., page.y1 - 7., page.x1 - 4., page.y1 - 4.);
            painter.fill(horizon.to_rounded_rect(1.5), tint).draw();
        }
    })
    .alt_text(name);
    let child = flex_row((
        sized_box(paper).dims((46.px(), 38.px())),
        flex_col((
            label(name).text_size(15.).color(FG),
            label(size).text_size(12.).color(MUTED),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Start)
        .gap(4.px()),
        FlexSpacer::Flex(1.),
    ))
    .gap(10.px());
    button(child, move |app: &mut App| match dimensions {
        Some((width, height)) => app.request(Intent::Preset(width, height)),
        None => app.dispatch(New),
    })
    .padding(13.px())
    .background_color(panel_bg())
    .corner_radius(10.px())
    .border_width(0.px())
}

// A suggestion uses the same visibility rules as Recent work. Only a
// deliberate Reveal draws a thumbnail of the open canvas.
fn resume_row(app: &App) -> impl WidgetView<App> + use<> {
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
            if reveal {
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
        ("CONTINUE DRAWING", title, "Resume")
    } else {
        ("INSOMNIA", "Start a drawing", "New canvas")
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
        control(primary, true, move |a| {
            if current {
                a.dispatch(Canvas);
            } else if let Some(location) = &recent {
                a.open_project(location.clone());
            } else {
                a.dispatch(New);
            }
        }),
        control("Open files", false, |a| a.dispatch(Library)),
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
                .text_size(if compact { 21. } else { 25. })
                .color(FG),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Start)
        .gap(4.px()),
    ))
    .gap(12.px());
    if compact {
        flex_col((heading, actions))
            .cross_axis_alignment(CrossAxisAlignment::Start)
            .gap(10.px())
            .boxed()
    } else {
        flex_row((heading, FlexSpacer::Flex(1.), actions))
            .gap(12.px())
            .boxed()
    }
}

pub(super) fn content(app: &App) -> impl WidgetView<App> + use<> {
    let compact = app.viewport.compact || app.viewport.short;
    let portrait = preset(
        "Portrait",
        Some((1600, 2000)),
        Color::from_rgb8(204, 175, 243),
    )
    .flex(1.);
    let square = preset(
        "Square",
        Some((1600, 1600)),
        Color::from_rgb8(244, 179, 139),
    )
    .flex(1.);
    let landscape = preset(
        "Landscape",
        Some((1600, 1000)),
        Color::from_rgb8(129, 205, 182),
    )
    .flex(1.);
    let custom = preset("Custom", None, accent()).flex(1.);
    let presets = if app.viewport.compact {
        flex_col((
            flex_row((portrait, square)).gap(10.px()),
            flex_row((landscape, custom)).gap(10.px()),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(10.px())
        .boxed()
    } else {
        flex_row((portrait, square, landscape, custom))
            .gap(12.px())
            .boxed()
    };
    let create = flex_col((
        flex_row((
            label("New canvas").text_size(19.).color(FG),
            FlexSpacer::Flex(1.),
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
        flex_row((projects.flex(1.15), side.flex(1.)))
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
        flex_col((resume_row(app), create, overview))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(if compact { 16.px() } else { 26.px() })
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
        .map(|entry| project_row(entry.location.clone(), hidden))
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
                control("Clear recent", false, |a| {
                    if a.io.pending.is_none() {
                        a.overlay = Overlay::RemoveProject(None);
                    }
                })
            }),
            control(
                if hidden { "Back to recent" } else { "Hidden" },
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

fn project_row(location: Location, hidden: bool) -> impl WidgetView<App> {
    let (name, folder) = match &location {
        Location::Quick => ("Quick draft", "Quick save"),
        Location::Disk(_) => ("PC project", "This PC"),
        Location::Named { name, folder, .. } => (name.as_str(), folder.as_str()),
    };
    let details = flex_col((
        label(short(name, 18)).text_size(14.).color(FG),
        label(short(folder, 18)).text_size(12.).color(MUTED),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Start)
    .gap(3.px());
    let open = location.clone();
    let edit = location.clone();
    let delete = location.clone();
    flex_row((
        button(
            flex_row((
                sized_box(icons::tinted(Icon::Layers, "Project", accent())).dims(20.px()),
                details,
                FlexSpacer::Flex(1.),
            ))
            .gap(12.px()),
            move |a: &mut App| a.open_project(open.clone()),
        )
        .background_color(panel_bg())
        .border_width(0.px())
        .corner_radius(7.px())
        .height(PROJECT_HEIGHT.px())
        .padding(8.px())
        .flex(1.),
        row_button(Icon::MoveProject, "Rename or move project", move |a| {
            a.edit_project(Some(edit.clone()))
        }),
        row_button(
            if hidden { Icon::Visible } else { Icon::Hidden },
            if hidden {
                "Restore to recent work"
            } else {
                "Hide from recent work"
            },
            move |a| a.toggle_hidden(&location),
        ),
        row_button(Icon::Bin, "Delete project", move |a| {
            if a.io.pending.is_none() {
                a.notice.clear();
                a.overlay = Overlay::RemoveProject(Some(delete.clone()));
            }
        }),
    ))
    .gap(0.px())
    .padding(Padding::from_vh(0.px(), 5.px()))
    .background_color(panel_bg())
    .corner_radius(9.px())
}

const PROJECT_HEIGHT: f64 = 52.;

fn row_button(
    glyph: Icon,
    text: &'static str,
    click: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    button(
        sized_box(icons::tinted(glyph, text, MUTED)).dims(18.px()),
        click,
    )
    .background_color(panel_bg())
    .border_width(0.px())
    .corner_radius(7.px())
    .dims((40.px(), PROJECT_HEIGHT.px()))
    .padding(0.px())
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
