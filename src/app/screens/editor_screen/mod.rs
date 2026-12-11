use uuid::Uuid;
use xilem::WidgetView;
use xilem::kurbo::Point;
use xilem::view::{PointerButton, zstack};

use crate::App;
use crate::app::widgets::PointerAreaAction;
use crate::editor::{CanvasInteraction, Session, Tool};

mod canvas_view;

use canvas_view::CanvasView;

pub struct EditorScreen {
    canvas_view: Option<CanvasView>,
    pointer_viewport_position: Option<Point>,
    // The reason there is no field for just one session is because I imagine I will have tabs for
    // each opened document, but I am not sure, TODO: design/decide
    // btw tracking by id?; with tabs it can switch to index based approach, but whatever for now
    active_session: Uuid,
    sessions: Vec<Session>,
}

impl EditorScreen {
    pub fn new() -> Self {
        Self {
            canvas_view: None,
            pointer_viewport_position: None,
            active_session: Uuid::nil(),
            sessions: Vec::new(),
        }
    }

    // Creates editor session: spawns canvas view and inits document
    pub fn create_session(&mut self, name: String, width: u32, height: u32) {
        let session = Session::new(name, width, height);
        self.canvas_view = Some(CanvasView::new(width, height));
        self.active_session = session.id;
        self.sessions.push(session);
    }

    pub fn content() -> impl WidgetView<App> + use<> {
        zstack(CanvasView::content())
    }

    pub fn get_sessions(&self) -> &Vec<Session> {
        &self.sessions
    }

    pub fn get_active_session(&self) -> Option<&Session> {
        self.sessions.iter().find(|&s| s.id == self.active_session)
    }

    pub fn get_active_session_mut(&mut self) -> Option<&mut Session> {
        self.sessions
            .iter_mut()
            .find(|s| s.id == self.active_session)
    }

    pub fn handle_pointer_action(&mut self, action: PointerAreaAction) {
        match action {
            PointerAreaAction::Moved(point) => {
                self.pointer_viewport_position = Some(point);
                let canvas_view = self.canvas_view.as_mut().unwrap();
                // point in doc coordinates
                let point_in_document = canvas_view.document_point(point);
                let draws_in_doc = canvas_view.page.contains(point_in_document);

                if let Some(session) = self.get_active_session_mut() {
                    if session.active_tool.is_some_and(|t| t == Tool::Brush) && draws_in_doc {
                        session.extend_brush_stroke(point_in_document);
                    }
                }
            }
            PointerAreaAction::Zoom { anchor, factor } => {
                self.canvas_view.as_mut().unwrap().zoom_at(anchor, factor);
            }
            PointerAreaAction::Pressed { button, point } => {
                let canvas_view = self.canvas_view.as_mut().unwrap();
                let point_in_document = canvas_view.document_point(point);
                let draws_in_doc = canvas_view.page.contains(point_in_document);

                if let Some(session) = self.get_active_session_mut() {
                    if session.active_tool.is_some_and(|t| t == Tool::Brush) {
                        if draws_in_doc && button == PointerButton::Primary {
                            session.begin_brush_stroke(point_in_document);
                        }
                    }
                }
            }
            PointerAreaAction::Released { button, .. } => {
                if button == PointerButton::Primary {
                    if let Some(session) = self.get_active_session_mut() {
                        session.active_canvas_interaction = CanvasInteraction::Idle;
                    }
                }
            }
            PointerAreaAction::Cancelled => {
                if let Some(session) = self.get_active_session_mut() {
                    session.active_canvas_interaction = CanvasInteraction::Idle;
                }
            }
        }
    }
}

impl Default for EditorScreen {
    fn default() -> Self {
        Self::new()
    }
}
