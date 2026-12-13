//! Dragging selects a destination only. Mutating the stack during movement
//! would repaint the artwork and disconnect the row holding pointer capture.

use xilem::{WidgetView, kurbo::Point, masonry::core::CursorIcon};

use crate::{
    app::{
        App, Overlay,
        widgets::{PointerAreaAction, PointerAreaView},
    },
    document::LayerId,
};

#[derive(Clone, Copy)]
pub(in crate::app) struct LayerDrag {
    source: LayerId,
    start: Point,
    delta: isize,
}

pub(super) fn destination(app: &App) -> Option<(LayerId, bool)> {
    let drag = app.layer_drag?;
    if drag.delta == 0 {
        return None;
    }
    let layers = &app.editor.session.document.layers;
    let from = layers.iter().position(|layer| layer.id == drag.source)?;
    let to = from.checked_add_signed(drag.delta)?;
    Some((layers.get(to)?.id, drag.delta > 0))
}

pub(super) fn handle(id: LayerId, stride: f64) -> impl WidgetView<App> {
    PointerAreaView::new(move |app: &mut App, event| {
        if !matches!(app.overlay, Overlay::None) || app.document_pending() || app.editor.busy() {
            app.layer_drag = None;
            return;
        }
        match event {
            PointerAreaAction::Pressed { point, .. } => {
                app.layer_drag = Some(LayerDrag {
                    source: id,
                    start: point,
                    delta: 0,
                });
            }
            PointerAreaAction::Moved { point, .. } | PointerAreaAction::Released { point, .. } => {
                let Some(mut drag) = app.layer_drag.filter(|drag| drag.source == id) else {
                    return;
                };
                let session = &mut app.editor.session;
                let layers = &session.document.layers;
                let Some(from) = layers.iter().position(|layer| layer.id == id) else {
                    app.layer_drag = None;
                    return;
                };
                // The inspector lists the highest document index first.
                let rows = ((drag.start.y - point.y) / stride).round() as isize;
                drag.delta = rows.clamp(-(from as isize), (layers.len() - 1 - from) as isize);
                if matches!(event, PointerAreaAction::Released { .. }) {
                    app.layer_drag = None;
                    session.select(id);
                    session.move_layer(drag.delta);
                } else {
                    app.layer_drag = Some(drag);
                }
            }
            PointerAreaAction::Cancelled => app.layer_drag = None,
            _ => {}
        }
    })
    .window_drag(CursorIcon::Grab)
}
