//! Replay native events through Masonry and Xilem. Paint only on display ticks.
//! These timings deliberately exclude the OS queue, GPU and presentation.
use std::time::{Duration, Instant};

use xilem::dpi::PhysicalPosition;
use xilem::masonry::core::WindowEvent;
use xilem::masonry::core::keyboard::NamedKey;

use crate::document::Tile;

use super::*;

pub(super) fn event(point: Point, edge: Option<bool>) -> PointerEvent {
    let pointer = PointerInfo {
        pointer_id: Some(PointerId::PRIMARY),
        persistent_device_id: None,
        pointer_type: PointerType::Mouse,
    };
    let mut state = PointerState {
        position: PhysicalPosition::new(point.x, point.y),
        ..Default::default()
    };
    if edge != Some(false) {
        state.buttons.insert(PointerButton::Primary);
    }
    if let Some(down) = edge {
        let event = PointerButtonEvent {
            pointer,
            button: Some(PointerButton::Primary),
            state,
        };
        if down {
            PointerEvent::Down(event)
        } else {
            PointerEvent::Up(event)
        }
    } else {
        PointerEvent::Move(PointerUpdate {
            pointer,
            current: state,
            coalesced: vec![],
            predicted: vec![],
        })
    }
}

pub(super) fn hover(root: &mut RenderRoot, point: Point) {
    let PointerEvent::Move(mut movement) = event(point, None) else {
        unreachable!()
    };
    movement.current.buttons.clear();
    root.handle_pointer_event(PointerEvent::Move(movement));
}

pub(super) fn verify_live_input(
    root: &mut RenderRoot,
    app: &mut App,
    center: Point,
    pump: &mut impl FnMut(&mut RenderRoot, &mut App, bool) -> usize,
) {
    // A held button must show a live stroke even if the device becomes still.
    let frame = |root: &mut RenderRoot| {
        root.handle_window_event(WindowEvent::AnimFrame(Duration::from_millis(16)));
        root.redraw().0
    };
    let run = |root: &mut RenderRoot, p, edge| {
        root.handle_pointer_event(event(p, edge));
    };
    let corner = center + (0., -48.);
    let end = corner + (64., 0.);
    run(root, center, Some(true));
    pump(root, app, false);
    run(root, center + (0., -10.), None);
    run(root, corner, None);
    run(root, end, None);
    pump(root, app, false);
    frame(root);
    pump(root, app, false);
    let layers = frame(root);
    assert!(app.editor.session.drawing());
    // Check the actual paint commands. The document could be correct while
    // the scene still contains stale tiles from before the last frame.
    use xilem::masonry::{
        app::VisualLayerKind,
        imaging::{
            Brush as Paint, Image,
            record::{Command as Op, Draw},
        },
    };
    let VisualLayerKind::Scene(scene) = &layers.root_layer().unwrap().kind else {
        panic!("expected a canvas scene");
    };
    for tile in app.editor.session.current_layer().raster().values() {
        let Tile::Pixels(pixels) = tile else {
            continue;
        };
        assert!(scene.commands().iter().any(|op| {
            let Op::Draw(id) = op else { return false };
            let Draw::Fill { brush: Paint::Image(brush), .. } = scene.draw_op(*id) else { return false };
            matches!(&brush.image, Image::Raster(image) if image.data.data().as_ptr() == pixels.as_ptr())
        }), "live ink tile missing from scene before release");
    }
    let to_doc = |a: &App, p: Point| {
        a.editor
            .canvas
            .document_point(a.editor.canvas.viewport.view_rect().center() + (p - center))
    };
    for p in [corner, end] {
        let at = to_doc(app, p);
        assert_eq!(
            app.editor.session.document.sample(at.x as i32, at.y as i32),
            app.editor.session.brush.ink
        );
    }
    // The last bend and release must stay ordered without a frame in between.
    run(root, center + (64., 0.), None);
    run(root, center, Some(false));
    pump(root, app, false);
    assert_eq!(app.editor.session.past().len(), 1);
    assert!(!app.editor.busy());
    let at = to_doc(app, center + (64., 0.));
    assert_eq!(
        app.editor.session.document.sample(at.x as i32, at.y as i32),
        app.editor.session.brush.ink
    );
    app.dispatch(Undo);
    pump(root, app, true);
    assert!(!app.dirty());

    app.dispatch(Hand);
    pump(root, app, true);
    let fixed = to_doc(app, center);
    run(root, center, Some(true));
    for i in 1..=40 {
        run(root, center + (i as f64, 0.), None);
        pump(root, app, false);
    }
    frame(root);
    pump(root, app, false);
    assert!(to_doc(app, center + (40., 0.)).distance(fixed) < 1e-6);
    run(root, center + (40., 0.), Some(false));
    pump(root, app, false);
    app.dispatch(Fit);
    app.dispatch(Brush);
    pump(root, app, true);
    assert!(!app.dirty());
}

