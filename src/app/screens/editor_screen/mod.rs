use xilem::WidgetView;
use xilem::kurbo::Point;
use xilem::view::zstack;

use crate::App;
use crate::editor::Session;

mod canvas_view;

use canvas_view::CanvasView;

pub struct EditorScreen {
    canvas_view: Option<CanvasView>,
    pointer_viewport_position: Option<Point>,
    active_sessions: Vec<Session>,
}

impl EditorScreen {
    pub fn new() -> Self {
        Self {
            canvas_view: None,
            pointer_viewport_position: None,
            active_sessions: Vec::new(),
        }
    }

    // Creates editor session: spawns canvas view and inits document
    pub fn create_session(&mut self, name: String, width: u32, height: u32) {
        let session = Session::new(name, width, height);
        self.canvas_view = Some(CanvasView::new(width, height));
        self.active_sessions.push(session);
    }

    pub fn content() -> impl WidgetView<App> + use<> {
        zstack(CanvasView::content())
    }

    pub fn get_active_sessions(&self) -> &Vec<Session> {
        &self.active_sessions
    }
}

impl Default for EditorScreen {
    fn default() -> Self {
        Self::new()
    }
}
