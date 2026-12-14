//! Map OS samples into editor actions and keep device preferences independent
//! of any open document or practice sheet.
use std::mem;

use xilem::kurbo::Point;
use xilem::masonry::core::PointerType;

use crate::{
    brush::{Sample, Stylus},
    editor::Tool,
};

use super::{App, Overlay, Page, widgets::PointerAreaAction};

mod pressure;

pub(super) use pressure::{Calibration, Curve, Response};

#[derive(Default)]
pub(super) struct PenInput {
    pub settings: TabletSettings,
    pub draft: TabletSettings,
    pub source: Option<PointerType>,
    pub stylus: Stylus,
    changed: bool,
    pending_tap: Option<(Point, f64)>,
    eraser: Option<PenEraser>,
}

enum PenEraser {
    Canvas(Tool),
    Practice(Tool),
}

impl PenInput {
    pub fn load(&mut self, text: &str) {
        // A late read must not overwrite Apply or a live dialog draft.
        if !self.changed
            && let Some(settings) = TabletSettings::decode(text)
        {
            if self.settings == self.draft {
                self.draft = settings;
            }
            self.settings = settings;
        }
    }

    pub fn apply(&mut self) -> String {
        self.settings = self.draft;
        self.changed = true;
        self.settings.encode()
    }

    pub fn cancel_tap(&mut self) {
        self.pending_tap = None;
    }

    pub fn erasing(&self) -> bool {
        self.eraser.is_some()
    }
}

impl App {
    fn accepts_drawing_input(&self) -> bool {
        (self.page == Page::Canvas || (self.page == Page::Training && self.practice.is_some()))
            && matches!(self.overlay, Overlay::None)
            && !self.document_pending()
    }

    /// Batch consecutive moves for selections and live raster strokes.
    /// Leave gesture changes, pen-up, touch taps and cancellation to pointer().
    pub(super) fn paint_motion(&mut self, events: &[PointerAreaAction]) -> bool {
        if !self.accepts_drawing_input()
            || self.pen.pending_tap.is_some()
            || !events
                .iter()
                .all(|e| matches!(e, PointerAreaAction::Moved { .. }))
        {
            return false;
        }
        let curve = self.pen.settings.curve;
        let stylus = self.pen.stylus;
        let editor = self.drawing_editor();
        if !editor.session.drawing() {
            return match editor.selection_motion(events) {
                Ok(handled) => handled,
                Err(error) => {
                    editor.cancel();
                    self.notice = error.into();
                    true
                }
            };
        }
        let doc_stylus = Stylus {
            azimuth: editor.canvas.document_azimuth(stylus.azimuth),
            ..stylus
        };
        let samples = events.iter().map(|event| {
            let PointerAreaAction::Moved { point, pressure } = *event else {
                unreachable!()
            };
            Sample::with_stylus(
                editor.canvas.document_point(point),
                curve.map(pressure),
                doc_stylus,
            )
        });
        if let Err(error) = editor.session.input_packet(samples) {
            self.notice = error.into();
        }
        true
    }

    pub(super) fn pointer(&mut self, action: PointerAreaAction) {
        self.hint = None;
        if self.layer_ui.blend_open
            && matches!(
                action,
                PointerAreaAction::Pressed { .. }
                    | PointerAreaAction::PanPressed { .. }
                    | PointerAreaAction::TouchPressed { .. }
            )
        {
            self.layer_ui.close_blend();
            return;
        }
        let practice = self.page == Page::Training && self.practice.is_some();
        let ended = matches!(
            action,
            PointerAreaAction::Released { .. } | PointerAreaAction::Cancelled
        );
        if !self.accepts_drawing_input() {
            if ended {
                self.restore_pen_tool();
            }
            return;
        }
        let Some(action) = self.route_touch(self.pen.settings.adjust(action), practice) else {
            return;
        };
        let action = if let PointerAreaAction::EraserPressed { point, pressure } = action {
            if self.shortcuts.held.is_some() || self.pen.erasing() || self.drawing_editor().busy() {
                return;
            }
            self.layer_ui.picking_layer = false;
            let session = &mut self.drawing_editor().session;
            let previous = mem::replace(&mut session.tool, Tool::Eraser);
            self.pen.eraser = Some(if practice {
                PenEraser::Practice(previous)
            } else {
                PenEraser::Canvas(previous)
            });
            PointerAreaAction::Pressed { point, pressure }
        } else {
            action
        };
        self.canvas_pointer(action, practice);
        if ended {
            self.restore_pen_tool();
        }
    }

    // A second contact cancels an in-progress stroke. Single-tap tools have
    // no live stroke to roll back, so only execute those after a clean lift.
    fn route_touch(
        &mut self,
        action: PointerAreaAction,
        practice: bool,
    ) -> Option<PointerAreaAction> {
        use PointerAreaAction::*;
        match action {
            TouchPressed { point, pressure } => {
                let pick = !practice && self.layer_ui.picking_layer;
                let editor = self.drawing_editor();
                if pick
                    || matches!(editor.tool(), Tool::Fill | Tool::Picker)
                    || (editor.tool() == Tool::Eraser && editor.session.current_layer().is_vector())
                {
                    self.pen.pending_tap = Some((point, pressure));
                    return None;
                }
                Some(Pressed { point, pressure })
            }
            Moved { .. } if self.pen.pending_tap.is_some() => None,
            Released { .. } => {
                if let Some((point, pressure)) = self.pen.pending_tap.take() {
                    self.canvas_pointer(Pressed { point, pressure }, practice);
                }
                Some(action)
            }
            _ => {
                self.pen.pending_tap = None;
                Some(action)
            }
        }
    }

