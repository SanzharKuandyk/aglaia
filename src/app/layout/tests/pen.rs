//! Synthetic pressure samples exercise the same capture, batching, calibration,
//! and apply path as the test pad. Coordinates are in physical pixels.
use std::{f64::consts::PI, sync::Arc};

use xilem::{
    dpi::{PhysicalPosition, PhysicalSize},
    kurbo::Rect,
    masonry::{
        app::RenderRoot,
        core::{
            PointerButtonEvent, PointerEvent, PointerState, PointerUpdate,
            pointer::{PointerId, PointerInfo, PointerType},
        },
    },
    tokio::runtime::Builder,
    view::PointerButton,
};

use crate::app::tablet::{Response, TabletSettings, TouchMode};

use super::{App, Overlay, Tablet, drag, inspect, mount};

pub(super) fn draw_trials(root: &mut RenderRoot, pad: Rect, scale: f64) {
    trials(root, pad, scale, PointerType::Pen);
}

fn trials(root: &mut RenderRoot, pad: Rect, scale: f64, source: PointerType) {
    let pointer = PointerInfo {
        // A synthetic touch must never alias a real Windows contact.
        pointer_id: if source == PointerType::Touch {
            PointerId::new(u64::MAX)
        } else {
            Some(PointerId::PRIMARY)
        },
        persistent_device_id: None,
        pointer_type: source,
    };
    let button = (source == PointerType::Pen).then_some(PointerButton::Primary);
    for (i, peak) in [0.67, 0.82, 0.74].into_iter().enumerate() {
        let mut state = PointerState::default();
        if let Some(button) = button {
            state.buttons.insert(button);
        }
        for step in 0..=60 {
            let t = f64::from(step) / 60.;
            let wave = (PI * t).sin();
            state.position = PhysicalPosition::new(
                (pad.x0 + 18. + (pad.width() - 36.) * t) * scale,
                (pad.y0 + 19. + i as f64 * 22. - wave * 9.) * scale,
            );
            state.pressure = (0.03 + peak * wave.powf(1.6)) as f32;
            let event = if step == 0 {
                PointerEvent::Down(PointerButtonEvent {
                    pointer,
                    button,
                    state: state.clone(),
                })
            } else {
                PointerEvent::Move(PointerUpdate {
                    pointer,
                    current: state.clone(),
                    coalesced: vec![],
                    predicted: vec![],
                })
            };
            root.handle_pointer_event(event);
        }
        state.buttons.clear();
        root.handle_pointer_event(PointerEvent::Up(PointerButtonEvent {
            pointer,
            button,
            state,
        }));
    }
}

pub(super) fn pad_bounds(root: &RenderRoot) -> Rect {
    let mut controls = vec![];
    inspect(
        root.get_subwindow_root(0),
        Rect::new(
            0.,
            0.,
            f64::from(root.size().width),
            f64::from(root.size().height),
        ),
        &mut controls,
    );
    controls
        .into_iter()
        .find(|(name, _)| name.starts_with("Brush test area"))
        .unwrap()
        .1
}

#[test]
fn touch_reported_stylus_calibrates_and_draws_without_panning() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(1280, 800), 1., runtime);
    pump(&mut root, &mut app, true);
    let area = Rect::new(400., 260., 640., 360.);
    let center = area.center();
    let start = app.editor.canvas.document_point(center);
    trials(&mut root, area, 1., PointerType::Touch);
    pump(&mut root, &mut app, true);
    assert_ne!(app.editor.canvas.document_point(center), start);
    assert!(!app.dirty());
    app.editor.canvas.fit();
    app.dispatch(Tablet);
    app.pen.draft.touch = TouchMode::AsPen;
    pump(&mut root, &mut app, true);
    let pad = pad_bounds(&root);
    trials(&mut root, pad, 1., PointerType::Touch);
    pump(&mut root, &mut app, true);
    assert_eq!(app.pen.source, Some(PointerType::Pen));
    assert_eq!(app.brushes.test_pad.calibration.count(), 3);
    assert_eq!(app.pen.settings.touch, TouchMode::Navigate);
    let saved = app.pen.apply();
    app.pen.settings.touch = TouchMode::Navigate;
    app.pen.settings = TabletSettings::decode(&saved).unwrap();
    app.overlay = Overlay::None;
    pump(&mut root, &mut app, true);
    let before = app.editor.canvas.document_point(center);
    trials(&mut root, area, 1., PointerType::Touch);
    pump(&mut root, &mut app, true);
    assert_eq!(app.editor.canvas.document_point(center), before);
    assert_eq!(app.editor.session.past().len(), 3);
    assert!(!app.editor.busy());
}

#[test]
fn fit_pen_only_and_keep_edits_local_until_apply() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(1280, 800), 1., runtime);
    app.dispatch(Tablet);
    pump(&mut root, &mut app, true);
    let pad = pad_bounds(&root);
    drag(&mut root, pad.center(), pad.center() + (50., 0.));
    pump(&mut root, &mut app, true);
    assert_eq!(app.pen.source, Some(PointerType::Mouse));
    assert_eq!(app.brushes.test_pad.calibration.count(), 0);
    draw_trials(&mut root, pad, 1.);
    pump(&mut root, &mut app, true);
    assert_eq!(app.pen.source, Some(PointerType::Pen));
    assert_eq!(app.brushes.test_pad.calibration.count(), 3);
    let mut controls = vec![];
    inspect(
        root.get_subwindow_root(0),
        Rect::new(0., 0., 1280., 800.),
        &mut controls,
    );
    for caption in ["Fit curve", "Apply"] {
        let center = controls
            .iter()
            .find(|(name, _)| name == caption)
            .unwrap()
            .1
            .center();
        drag(&mut root, center, center);
        pump(&mut root, &mut app, true);
        if caption == "Fit curve" {
            assert!(matches!(app.pen.draft.curve, Response::Custom(_)));
            assert_eq!(app.pen.settings.curve, Response::Linear);
        }
    }
    assert!(matches!(app.pen.settings.curve, Response::Custom(_)));
    assert!(matches!(app.overlay, Overlay::None));
    assert!(!app.dirty());
}
