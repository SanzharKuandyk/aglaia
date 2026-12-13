//! Map OS samples into editor actions and keep device preferences independent
//! of any open document or practice sheet.
use xilem::kurbo::Point;

use crate::{config::Command, editor::Tool};

use super::{App, Overlay, Page, widgets::PointerAreaAction};

#[derive(Default)]
pub(super) struct PenInput {
    pub settings: TabletSettings,
    pub draft: TabletSettings,
    changed: bool,
    pending_tap: Option<(Point, f64)>,
    eraser_return: Option<Tool>,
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
}

impl App {
    pub(super) fn pointer(&mut self, action: PointerAreaAction) {
        let practice = self.page == Page::Training && self.practice.is_some();
        if (!practice && self.page != Page::Canvas)
            || !matches!(self.overlay, Overlay::None)
            || matches!(self.pending, Some(Command::Open | Command::Fill))
        {
            return;
        }
        let Some(action) = self.route_touch(self.pen.settings.adjust(action), practice) else {
            return;
        };
        let action = if let PointerAreaAction::EraserPressed { point, pressure } = action {
            if self.held_key.is_some() || self.drawing_editor().busy() {
                return;
            }
            self.picking_layer = false;
            self.pen.eraser_return = Some(self.drawing_editor().session.tool);
            self.drawing_editor().session.tool = Tool::Eraser;
            PointerAreaAction::Pressed { point, pressure }
        } else {
            action
        };
        self.canvas_pointer(action, practice);
        if matches!(
            action,
            PointerAreaAction::Released { .. } | PointerAreaAction::Cancelled
        ) {
            self.restore_pen_tool()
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
                let pick = !practice && self.picking_layer;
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
        if let Some(tool) = self.pen.eraser_return.take() {
            self.drawing_editor().session.tool = tool
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum TouchMode {
    #[default]
    Navigate,
    Draw,
    Ignore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum Response {
    Soft,
    #[default]
    Linear,
    Firm,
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
                let p = pressure.clamp(0., 1.);
                *pressure = match self.curve {
                    Response::Soft => p.sqrt(),
                    Response::Linear => p,
                    Response::Firm => p * p,
                };
            }
            Navigate { radians, .. } if !self.rotate => *radians = 0.,
            _ => {}
        }
        input
    }
    pub fn encode(self) -> String {
        format!(
            "tablet-1 {:?} {:?} {}\n",
            self.touch, self.curve, self.rotate
        )
    }
    pub fn decode(text: &str) -> Option<Self> {
        let mut fields = text.split_whitespace();
        if fields.next()? != "tablet-1" {
            return None;
        }
        let touch = match fields.next()? {
            "Navigate" => TouchMode::Navigate,
            "Draw" => TouchMode::Draw,
            "Ignore" => TouchMode::Ignore,
            _ => return None,
        };
        let curve = match fields.next()? {
            "Soft" => Response::Soft,
            "Linear" => Response::Linear,
            "Firm" => Response::Firm,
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
    for curve in [Response::Soft, Response::Linear, Response::Firm] {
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
            }
        );
    }
    assert!(TabletSettings::decode("tablet-1 Draw Linear false garbage").is_none());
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
