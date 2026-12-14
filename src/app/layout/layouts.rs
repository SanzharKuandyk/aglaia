//! Edit a draft alongside an inert view of the artwork. The live dock is the
//! preview, so moving a section uses exactly the same geometry as drawing.
use xilem::{
    masonry::{core::CursorIcon, layout::Dim},
    view::{canvas, text_input},
};

use crate::{
    app::{
        layouts::{LayoutDraft, LayoutSpec, Panel},
        widgets::PointerAreaView,
    },
    config::DOCK_WIDTH,
};

use super::{workspace::dock, *};

const AMBER: Color = Color::from_rgb8(255, 204, 115);

pub(super) fn mode(app: &App, draft: &LayoutDraft) -> impl WidgetView<App> + use<> {
    let spec = draft.spec;
    let dock =
        || sized_box(dock::inspector(app, f64::from(spec.width))).width(f64::from(spec.width).px());
    let backdrop = canvas(|a: &mut App, ctx, scene, size| {
        let editor = &mut a.editor;
        editor
            .canvas
            .preview(scene, size, &editor.session.document, ctx.scale_factor());
        Painter::new(scene).fill_rect(size.to_rect(), Color::from_rgba8(12, 56, 48, 148));
    })
    .alt_text("Artwork preview");
    let preview = zstack((backdrop, controls(app, draft)));
    let content = flex_row((
        spec.left.then(dock),
        preview.flex(1.),
        (!spec.left).then(dock),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(0.px());
    let top = flex_row((
        label("Edit layout").text_size(14.).color(accent()),
        (!app.viewport.narrow).then(|| {
            label("Drag panels to swap them or select one to resize")
                .text_size(12.)
                .color(FG)
        }),
        FlexSpacer::Flex(1.),
        control("Cancel", false, cancel),
        action(
            if draft.deleting {
                "Delete layout"
            } else if draft.name.trim().is_empty()
                || (draft.index > 0 && draft.name.trim() == app.layouts.name(draft.index))
            {
                "Apply"
            } else {
                "Save & apply"
            },
            if draft.deleting { AMBER } else { accent() },
            true,
            false,
            App::apply_layout,
        ),
    ))
    .gap(10.px())
    .padding(Padding::from_vh(4.px(), 10.px()))
    .background_color(panel_bg());
    let foot = flex_row((
        label("Layout preview").text_size(12.).color(accent()),
        FlexSpacer::Flex(1.),
        label("Esc   Cancel").text_size(12.).color(MUTED),
    ))
    .padding(Padding::from_vh(5.px(), 10.px()))
    .background_color(panel_bg());
    flex_col((top, content.flex(1.), foot))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(0.px())
}

fn controls(app: &App, draft: &LayoutDraft) -> impl WidgetView<App> + use<> {
    let index = draft.index;
    let count = app.layouts.len();
    let width = draft.spec.width;
    let left = draft.spec.left;
    let preset = flex_row((
        action("Prev", RAISED, false, count == 1, move |a| {
            a.preview_layout((index + count - 1) % count)
        }),
        label(format!("{} / {count}", index + 1))
            .text_size(12.)
            .color(MUTED),
        action("Next", RAISED, false, count == 1, move |a| {
            a.preview_layout((index + 1) % count)
        }),
        FlexSpacer::Flex(1.),
        control("Reset", false, |a| a.preview_layout(0)),
    ))
    .gap(6.px());
    let title = flex_row((
        label(app.layouts.name(index).to_owned())
            .text_size(15.)
            .color(FG)
            .flex(1.),
        (index > 0).then(|| {
            control(if draft.deleting { "Keep" } else { "Delete" }, false, {
                let deleting = draft.deleting;
                move |a| a.edit_layout(|d| d.deleting = !deleting)
            })
        }),
    ))
    .gap(6.px());
    let side = flex_row((
        label("Dock").text_size(12.).color(MUTED),
        FlexSpacer::Flex(1.),
        control("Left", left, |a| a.edit_layout(|d| d.spec.left = true)),
        control("Right", !left, |a| a.edit_layout(|d| d.spec.left = false)),
    ))
    .gap(6.px());
    let range = u32::from(*DOCK_WIDTH.start())..=u32::from(*DOCK_WIDTH.end());
    let size = scrub("Width", u32::from(width), range, " px", |a, n| {
        a.edit_layout(|d| d.spec.width = n as u16)
    });
    let hint = if !draft.error.is_empty() {
        draft.error
    } else if draft.deleting {
        "Delete this layout and use Default?"
    } else if index == 0 {
        "Name your layout to save it"
    } else {
        "Use a new name to save a copy"
    };
    let panel = flex_col((
        title,
        preset,
        label(hint)
            .text_size(12.)
            .color(if draft.error.is_empty() && !draft.deleting {
                MUTED
            } else {
                AMBER
            }),
        text_input(draft.name.clone(), |a: &mut App, value| {
            a.edit_layout(|d| d.name = value)
        }),
        side,
        size,
        sized_box(label("")).height(1.px()).background_color(RAISED),
        sections(draft),
        panel_size(draft),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(9.px());
    sized_box(panel)
        .dims((266.px(), Dim::MaxContent))
        .padding(14.px())
        .background_color(panel_bg())
        .border(Color::from_rgb8(60, 102, 88), 1.px())
        .corner_radius(12.px())
}

fn sections(draft: &LayoutDraft) -> impl WidgetView<App> + use<> {
    const ROW: f64 = 32.;
    const GAP: f64 = 4.;
    let rows = draft
        .spec
        .order
        .into_iter()
        .enumerate()
        .map(|(index, panel)| {
            let selected = draft.selected == panel;
            let target = draft.drop_target == Some(panel);
            let move_to = move |a: &mut App, to| {
                a.edit_layout(|d| {
                    d.selected = panel;
                    d.move_to(to);
                });
            };
            flex_row((
                zstack((
                    button(
                        label(panel.label())
                            .text_size(12.5)
                            .color(if selected || target { BASE } else { FG }),
                        move |a: &mut App| a.select_panel(panel),
                    )
                    .background_color(if selected {
                        AMBER
                    } else if target {
                        accent()
                    } else {
                        selected_bg()
                    })
                    .dims(Dim::Stretch)
                    .border_width(0.px())
                    .corner_radius(7.px()),
                    PointerAreaView::new(move |a: &mut App, event| {
                        panel_drag::pointer(a, panel, [ROW; 3], GAP, event)
                    })
                    .with_icon(CursorIcon::Grab),
                ))
                .height(ROW.px())
                .flex(1.),
                action("Up", RAISED, false, index == 0, move |a| {
                    move_to(a, index.saturating_sub(1))
                }),
                action(
                    "Down",
                    RAISED,
                    false,
                    index + 1 == Panel::ALL.len(),
                    move |a| move_to(a, index + 1),
                ),
            ))
            .gap(5.px())
        })
        .collect::<Vec<_>>();
    flex_col(rows)
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(GAP.px())
}

fn panel_size(draft: &LayoutDraft) -> Box<AnyWidgetView<App>> {
    let spec = draft.spec;
    let panel = draft.selected;
    let (value, min, max, step, unit) = match panel {
        Panel::Color => (
            spec.wheel_px,
            *LayoutSpec::WHEEL.start(),
            *LayoutSpec::WHEEL.end(),
            4,
            " px",
        ),
        Panel::Brushes => (
            u16::from(spec.brush_rows),
            u16::from(*LayoutSpec::ROWS.start()),
            u16::from(*LayoutSpec::ROWS.end()),
            1,
            " rows",
        ),
        Panel::Layers => (
            u16::from(spec.layer_rows),
            u16::from(*LayoutSpec::LAYER_ROWS.start()),
            u16::from(*LayoutSpec::LAYER_ROWS.end()),
            1,
            " rows",
        ),
    };
    let set = move |a: &mut App, n: u16| {
        a.edit_layout(|d| match panel {
            Panel::Color => d.spec.wheel_px = n,
            Panel::Brushes => d.spec.brush_rows = n as u8,
            Panel::Layers => d.spec.layer_rows = n as u8,
        })
    };
    flex_row((
        scrub(
            panel.label(),
            u32::from(value.max(min)),
            u32::from(min)..=u32::from(max),
            unit,
            move |a, n| set(a, n as u16),
        )
        .automatic(value == 0)
        .step(step)
        .flex(1.),
        control("Auto", value == 0, move |a| set(a, 0)),
    ))
    .gap(6.px())
    .boxed()
}
