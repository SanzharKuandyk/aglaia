use understory_view2d::Viewport2D;
use xilem::kurbo::Affine;
use xilem::kurbo::{Point, Rect, Size};
use xilem::masonry::imaging::Painter;
use xilem::masonry::imaging::record::Scene;
use xilem::masonry::peniko::{Blob, ImageAlphaType, ImageData, ImageFormat};
use xilem::view::{canvas, zstack};
use xilem::{Color, WidgetView};

use crate::App;
use crate::app::widgets::PointerAreaView;

const MIN_ZOOM: f64 = 0.5;
const MAX_ZOOM: f64 = 1.5;

// Covers drawable space = document(canvas) + space around it
pub struct CanvasView {
    // document bounds
    pub page: Rect,
    pub viewport: Viewport2D,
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
                let editor = &mut app.editor_screen;

                let layer_image = editor
                    .get_active_session()
                    .and_then(|session| session.document.get_layer(session.active_layer))
                    .map(|layer| ImageData {
                        data: Blob::from(layer.buffer.data.clone()),
                        format: ImageFormat::Rgba8,
                        alpha_type: ImageAlphaType::Alpha,
                        width: layer.buffer.width,
                        height: layer.buffer.height,
                    });

                if let Some(canvas_view) = editor.canvas_view.as_mut() {
                    // The canvas widget’s size after layout. In this editor I think it's better when
                    // canvas fills the window’s content area. (Should be carefull how parent sets up
                    // canvas). Right now it's just takes available space cause it's in topmost(for this
                    // editor screen) zstack.
                    canvas_view.render(scene, size, layer_image.as_ref());
                }

                if let Some(point) = app.editor_screen.pointer_viewport_position {
                    Painter::new(scene).fill_rect(
                        Rect::new(point.x - 3.0, point.y - 3.0, point.x + 3.0, point.y + 3.0),
                        Color::BLACK,
                    );
                }
            }),
            PointerAreaView(|app: &mut App, action| {
                app.editor_screen.handle_pointer_action(action)
            }),
        ))
    }

    pub fn render(
        &mut self,
        scene: &mut Scene,
        widget_size: Size,
        layer_image: Option<&ImageData>,
    ) {
        // Canvas View
        let view_rect = widget_size.to_rect();
        self.viewport.set_view_rect(view_rect);
        self.viewport.center_on(self.page.center());

        // Actual canvas (white blank page)
        let page_in_view = self.viewport.world_to_view_rect(self.page);

        let mut painter = Painter::new(scene);
        painter.fill_rect(view_rect, Color::from_rgb8(45, 48, 54));
        painter.fill_rect(page_in_view, Color::WHITE);

        // drawings
        if let Some(image) = layer_image {
            let transform = Affine::translate(page_in_view.origin().to_vec2())
                * Affine::scale(self.viewport.zoom());

            painter.draw_image(image, transform);
        }
    }

    // anchor is mouse position in our widget coordinates (currently PointerArea)
    pub fn zoom_at(&mut self, anchor: Point, factor: f64) {
        self.viewport.zoom_about_view_point(anchor, factor);
    }

    pub fn document_point(&self, pointer: Point) -> Point {
        self.viewport.view_to_world_point(pointer)
    }
}