    pub(super) fn restore_pen_tool(&mut self) {
        self.pen.pending_tap = None;
        let (editor, previous) = match self.pen.eraser.take() {
            Some(PenEraser::Canvas(tool)) => (&mut self.editor, tool),
            Some(PenEraser::Practice(tool)) => {
                let Some(practice) = self.practice.as_mut() else {
                    return;
                };
                (&mut practice.editor, tool)
            }
            None => return,
        };
        if editor.session.tool == Tool::Eraser {
            // A release blocked by an overlay may not have reached the stroke.
            if editor.busy() {
                editor.cancel();
            }
            editor.session.tool = previous;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum TouchMode {
    #[default]
    Navigate,
    Draw,
    AsPen,
    Ignore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TabletSettings {
    pub touch: TouchMode,
    pub curve: Response,
    pub rotate: bool,
}

impl Default for TabletSettings {
    fn default() -> Self {
        Self {
            touch: TouchMode::Navigate,
            curve: Response::Linear,
            rotate: true,
        }
    }
}

impl TabletSettings {
    pub fn adjust(self, mut input: PointerAreaAction) -> PointerAreaAction {
        use PointerAreaAction::*;
        match &mut input {
            Pressed { pressure, .. }
            | TouchPressed { pressure, .. }
            | EraserPressed { pressure, .. }
            | Moved { pressure, .. }
            | Released { pressure, .. } => {
                *pressure = self.curve.map(*pressure);
            }
            Navigate { radians, .. } if !self.rotate => *radians = 0.,
            _ => {}
        }
        input
    }

    pub fn encode(self) -> String {
        let response = match self.curve {
            Response::Custom(c) => format!("Custom {} {}", c.midpoint, c.full),
            preset => format!("{preset:?}"),
        };
        format!("tablet-2 {:?} {response} {}\n", self.touch, self.rotate)
    }

    pub fn decode(text: &str) -> Option<Self> {
        let mut fields = text.split_whitespace();
        let custom = match fields.next()? {
            "tablet-1" => false,
            "tablet-2" => true,
            _ => return None,
        };
        let touch = match fields.next()? {
            "Navigate" => TouchMode::Navigate,
            "Draw" => TouchMode::Draw,
            "AsPen" => TouchMode::AsPen,
            "Ignore" => TouchMode::Ignore,
            _ => return None,
        };
        let curve = match fields.next()? {
            "Soft" => Response::Soft,
            "Linear" => Response::Linear,
            "Firm" => Response::Firm,
            "Fixed" if custom => Response::Fixed,
            "Custom" if custom => Response::Custom(Curve::checked(
                fields.next()?.parse().ok()?,
                fields.next()?.parse().ok()?,
            )?),
            _ => return None,
        };
        let rotate = fields.next()?.parse().ok()?;
        fields.next().is_none().then_some(Self {
            touch,
            curve,
            rotate,
        })
    }
}

#[test]
fn tablet_settings_are_bounded_and_round_trip() {
    use PointerAreaAction::*;
    for curve in [
        Response::Soft,
        Response::Linear,
        Response::Firm,
        Response::Fixed,
        Response::Custom(Curve {
            midpoint: 60,
            full: 50,
        }),
    ] {
        let settings = TabletSettings {
            touch: TouchMode::Draw,
            curve,
            rotate: false,
        };
        assert_eq!(TabletSettings::decode(&settings.encode()), Some(settings));
        let Moved { pressure, .. } = settings.adjust(Moved {
            point: (0., 0.).into(),
            pressure: 0.25,
        }) else {
            unreachable!()
        };
        assert_eq!(
            pressure,
            match curve {
                Response::Soft => 0.5,
                Response::Linear => 0.25,
                Response::Firm => 0.0625,
                Response::Fixed => 1.,
                Response::Custom(_) => 0.6,
            }
        );
    }
    assert!(TabletSettings::decode("tablet-1 Draw Linear false garbage").is_none());
    assert!(TabletSettings::decode("tablet-2 Draw Custom 95 0 false").is_none());
}

#[test]
fn late_read_preserves_draft_and_cannot_overwrite_apply() {
    let mut pen = PenInput::default();
    pen.draft.curve = Response::Firm;
    pen.load("tablet-1 Draw Soft false");
    assert_eq!(pen.settings.curve, Response::Soft);
    assert_eq!(pen.draft.curve, Response::Firm);
    let saved = pen.apply();
    pen.load("tablet-1 Ignore Linear false");
    assert_eq!(pen.settings.curve, Response::Firm);
    assert_eq!(TabletSettings::decode(&saved), Some(pen.settings));
}

#[cfg(test)]
mod tests {
    use xilem::kurbo::{Point, Size};

    use crate::app::root::AppEvents;

    use crate::config::Command;

    use super::{App, PointerAreaAction, Tool};

    #[test]
    fn pen_override_restores_tool_after_focus_loss_and_releases_outside_the_page() {
        let mut app = App::new();
        app.editor.canvas.resize(Size::new(800., 600.));
        app.dispatch(Command::Hand);

        let erase = PointerAreaAction::EraserPressed {
            point: Point::ORIGIN,
            pressure: 1.,
        };
        app.pointer(erase);
        assert_eq!(app.editor.tool(), Tool::Eraser);
        assert!(!app.editor.busy());
        app.dispatch(Command::Brush);
        assert_eq!(app.editor.tool(), Tool::Eraser);
        app.pointer(PointerAreaAction::Released {
            point: Point::ORIGIN,
            pressure: 1.,
        });
        assert_eq!(app.editor.tool(), Tool::Hand);

        app.pointer(erase);
        assert!(app.event(AppEvents::FocusChanged(false)));
        assert_eq!(app.editor.tool(), Tool::Hand);
        assert!(!app.pen.erasing());
        assert!(!app.dirty());
    }
}
