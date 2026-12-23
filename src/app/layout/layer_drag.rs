//! Dragging selects a destination only. Mutating the stack during movement
//! would repaint the artwork and disconnect the row holding pointer capture.

use std::time::Instant;

use xilem::{WidgetView, kurbo::Point, masonry::core::CursorIcon};

use crate::{
    app::{
        App, Overlay,
        layout::DOUBLE_TAP_WINDOW,
        widgets::{PointerAreaAction, PointerAreaView, slide::Offset},
    },
    config::Command,
    document::LayerId,
};

#[derive(Clone, Copy)]
pub(in crate::app) struct LayerDrag {
    source: LayerId,
    start: Point,
    delta: isize,
    offset: f64,
    from: usize,
}

/// The list paints top to bottom. A source moving down would disappear
/// behind the next row during its slide. Paint a read-only copy last.
pub(super) fn foreground(app: &App, stride: f64) -> Option<(usize, f64)> {
    let drag = app.layer_ui.drag?;
    let layers = &app.active_editor().session.document.layers;
    if drag.offset <= 0. || layers.get(drag.from)?.id != drag.source {
        return None;
    }
    let row = layers.len() - 1 - drag.from;
    Some((drag.from, row as f64 * stride + drag.offset))
}

pub(super) fn offset(app: &App, index: usize, stride: f64) -> (Offset, bool) {
    let Some(drag) = app.layer_ui.drag else {
        return (Offset::Follow(0.), false);
    };
    if index == drag.from {
        return (Offset::Follow(drag.offset), drag.offset != 0.);
    }
    // The gap follows the rounded destination. Only intervening rows move.
    let distance = index as isize - drag.from as isize;
    let moves = distance.signum() == drag.delta.signum() && distance.abs() <= drag.delta.abs();
    let target = if moves {
        stride * distance.signum() as f64
    } else {
        0.
    };
    (Offset::Ease(target), false)
}

pub(super) fn handle(id: LayerId, stride: f64) -> impl WidgetView<App> {
    PointerAreaView::new(move |app: &mut App, event| {
        if !matches!(app.overlay, Overlay::None)
            || app.document_pending()
            || app.active_editor().busy()
        {
            app.layer_ui.drag = None;
            return;
        }
        match event {
            PointerAreaAction::Pressed { point, .. } => {
                app.layer_ui.close_blend();
                let Some(from) = app
                    .active_editor()
                    .session
                    .document
                    .layers
                    .iter()
                    .position(|l| l.id == id)
                else {
                    return;
                };
                app.layer_ui.drag = Some(LayerDrag {
                    from,
                    offset: 0.,
                    source: id,
                    start: point,
                    delta: 0,
                });
            }
            PointerAreaAction::Moved { point, .. } | PointerAreaAction::Released { point, .. } => {
                let Some(mut drag) = app.layer_ui.drag.filter(|drag| drag.source == id) else {
                    return;
                };
                let (len, valid) = {
                    let layers = &app.active_editor().session.document.layers;
                    (
                        layers.len(),
                        layers.get(drag.from).is_some_and(|layer| layer.id == id),
                    )
                };
                let from = drag.from;
                if !valid {
                    app.layer_ui.drag = None;
                    return;
                }
                // The inspector lists the highest document index first.
                const DRAG_THRESHOLD: f64 = 3.;
                let offset = point.y - drag.start.y;
                let min = -((len - 1 - from) as f64) * stride;
                let max = from as f64 * stride;
                drag.offset = if offset.abs() < DRAG_THRESHOLD {
                    0.
                } else {
                    offset.clamp(min, max)
                };
                drag.delta = (-drag.offset / stride).round() as isize;
                if matches!(event, PointerAreaAction::Released { .. }) {
                    app.layer_ui.drag = None;
                    app.drawing_editor().session.select(id);
                    if drag.offset == 0. {
                        let now = Instant::now();
                        let double_tap = app.layer_ui.last_click.is_some_and(|(prev, at)| {
                            prev == id && now.duration_since(at) <= DOUBLE_TAP_WINDOW
                        });
                        if double_tap {
                            app.layer_ui.last_click = None;
                            app.dispatch(Command::Rename);
                        } else {
                            app.layer_ui.last_click = Some((id, now));
                        }
                    } else {
                        app.layer_ui.last_click = None;
                        app.drawing_editor().session.move_layer(drag.delta);
                    }
                } else {
                    app.layer_ui.drag = Some(drag);
                }
            }
            PointerAreaAction::Cancelled => app.layer_ui.drag = None,
            _ => {}
        }
    })
    .window_drag(CursorIcon::Grab)
}
