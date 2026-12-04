use xilem::kurbo::Size;
use xilem::masonry::imaging::{Painter, kurbo::Rect, peniko::Color, record::Scene};

pub struct Canvas {
    current_size: Size,
}

impl Canvas {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            current_size: Size::new(width as f64, height as f64),
        }
    }

    pub fn render(&mut self, scene: &mut Scene) {
        let mut painter = Painter::new(scene);
        painter.fill_rect(
            Rect::new(0.0, 0.0, self.current_size.width, self.current_size.height),
            Color::WHITE,
        );
    }
}
