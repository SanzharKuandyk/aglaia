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
    document::{Document, Layer, LayerId},
};

#[derive(Clone, Copy)]
pub(in crate::app) struct LayerDrag {
    source: LayerId,
    start: Point,
    delta_rows: isize,
    offset: f64,
    from: usize,
    from_row: usize,
}

/// Document layer indices in top-to-bottom visible dock order, excluding
/// children of collapsed folders.
fn visible_indices(doc: &Document) -> Vec<usize> {
    doc.layers
        .iter()
        .enumerate()
        .rev()
        .filter_map(|(index, layer)| {
            let hidden_child = layer
                .parent
                .and_then(|id| doc.layer(id))
                .is_some_and(Layer::folder_collapsed);
            (!hidden_child).then_some(index)
        })
        .collect()
}

/// The list paints top to bottom. A source moving down would disappear
/// behind the next row during its slide. Paint a read-only copy last.
pub(super) fn foreground(app: &App, stride: f64) -> Option<(usize, f64)> {
    let drag = app.layer_ui.drag?;
    let doc = &app.active_editor().session.document;
    if drag.offset <= 0. || doc.layers.get(drag.from)?.id != drag.source {
        return None;
    }
    let visible = visible_indices(doc);
    let row = visible.iter().position(|&idx| idx == drag.from)?;
    Some((drag.from, row as f64 * stride + drag.offset))
}

pub(super) fn offset(app: &App, index: usize, stride: f64) -> (Offset, bool) {
    let Some(drag) = app.layer_ui.drag else {
        return (Offset::Follow(0.), false);
    };
    if index == drag.from {
        return (Offset::Follow(drag.offset), drag.offset != 0.);
    }
    let doc = &app.active_editor().session.document;
    let visible = visible_indices(doc);
    let Some(row) = visible.iter().position(|&idx| idx == index) else {
        return (Offset::Follow(0.), false);
    };
    // The gap follows the rounded destination row. Only intervening visible rows move.
    let distance = row as isize - drag.from_row as isize;
    let moves =
        distance.signum() == drag.delta_rows.signum() && distance.abs() <= drag.delta_rows.abs();
    let target = if moves {
        -stride * distance.signum() as f64
    } else {
        0.
    };
    (Offset::Ease(target), false)
}

/// Translate a visible row drag into the exact document `move_layer(delta)` step.
fn doc_move_delta(doc: &Document, visible: &[usize], from_row: usize, delta_rows: isize) -> isize {
    if delta_rows == 0 {
        return 0;
    }
    let dest_row = (from_row as isize + delta_rows).clamp(0, visible.len() as isize - 1) as usize;
    let from = visible[from_row];
    let dest = visible[dest_row];
    let moving_folder = doc.layers[from].is_folder();
    if moving_folder {
        // Count distinct top-level blocks crossed between `from_row` and `dest_row`.
        let block_key = |doc_idx: usize| -> LayerId {
            let layer = &doc.layers[doc_idx];
            layer.parent.unwrap_or(layer.id)
        };
        let own_key = doc.layers[from].id;
        let range = if delta_rows < 0 {
            dest_row..from_row
        } else {
            (from_row + 1)..(dest_row + 1)
        };
        let mut units = 0isize;
        let mut last_key = Some(own_key);
        for r in range {
            let k = block_key(visible[r]);
            if Some(k) != last_key {
                units += 1;
                last_key = Some(k);
            }
        }
        return if delta_rows < 0 { units } else { -units };
    }
    if delta_rows < 0 {
        // Dragging up in the dock moves toward higher document indices.
        dest as isize - from as isize
    } else {
        // Dragging down past a collapsed folder must land below its entire block.
        let target = if doc.layers[dest].is_folder() && doc.layers[dest].folder_collapsed() {
            doc.folder_block(dest).start
        } else {
            dest
        };
        target as isize - from as isize
    }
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
                let doc = &app.active_editor().session.document;
                let Some(from) = doc.layers.iter().position(|l| l.id == id) else {
                    return;
                };
                let visible = visible_indices(doc);
                let Some(from_row) = visible.iter().position(|&idx| idx == from) else {
                    return;
                };
                app.layer_ui.drag = Some(LayerDrag {
                    from,
                    from_row,
                    offset: 0.,
                    source: id,
                    start: point,
                    delta_rows: 0,
                });
            }
            PointerAreaAction::Moved { point, .. } | PointerAreaAction::Released { point, .. } => {
                let Some(mut drag) = app.layer_ui.drag.filter(|drag| drag.source == id) else {
                    return;
                };
                let (visible, valid) = {
                    let doc = &app.active_editor().session.document;
                    let valid = doc
                        .layers
                        .get(drag.from)
                        .is_some_and(|layer| layer.id == id);
                    (visible_indices(doc), valid)
                };
                let Some(from_row) = visible.iter().position(|&idx| idx == drag.from) else {
                    app.layer_ui.drag = None;
                    return;
                };
                if !valid {
                    app.layer_ui.drag = None;
                    return;
                }
                drag.from_row = from_row;
                const DRAG_THRESHOLD: f64 = 3.;
                let offset = point.y - drag.start.y;
                let min = -(from_row as f64) * stride;
                let max = (visible.len() - 1 - from_row) as f64 * stride;
                drag.offset = if offset.abs() < DRAG_THRESHOLD {
                    0.
                } else {
                    offset.clamp(min, max)
                };
                drag.delta_rows = (drag.offset / stride).round() as isize;
                if matches!(event, PointerAreaAction::Released { .. }) {
                    app.layer_ui.drag = None;
                    let doc_delta = doc_move_delta(
                        &app.active_editor().session.document,
                        &visible,
                        from_row,
                        drag.delta_rows,
                    );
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
                        app.drawing_editor().session.move_layer(doc_delta);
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
