//! Both the dock and the layout editor's compact list edit the same draft.
//! Keep hit testing in logical units so high-DPI scaling and automatic panel
//! heights have no effect on the saved order.

use xilem::{
    Color, WidgetView,
    masonry::{
        core::CursorIcon,
        layout::{AsUnit, Dim, UnitPoint},
        properties::Padding,
    },
    style::Style,
    view::{ZStackExt, button, label, resize_observer, sized_box, zstack},
};

use crate::app::{
    layouts::Panel,
    widgets::{
        PointerAreaAction, PointerAreaView,
        slide::{Offset, Slide},
    },
};

use super::{App, BASE, accent};

pub(super) fn pointer(
    app: &mut App,
    panel: Panel,
    heights: [f64; 3],
    gap: f64,
    event: PointerAreaAction,
) {
    app.edit_layout(|draft| match event {
        PointerAreaAction::Pressed { .. } => {
            draft.selected = panel;
            draft.drop_target = None;
        }
        PointerAreaAction::Moved { point, .. } | PointerAreaAction::Released { point, .. }
            if draft.selected == panel =>
        {
            // Local y can leave the captured widget. Convert it to the dock
            // position using the measured heights, including a flexible Layers panel.
            let order = draft.spec.order;
            let stride = |p: Panel| heights[p as usize] + gap;
            let before = order[..draft.position()]
                .iter()
                .map(|&p| stride(p))
                .sum::<f64>();
            let mut y = before + point.y + gap * 0.5;
            let target = order
                .iter()
                .position(|&p| {
                    y -= stride(p);
                    y < 0.
                })
                .unwrap_or(order.len() - 1);
            if matches!(event, PointerAreaAction::Released { .. }) {
                draft.move_to(target);
                draft.drop_target = None;
            } else {
                draft.drop_target = Some(order[target]);
            }
        }
        PointerAreaAction::Cancelled => draft.drop_target = None,
        _ => {}
    });
}

pub(super) fn preview(
    view: impl WidgetView<App>,
    panel: Panel,
    selection: Option<Panel>,
    drop_target: Option<Panel>,
    gap: f64,
) -> impl WidgetView<App> {
    let target = selection.map(|selected| {
        let (outline, tint) = if drop_target == Some(panel) && panel != selected {
            (accent(), accent().with_alpha(0.36))
        } else if panel == selected {
            (
                Color::from_rgb8(250, 182, 80),
                Color::from_rgba8(250, 182, 80, 33),
            )
        } else {
            (accent(), accent().with_alpha(0.1))
        };
        let surface = button(
            zstack((Slide(
                sized_box(label(panel.label()).text_size(11.).color(outline))
                    .background_color(BASE)
                    .padding(Padding::from_vh(2.px(), 5.px()))
                    .corner_radius(4.px()),
                Offset::Ease(if drop_target == Some(panel) { -6. } else { 0. }),
            )
            .alignment(UnitPoint::BOTTOM_RIGHT),))
            .dims(Dim::Stretch),
            move |a: &mut App| a.select_panel(panel),
        )
        .dims(Dim::Stretch)
        .padding(4.px())
        .background_color(tint)
        .border(outline, 1.px())
        .corner_radius(6.px());
        resize_observer(
            move |a: &mut App, size| a.viewport.panel_heights[panel as usize] = size.height,
            zstack((
                surface,
                PointerAreaView::new(move |a: &mut App, event| {
                    pointer(a, panel, a.viewport.panel_heights, gap, event)
                })
                .with_icon(CursorIcon::Grab),
            )),
        )
    });
    zstack((sized_box(view).dims(Dim::Stretch), target))
}
