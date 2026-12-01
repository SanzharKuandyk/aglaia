use xilem::WidgetView;
use xilem::view::canvas;

pub use crate::engine::Canvas;

#[derive(Default)]
pub struct App {
    canvas: Canvas,
}

impl App {
    pub fn get_canvas(&self) -> &Canvas {
        &self.canvas
    }

    pub fn view(&mut self) -> impl WidgetView<Self> + use<> {
        canvas(|state: &mut Self, _ctx, scene, size| {
            state.canvas.render(scene, size);
        })
    }
}
