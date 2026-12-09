use understory_view2d::Viewport2D;
use xilem::kurbo::{Point, Rect, Size};
use xilem::masonry::imaging::Painter;
use xilem::masonry::imaging::record::Scene;
use xilem::view::{canvas, zstack};
use xilem::{Color, WidgetView};

use crate::App;
use crate::app::widgets::{PointerAreaAction, PointerAreaView};

const MIN_ZOOM: f64 = 0.5;
const MAX_ZOOM: f64 = 1.5;

// Covers drawable space = document(canvas) + space around it
pub struct CanvasView {
    // document bounds
    page: Rect,
    viewport: Viewport2D,
}

impl CanvasView {
    pub fn new(width: u32, height: u32) -> Self {
        let mut viewport = Viewport2D::new(Rect::ZERO);
        viewport.set_zoom(0.5);
        viewport.set_zoom_limits(MIN_ZOOM, MAX_ZOOM);

        Self {
            page: Size::new(f64::from(width), f64::from(height)).to_rect(),
            viewport,
        }
    }

    pub fn content() -> impl WidgetView<App> + use<> {
        // Strictly canvas area
        zstack((
            canvas(|app: &mut App, _ctx, scene: &mut Scene, size| {
                // The canvas widget’s size after layout. In this editor I think it's better when
                // canvas fills the window’s content area. (Should be carefull how parent sets up
                // canvas). Right now it's just takes available space cause it's in topmost(for this
                // editor screen) zstack.
                if let Some(canvas_view) = app.editor_screen.canvas_view.as_mut() {
                    canvas_view.render(scene, size);
                }

                if let Some(point) = app.editor_screen.pointer_viewport_position {
                    Painter::new(scene).fill_rect(
                        Rect::new(point.x - 3.0, point.y - 3.0, point.x + 3.0, point.y + 3.0),
                        Color::BLACK,
                    );
                }
            }),
            PointerAreaView(|app: &mut App, action| match action {
                PointerAreaAction::Moved(point) => {
                    app.editor_screen.pointer_viewport_position = Some(point);
                }
                PointerAreaAction::Zoom { anchor, factor } => {
                    if let Some(canvas_view) = app.editor_screen.canvas_view.as_mut() {
                        canvas_view.zoom_at(anchor, factor);
                    }
                }
            }),
        ))
    }

    pub fn render(&mut self, scene: &mut Scene, widget_size: Size) {
        // Canvas View
        let view_rect = widget_size.to_rect();
        self.viewport.set_view_rect(view_rect);

        // Actual canvas (white blank page)
        let page_in_view = self.viewport.world_to_view_rect(self.page);

        let mut painter = Painter::new(scene);
        painter.fill_rect(view_rect, Color::from_rgb8(45, 48, 54));
        painter.fill_rect(page_in_view, Color::WHITE);
    }

    // anchor is mouse position in our widget coordinates (currently PointerArea)
    pub fn zoom_at(&mut self, anchor: Point, factor: f64) {
        self.viewport.zoom_about_view_point(anchor, factor);
    }

    pub fn document_point(&self, pointer: Point) -> Point {
        self.viewport.view_to_world_point(pointer)
    }
}
