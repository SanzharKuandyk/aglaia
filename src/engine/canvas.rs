use xilem::kurbo::Size;
use xilem::masonry::imaging::{Painter, kurbo::Rect, peniko::Color, record::Scene};

#[derive(Default)]
pub struct Canvas {
    current_size: Size,
}

impl Canvas {
    pub fn render(&mut self, scene: &mut Scene, size: Size) {
        self.current_size = size;

        let mut painter = Painter::new(scene);
        painter.fill_rect(Rect::new(0.0, 0.0, size.width, size.height), Color::WHITE);
    }
}
