use xilem::kurbo::{Point, Rect};
use xilem::masonry::imaging::Painter;
use xilem::masonry::imaging::record::Scene;
use xilem::view::{canvas, zstack};
use xilem::{Color, WidgetView};

use crate::App;
use crate::app::Canvas;
use crate::app::widgets::editor_area::EditorAreaView;

pub struct WorkArea {
    canvas: Option<Canvas>,
    pointer_position: Option<Point>,
}

impl WorkArea {
    pub fn new() -> Self {
        Self {
            canvas: None,
            pointer_position: None,
        }
    }

    pub fn create_document(&mut self, width: u32, height: u32) {
        self.canvas = Some(Canvas::new(width, height));
    }

    pub fn content() -> impl WidgetView<App> + use<> {
        zstack((
            canvas(|app: &mut App, _ctx, scene: &mut Scene, _size| {
                if let Some(canvas) = app.work_area.canvas.as_mut() {
                    canvas.render(scene);
                }

                if let Some(point) = app.work_area.pointer_position {
                    println!("POINT POS: {}, {}", point.x, point.y);
                    Painter::new(scene).fill_rect(
                        Rect::new(point.x - 3.0, point.y - 3.0, point.x + 3.0, point.y + 3.0),
                        Color::BLACK,
                    );
                }
            }),
            EditorAreaView(|app: &mut App, point: Point| {
                app.work_area.pointer_position = Some(point);
            }),
        ))
    }
}

impl Default for WorkArea {
    fn default() -> Self {
        Self::new()
    }
}