pub(super) fn measure(
    root: &mut RenderRoot,
    app: &mut App,
    center: Point,
    pump: &mut impl FnMut(&mut RenderRoot, &mut App, bool) -> usize,
) {
    for key in ["e", "b", "l", "l", "p", "Escape", "p", "Escape", "]", "["] {
        let start = Instant::now();
        let key_value = if key == "Escape" {
            Key::Named(NamedKey::Escape)
        } else {
            Key::Character(key.into())
        };
        let mut count = 0;
        for event in [
            TextEvent::key_down(key_value.clone()),
            TextEvent::key_up(key_value),
        ] {
            root.handle_text_event(event);
            count += pump(root, app, false);
        }
        let _ = root.redraw();
        println!("key {key}, {count} rebuilds, {:?}", start.elapsed());
    }
    app.dispatch(Brushes);
    for page in 0..app.brushes.shelf.pages() {
        app.brushes.shelf.page = page;
        let start = Instant::now();
        pump(root, app, true);
        println!("brush library page {}, {:?}", page + 1, start.elapsed());
    }
    app.overlay = Overlay::None;
    pump(root, app, true);
    for scroll in [false, true] {
        use xilem::masonry::core::{PointerScrollEvent, ScrollDelta};
        let start = Instant::now();
        let mut count = 0;
        for i in 0..128 {
            let PointerEvent::Move(mut update) = event(center + (i as f64, 0.), None) else {
                unreachable!()
            };
            update.current.buttons.clear();
            let input = if scroll {
                PointerEvent::Scroll(PointerScrollEvent {
                    pointer: update.pointer,
                    state: update.current,
                    delta: ScrollDelta::LineDelta(0., if i % 2 == 0 { 0.1 } else { -0.1 }),
                })
            } else {
                PointerEvent::Move(update)
            };
            root.handle_pointer_event(input);
            count += pump(root, app, false);
        }
        root.handle_window_event(WindowEvent::AnimFrame(Duration::from_micros(16667)));
        let _ = root.redraw();
        count += pump(root, app, false);
        println!(
            "128 {}, {count} rebuilds, {:?}",
            if scroll { "scroll" } else { "hover" },
            start.elapsed()
        );
    }
    for samples in [16, 128] {
        for (mode, diameter) in [
            (Brush, 16),
            (Hand, 16),
            (Brush, 96),
            (Eraser, 32),
            (Eraser, 128),
            (Lasso, 16),
            (Select, 16),
        ] {
            app.dispatch(Deselect);
            app.dispatch(Fit);
            app.dispatch(mode);
            app.editor.session.set_tool_diameter(diameter);
            pump(root, app, true);
            let mut p = center;
            root.handle_pointer_event(event(p, Some(true)));
            pump(root, app, false);
            let mut rebuilds = 0;
            let mut costs = Vec::new();
            let mut dispatch = Duration::ZERO;
            let mut redraw = Duration::ZERO;
            for frame in 0..12 {
                let start = Instant::now();
                for i in 1..=samples {
                    let t = (frame * samples + i) as f64 / samples as f64;
                    p = center + (t * 16., (t * 0.6).sin() * 20.);
                    let input = event(p, None);
                    let received = Instant::now();
                    root.handle_pointer_event(input);
                    dispatch += received.elapsed();
                    rebuilds += pump(root, app, false);
                }
                let paint = Instant::now();
                root.handle_window_event(WindowEvent::AnimFrame(Duration::from_micros(16667)));
                let _ = root.redraw();
                redraw += paint.elapsed();
                rebuilds += pump(root, app, false);
                costs.push(start.elapsed());
            }
            costs.sort();
            println!(
                "mean dispatch {:?}, redraw {:?}",
                dispatch / 12,
                redraw / 12
            );
            println!(
                "{mode:?} {diameter}px, {samples} moves/frame, {rebuilds} rebuilds in 12 frames, median {:?}, max {:?}",
                costs[6], costs[11]
            );
            root.handle_pointer_event(event(p, Some(false)));
            pump(root, app, false);
        }
    }
}
