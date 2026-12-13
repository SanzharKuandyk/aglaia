use xilem::view::canvas;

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
                label("+").text_size(20.).color(MUTED),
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
    .background_color(RAISED)
    .corner_radius(12.px())
    .border_width(0.px())
}

pub(super) fn content(app: &App) -> impl WidgetView<App> + use<> {
    let doc = &app.editor.session.document;
    let compact = app.compact || app.short;
    let reveal = app.home_preview && !app.is_private();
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
        reveal.then(|| sized_box(preview).dims((72.px(), 88.px()))),
        flex_col((
            label(
                (if reveal {
                    doc.name.as_str()
                } else {
                    "Current canvas"
                })
                .chars()
                .take(if compact && reveal { 11 } else { 30 })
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
        (!app.is_private()).then(|| {
            control(if reveal { "Hide" } else { "Reveal" }, false, |a| {
                a.home_preview = !a.home_preview
            })
        }),
        control(
            if compact { "Resume" } else { "Back to canvas" },
            true,
            |app| app.dispatch(Canvas),
        ),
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
    let start = flex_col((
        label("In progress").text_size(20.).color(FG),
        current,
        flex_row((
            label("New canvas").text_size(20.).color(FG),
            FlexSpacer::Flex(1.),
            control("Templates", false, |a| {
                a.dispatch(Library);
                a.library.template = true;
            }),
            control("Quick open", false, |app| app.dispatch(Open)),
        )),
        presets,
        activity::content(app),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(if app.short { 8.px() } else { 16.px() });
    zstack(sized_box(start).dims((
        if app.compact { 460.px() } else { 792.px() },
        if app.short { 508.px() } else { 624.px() },
    )))
}
