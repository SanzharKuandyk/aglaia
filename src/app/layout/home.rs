use std::collections::BTreeSet;

use xilem::view::canvas;

use crate::workspace::Location;

use super::*;

fn preset(
    name: &'static str,
    dimensions: Option<(u32, u32)>,
    compact: bool,
) -> impl WidgetView<App> {
    let size = match dimensions {
        None => "Choose a size".to_owned(),
        Some((width, height)) => format!("{width} × {height} px"),
    };
    let outline = canvas(move |_: &mut App, _, scene, size| {
        use xilem::{
            kurbo::{Rect, Stroke},
            masonry::imaging::Painter,
        };
        let ratio = dimensions.map_or(1.2, |(w, h)| w as f64 / h as f64);
        let h = (size.width / ratio).min(size.height) - 4.;
        let y = (size.height - h) / 2.;
        let rect = Rect::new(2., y, 2. + h * ratio, y + h).to_rounded_rect(3.);
        let stroke = Stroke::new(1.5);
        Painter::new(scene).stroke(rect, &stroke, MUTED).draw();
    })
    .alt_text(name);
    let child = flex_col((
        (!compact).then(|| {
            flex_row((
                sized_box(outline).dims((56.px(), 40.px())),
                FlexSpacer::Flex(1.),
                label("+").text_size(20.).color(accent()),
            ))
        }),
        label(name).text_size(15.).color(FG),
        label(size).text_size(12.).color(MUTED),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(8.px());
    button(child, move |app: &mut App| match dimensions {
        Some((width, height)) => app.request(Intent::Preset(width, height)),
        None => app.dispatch(New),
    })
    .padding(14.px())
    .background_color(panel_bg())
    .corner_radius(12.px())
    .border_width(0.px())
}

pub(super) fn content(app: &App) -> impl WidgetView<App> + use<> {
    let doc = &app.editor.session.document;
    let compact = app.compact || app.short;
    let hidden = app
        .collection
        .catalog
        .entries
        .iter()
        .any(|e| e.hidden && app.target.as_ref() == Some(&e.location));
    let reveal = app.home_preview && !app.is_private() && !hidden;
    let preview = canvas(|app: &mut App, ctx, scene, size| {
        let editor = &mut app.editor;
        editor
            .canvas
            .preview(scene, size, &editor.session.document, ctx.scale_factor());
    })
    .alt_text("Current drawing");
    let layers = doc.layers.len();
    let details = format!(
        "{} × {} px   ·   {} layer{}",
        doc.width,
        doc.height,
        layers,
        if layers == 1 { "" } else { "s" }
    );
    let current = flex_row((
        (reveal && !compact).then(|| sized_box(preview).dims((72.px(), 88.px()))),
        flex_col((
            label(
                (if reveal {
                    doc.name.as_str()
                } else {
                    "Current canvas"
                })
                .chars()
                .take(if compact && reveal { 10 } else { 20 })
                .collect::<String>(),
            )
            .text_size(18.)
            .color(FG),
            label(if reveal {
                details
            } else {
                "Preview hidden".into()
            })
            .text_size(13.)
            .color(MUTED),
            label(save_state(app)).text_size(12.).color(MUTED),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Start)
        .gap(6.px()),
        FlexSpacer::Flex(1.),
        (!app.is_private() && !hidden).then(|| {
            control(if reveal { "Hide" } else { "Reveal" }, false, |a| {
                a.home_preview = !a.home_preview
            })
        }),
        control("Canvas", true, |app| app.dispatch(Canvas)),
    ))
    .gap(14.px())
    .padding(16.px())
    .background_color(panel_bg())
    .corner_radius(14.px());
    let portrait = preset("Portrait", Some((1600, 2000)), compact).flex(1.);
    let square = preset("Square", Some((1600, 1600)), compact).flex(1.);
    let landscape = preset("Landscape", Some((1600, 1000)), compact).flex(1.);
    let custom = preset("Custom", None, compact).flex(1.);
    let presets = if compact {
        flex_col((
            flex_row((portrait, square)).gap(10.px()),
            flex_row((landscape, custom)).gap(10.px()),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(10.px())
        .boxed()
    } else {
        flex_row((portrait, square, landscape, custom))
            .gap(14.px())
            .boxed()
    };
    let create = flex_col((
        flex_row((
            label("New canvas").text_size(19.).color(FG),
            FlexSpacer::Flex(1.),
            control("Templates", false, |a| {
                a.dispatch(Library);
                a.library.template = true;
                a.library.name.clear();
            }),
            control("Open files", true, |a| a.dispatch(Library)),
        ))
        .gap(8.px()),
        presets,
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(14.px());

    let side = flex_col((
        (app.dirty() || app.target.is_some()).then_some(current),
        activity::content(app),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(16.px());
    let projects = projects(app);
    let overview = if app.roomy {
        flex_row((projects.flex(1.), side.flex(1.)))
            .cross_axis_alignment(CrossAxisAlignment::Start)
            .gap(20.px())
            .boxed()
    } else {
        flex_col((projects, side))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(18.px())
            .boxed()
    };
    portal(
        flex_col((create, overview))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(24.px())
            .padding(if compact { 16.px() } else { 32.px() }),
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
            Location::Quick => None,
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
            control(
                if hidden { "Back to recent" } else { "Hidden" },
                hidden,
                move |a| {
                    a.collection.reset_view();
                    a.collection.hidden = !hidden;
                },
            ),
        )),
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
    .padding(16.px())
    .background_color(panel_bg())
    .corner_radius(14.px())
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
        Location::Named { name, folder, .. } => (name.as_str(), folder.as_str()),
    };
    let details = flex_col((
        label(short(name, 26)).text_size(14.).color(FG),
        label(short(folder, 26)).text_size(12.).color(MUTED),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Start)
    .gap(3.px());
    let open = location.clone();
    let edit = location.clone();
    flex_row((
        button(
            flex_row((details, FlexSpacer::Flex(1.))),
            move |a: &mut App| a.open_project(open.clone()),
        )
        .background_color(RAISED)
        .border_width(0.px())
        .corner_radius(7.px())
        .padding(10.px())
        .flex(1.),
        control("Move", false, move |a| a.edit_project(Some(edit.clone()))),
        control(if hidden { "Restore" } else { "Hide" }, false, move |a| {
            a.toggle_hidden(&location)
        }),
    ))
    .gap(6.px())
}
