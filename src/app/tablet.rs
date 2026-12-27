//! Map OS samples into editor actions and keep device preferences independent
//! of any open document or practice sheet.
use std::mem;

use xilem::kurbo::{Point, Size};
use xilem::masonry::core::PointerType;

use crate::{
    brush::{Sample, Stylus},
    editor::Tool,
};

use super::{
    App, Overlay, Page,
    widgets::{PointerAreaAction, PointerSample},
};

mod pressure;

pub(super) use pressure::{Calibration, Curve, Response};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PressureProfile {
    pub name: String,
    pub curve: Response,
}

#[derive(Default)]
pub(super) struct PenInput {
    pub settings: TabletSettings,
    pub draft: TabletSettings,
    pub source: Option<PointerType>,
    pub stylus: Stylus,
    pub curve_size: Size,
    pub dragging_point: Option<usize>,
    pub profile_name: String,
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
                self.draft = settings.clone();
            }
            self.settings = settings;
        }
    }

    pub fn begin_edit(&mut self) {
        self.draft = self.settings.clone();
        self.dragging_point = None;
        self.profile_name = self.draft.active_profile.clone().unwrap_or_default();
    }

    pub fn apply(&mut self) -> String {
        self.settings = self.draft.clone();
        self.dragging_point = None;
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
        (self.page == Page::Canvas
            || (self.page == Page::Training && self.training.practice.is_some()))
            && matches!(self.overlay, Overlay::None)
            && !self.document_pending()
    }

    /// Batch consecutive moves for selections and live raster strokes.
    /// Leave gesture changes, pen-up, touch taps and cancellation to pointer().
    pub(super) fn paint_motion(&mut self, events: &[PointerSample]) -> bool {
        if !self.accepts_drawing_input()
            || self.pen.pending_tap.is_some()
            || !events
                .iter()
                .all(|e| matches!(e.action, PointerAreaAction::Moved { .. }))
        {
            return false;
        }
        let curve = self.pen.settings.curve;
        if let Some(last) = events.last() {
            self.pen.stylus = last.stylus;
        }
        let editor = self.drawing_editor();
        if !editor.session.drawing() {
            return match editor.selection_motion(events, |p| curve.map(p)) {
                Ok(handled) => handled,
                Err(error) => {
                    editor.cancel();
                    self.notice = error.into();
                    true
                }
            };
        }
        let samples = events.iter().map(|event| {
            let PointerAreaAction::Moved { point, pressure } = event.action else {
                unreachable!()
            };
            Sample::with_stylus(
                editor.canvas.document_point(point),
                curve.map(pressure),
                Stylus {
                    azimuth: editor.canvas.document_azimuth(event.stylus.azimuth),
                    ..event.stylus
                },
            )
        });
        if let Err(error) = editor.session.input_packet(samples) {
            self.notice = error.into();
            self.mark_chrome_dirty();
        } else {
            self.mark_canvas_only();
        }
        true
    }

    pub(super) fn pointer(&mut self, action: PointerAreaAction) {
        self.mark_chrome_dirty();
        self.hint = None;
        self.brushes.size_preview = false;
        if (self.layer_ui.blend_open
            || self.layer_ui.quick_actions_open
            || self.layer_ui.brushes_open)
            && matches!(
                action,
                PointerAreaAction::Pressed { .. }
                    | PointerAreaAction::PanPressed { .. }
                    | PointerAreaAction::TouchPressed { .. }
            )
        {
            self.layer_ui.close_blend();
            self.layer_ui.close_quick_actions();
            self.layer_ui.brushes_open = false;
            return;
        }
        let practice = self.page == Page::Training && self.training.practice.is_some();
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
                let single_tap_tool = editor.session.liquify_draft().is_none()
                    && editor.session.floating().is_none()
                    && (editor.tool() == Tool::Picker
                        || (editor.tool() == Tool::Fill
                            && editor.session.fill_options.mode
                                == crate::editor::FillMode::Bucket)
                        || (editor.tool() == Tool::Eraser
                            && editor.session.current_layer().is_vector()));
                if pick || single_tap_tool {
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
                let Some(practice) = self.training.practice.as_mut() else {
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct TabletSettings {
    pub touch: TouchMode,
    pub curve: Response,
    pub rotate: bool,
    pub active_profile: Option<String>,
    pub profiles: Vec<PressureProfile>,
}

impl Default for TabletSettings {
    fn default() -> Self {
        Self {
            touch: TouchMode::Navigate,
            curve: Response::Linear,
            rotate: true,
            active_profile: None,
            profiles: Vec::new(),
        }
    }
}

fn sanitize_profile_name(raw: &str) -> Result<String, &'static str> {
    let name: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(32)
        .collect();
    if name.is_empty() {
        return Err("Enter a name for this pressure profile.");
    }
    if matches!(
        name.to_ascii_lowercase().as_str(),
        "soft" | "linear" | "firm" | "fixed"
    ) {
        return Err("That name is reserved by a built-in preset.");
    }
    Ok(name)
}

impl TabletSettings {
    pub fn adjust(&self, mut input: PointerAreaAction) -> PointerAreaAction {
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

    pub fn select_builtin(&mut self, response: Response) {
        self.curve = response;
        self.active_profile = None;
    }

    pub fn select_profile(&mut self, name: &str) {
        if let Some(profile) = self.profiles.iter().find(|p| p.name == name) {
            self.curve = profile.curve;
            self.active_profile = Some(profile.name.clone());
        }
    }

    pub fn save_profile(&mut self, raw_name: &str) -> Result<String, &'static str> {
        let name = sanitize_profile_name(raw_name)?;
        if let Some(existing) = self
            .profiles
            .iter_mut()
            .find(|p| p.name.eq_ignore_ascii_case(&name))
        {
            existing.name = name.clone();
            existing.curve = self.curve;
        } else {
            self.profiles.push(PressureProfile {
                name: name.clone(),
                curve: self.curve,
            });
        }
        self.active_profile = Some(name.clone());
        Ok(name)
    }

    pub fn delete_profile(&mut self, name: &str) {
        self.profiles.retain(|p| p.name != name);
        if self.active_profile.as_deref() == Some(name) {
            self.active_profile = None;
        }
    }

    pub fn encode(&self) -> String {
        let mut out = format!(
            "tablet-3 {:?} {} {}\n",
            self.touch,
            self.rotate,
            self.curve.encode()
        );
        if let Some(active) = &self.active_profile {
            out.push_str(&format!("active {active}\n"));
        }
        for profile in &self.profiles {
            out.push_str(&format!(
                "profile {} {}\n",
                profile.curve.encode(),
                profile.name
            ));
        }
        out
    }

    pub fn decode(text: &str) -> Option<Self> {
        let mut lines = text.lines().filter(|l| !l.trim().is_empty());
        let first = lines.next()?;
        let mut fields = first.split_whitespace();
        let version = fields.next()?;
        match version {
            "tablet-1" | "tablet-2" => {
                let custom = version == "tablet-2";
                let touch = parse_touch(fields.next()?)?;
                let curve = Response::decode_from(&mut fields, custom)?;
                let rotate = fields.next()?.parse().ok()?;
                (fields.next().is_none() && lines.next().is_none()).then_some(Self {
                    touch,
                    curve,
                    rotate,
                    active_profile: None,
                    profiles: Vec::new(),
                })
            }
            "tablet-3" => {
                let touch = parse_touch(fields.next()?)?;
                let rotate = fields.next()?.parse().ok()?;
                let curve = Response::decode_from(&mut fields, true)?;
                if fields.next().is_some() {
                    return None;
                }
                let mut active_profile = None;
                let mut profiles = Vec::new();
                for line in lines {
                    if let Some(rest) = line.strip_prefix("active ") {
                        let name = sanitize_profile_name(rest).ok()?;
                        active_profile = Some(name);
                    } else {
                        let rest = line.strip_prefix("profile ")?;
                        let (curve, name) = parse_profile_line(rest)?;
                        profiles.push(PressureProfile { name, curve });
                    }
                }
                if let Some(active) = &active_profile
                    && !profiles.iter().any(|p| p.name == *active)
                {
                    active_profile = None;
                }
                Some(Self {
                    touch,
                    curve,
                    rotate,
                    active_profile,
                    profiles,
                })
            }
            _ => None,
        }
    }
}

fn parse_touch(token: &str) -> Option<TouchMode> {
    match token {
        "Navigate" => Some(TouchMode::Navigate),
        "Draw" => Some(TouchMode::Draw),
        "AsPen" => Some(TouchMode::AsPen),
        "Ignore" => Some(TouchMode::Ignore),
        _ => None,
    }
}

fn parse_profile_line(rest: &str) -> Option<(Response, String)> {
    let rest = rest.trim_start();
    let (curve, tail) = if let Some(after) = rest.strip_prefix("Points ") {
        let (spec, name) = after.split_once(' ')?;
        (Response::Custom(Curve::decode(spec)?), name)
    } else {
        let (kind, name) = rest.split_once(' ')?;
        let mut iter = std::iter::once(kind);
        (Response::decode_from(&mut iter, true)?, name)
    };
    let name = sanitize_profile_name(tail).ok()?;
    Some((curve, name))
}

#[test]
fn tablet_settings_are_bounded_and_round_trip() {
    use PointerAreaAction::*;
    for curve in [
        Response::Soft,
        Response::Linear,
        Response::Firm,
        Response::Fixed,
        Response::Custom(Curve::checked(60, 50).unwrap()),
    ] {
        let settings = TabletSettings {
            touch: TouchMode::Draw,
            curve,
            rotate: false,
            active_profile: None,
            profiles: Vec::new(),
        };
        assert_eq!(
            TabletSettings::decode(&settings.encode()),
            Some(settings.clone())
        );
        let Moved { pressure, .. } = settings.adjust(Moved {
            point: (0., 0.).into(),
            pressure: 0.25,
        }) else {
            unreachable!()
        };
        assert!(
            (pressure
                - match curve {
                    Response::Soft => 0.5,
                    Response::Linear => 0.25,
                    Response::Firm => 0.0625,
                    Response::Fixed => 1.,
                    Response::Custom(_) => 0.6,
                })
            .abs()
                < 1e-6
        );
    }

    // Named profiles with spaces and multi-point curves round-trip through tablet-3.
    let mut named = TabletSettings::default();
    let mut curve = Curve::linear();
    curve.add_point(25, 42).unwrap();
    curve.add_point(75, 88).unwrap();
    named.curve = Response::Custom(curve);
    named.save_profile("Fine Lineart").unwrap();
    named.curve = Response::Soft;
    named.save_profile("Soft Sketch").unwrap();
    named.select_profile("Fine Lineart");
    assert_eq!(TabletSettings::decode(&named.encode()), Some(named.clone()));

    // Legacy tablet-2 custom curves still decode cleanly.
    let legacy = TabletSettings::decode("tablet-2 Draw Custom 60 50 false").unwrap();
    assert!((legacy.curve.map(0.25) - 0.6).abs() < 1e-6);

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
