//! Main drawing workspace: tool rail, top contextual strip, canvas stack,
//! floating panels, inspector dock and status footer.

use crate::app::reference;

use super::*;

mod blend;
mod color_sheet;
mod context;
pub(super) mod dock;
mod finish;
mod footer;
mod mode_bar;
mod quick_actions;

pub(super) use footer::footer;

const RAIL_WIDTH: f64 = 42.;
const SLIDER_HEIGHT: f64 = 28.;
const TOOL_BUTTON_PX: f64 = 32.;
const TOOL_ICON_PX: f64 = 18.;
const SWATCH_CHIP_PX: f64 = 20.;

pub(super) fn content(app: &App) -> impl WidgetView<App> + use<> {
    let epoch = app.chrome_epoch();
    let layout = app.layout_spec();
    let dock_width = f64::from(layout.width);
    let visible = app.viewport.show_inspector && !app.viewport.focus_mode;
    let docked = visible && !app.viewport.compact;
    let reference = (app.reference.visible
        && !app.viewport.focus_mode
        && app.reference.image.is_some())
    .then(|| {
        let (size, at) = reference::bounds(app);
        sized_box(chrome_memo(epoch, reference::card))
            .dims((size.width.px(), size.height.px()))
            .padding(8.px())
            .alignment(at)
    });
    let brushes =
        (app.layer_ui.brushes_open && !app.viewport.focus_mode && !locked(app)).then(|| {
            sized_box(studio::grid(app))
                .dims((Dim::MaxContent, Dim::MaxContent))
                .padding(8.px())
                .alignment(if layout.left {
                    UnitPoint::TOP_RIGHT
                } else {
                    UnitPoint::TOP_LEFT
                })
        });
    let rendering = (visible && app.layer_ui.blend_open && !locked(app)).then(|| {
        sized_box(blend::menu(app))
            .dims((Dim::MaxContent, Dim::MaxContent))
            .padding(8.px())
            .alignment(if layout.left {
                UnitPoint::BOTTOM_LEFT
            } else {
                UnitPoint::BOTTOM_RIGHT
            })
    });
    let finishing = (!app.viewport.focus_mode && !locked(app))
        .then(|| finish::panel(app))
        .flatten()
        .map(|panel| {
            sized_box(panel)
                .dims((Dim::MaxContent, Dim::MaxContent))
                .padding(8.px())
                .alignment(if layout.left {
                    UnitPoint::TOP_LEFT
                } else {
                    UnitPoint::TOP_RIGHT
                })
        });
    let mode_bar = mode_bar::bar(app).map(|(card, align)| card.alignment(align));
    let color_sheet = color_sheet::drawer(app).map(|(panel, align)| panel.alignment(align));
    let quick_actions = quick_actions::menu(app).map(|(card, offset)| {
        transformed(card)
            .translate(offset)
            .alignment(UnitPoint::TOP_LEFT)
    });
    let center = flex_col((
        (!app.viewport.focus_mode).then(|| chrome_memo(epoch, context::bar)),
        (!app.viewport.focus_mode).then(|| {
            sized_box(label(""))
                .height(1.px())
                .background_color(hairline())
        }),
        zstack((
            CanvasView::content(
                &app.editor,
                app.pen.settings.touch,
                app.display.current,
                Some(app.io.generation),
                app.layer_ui.blend_preview,
                app.layer_ui.value_check,
                app.brushes.size_preview,
                0,
            ),
            reference,
            brushes,
            rendering,
            finishing,
            color_sheet,
            quick_actions,
            mode_bar,
        ))
        .flex(1.),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(0.px());
    let rail_edge = || {
        sized_box(label(""))
            .width(1.px())
            .background_color(hairline())
    };
    let area = flex_row((
        (!app.viewport.focus_mode && !layout.left).then(|| chrome_memo(epoch, tools)),
        (!app.viewport.focus_mode && !layout.left).then(rail_edge),
        (docked && layout.left).then(|| FlexSpacer::Fixed(dock_width.px())),
        center.flex(1.),
        (docked && !layout.left).then(|| FlexSpacer::Fixed(dock_width.px())),
        (!app.viewport.focus_mode && layout.left).then(rail_edge),
        (!app.viewport.focus_mode && layout.left).then(|| chrome_memo(epoch, tools)),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(0.px());
    let dock = visible.then(|| {
        sized_box(chrome_memo((epoch, dock_width.to_bits()), move |app| {
            dock::inspector(app, dock_width)
        }))
        .width(dock_width.px())
        .alignment(if layout.left {
            UnitPoint::TOP_LEFT
        } else {
            UnitPoint::TOP_RIGHT
        })
    });
    zstack((area, dock))
}

fn divider() -> impl WidgetView<App> {
    sized_box(label(""))
        .height(1.px())
        .background_color(hairline())
}

fn tools(app: &App) -> impl WidgetView<App> + use<> {
    let key = |cmd: Command| app.shortcuts.map.binding(cmd).chord.clone();
    let tool = |cmd: Command, tool, glyph, desc: &'static str| {
        let on = app.editor.tool() == tool
            || (tool == Tool::Line && matches!(app.editor.tool(), Tool::Rectangle | Tool::Ellipse));
        let chord = key(cmd);
        let detail = if chord.is_empty() {
            desc.to_owned()
        } else {
            format!("{chord} · {desc}")
        };
        hinted(
            button(
                sized_box(icons::symbol(glyph, cmd.tool_label(), on)).dims(TOOL_ICON_PX.px()),
                move |a: &mut App| a.dispatch(cmd),
            )
            .dims(TOOL_BUTTON_PX.px())
            .padding(7.px())
            .background_color(if on { selected_bg() } else { panel_bg() })
            .border_width(0.px())
            .corner_radius(6.px()),
            cmd.tool_label(),
            detail,
        )
    };
    let swatch = |[r, g, b, _]: [u8; 4], at| {
        sized_box(label(" "))
            .dims(SWATCH_CHIP_PX.px())
            .background_color(Color::from_rgb8(r, g, b))
            .border(BASE, 1.px())
            .corner_radius(5.px())
            .alignment(at)
    };
    let ink = hinted(
        button(
            sized_box(zstack((
                swatch(app.color.secondary, UnitPoint::BOTTOM_RIGHT),
                swatch(app.editor.session.brush.ink, UnitPoint::TOP_LEFT),
            )))
            .dims(TOOL_BUTTON_PX.px()),
            |a: &mut App| a.dispatch(Colors),
        )
        .padding(0.px())
        .border_width(0.px())
        .background_color(panel_bg()),
        "Color mixer",
        format!("{} · Pick shades and light variants", key(Colors)),
    );
    flex_col((
        vec![
            tool(Brush, Tool::Brush, Icon::Brush, "Paint with active brush"),
            tool(
                Eraser,
                Tool::Eraser,
                Icon::Eraser,
                "Erase pixels or vector paths",
            ),
        ],
        divider(),
        vec![
            tool(Line, Tool::Line, Icon::Line, "Straight lines and shapes"),
            tool(Fill, Tool::Fill, Icon::Fill, "Fill enclosed region"),
            tool(
                Picker,
                Tool::Picker,
                Icon::Picker,
                "Sample color from canvas",
            ),
            tool(Select, Tool::Select, Icon::Select, "Rectangular selection"),
            tool(Lasso, Tool::Lasso, Icon::Lasso, "Freehand selection"),
            tool(
                Object,
                Tool::Object,
                Icon::Object,
                "Move or transform layer, image & paths",
            ),
        ],
        hinted(
            button(
                sized_box(icons::symbol(
                    Icon::Liquify,
                    Liquify.tool_label(),
                    app.editor.session.liquify_draft().is_some(),
                ))
                .dims(TOOL_ICON_PX.px()),
                |a: &mut App| a.dispatch(Liquify),
            )
            .dims(TOOL_BUTTON_PX.px())
            .padding(7.px())
            .background_color(if app.editor.session.liquify_draft().is_some() {
                selected_bg()
            } else {
                panel_bg()
            })
            .border_width(0.px())
            .corner_radius(6.px()),
            Liquify.tool_label(),
            {
                let chord = key(Liquify);
                if chord.is_empty() {
                    "Push, pinch, expand or twirl across one or all layers".to_owned()
                } else {
                    format!("{chord} · Push, pinch, expand or twirl across one or all layers")
                }
            },
        ),
        divider(),
        tool(Hand, Tool::Hand, Icon::Hand, "Pan across the canvas"),
        tool(Rotate, Tool::Rotate, Icon::Rotate, "Rotate canvas view"),
        divider(),
        hinted(
            icon(
                Icon::Grid,
                "Brush library",
                app.layer_ui.brushes_open,
                |a| a.dispatch(Brushes),
            ),
            "Brush library",
            format!("{} · Browse and switch brushes", key(Brushes)),
        ),
        ink,
        hinted(
            icon(Icon::Swap, "Swap colors", false, |a| a.dispatch(Swap)),
            "Swap colors",
            format!("{} · Switch primary and secondary ink", key(Swap)),
        ),
        FlexSpacer::Flex(1.),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(if app.viewport.short { 1.px() } else { 4.px() })
    .padding(Padding::from_vh(5.px(), 4.5.px()))
    .width((RAIL_WIDTH - 1.).px())
    .background_color(panel_bg())
}

fn locked(app: &App) -> bool {
    !matches!(app.overlay, Overlay::None) || app.document_pending() || app.editor.busy()
}
