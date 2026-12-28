use std::time::Instant;

use xilem::kurbo::{Point, Rect, Size};

use crate::{brush::Category, editor::Tool};

use super::*;

#[test]
fn batched_stylus_dynamics_match_individual_events() {
    use super::widgets::{PointerAreaAction, PointerSample};
    use crate::brush::{Brush, Stylus, Tip};

    let start = Point::new(350., 300.);
    let samples = [
        (0.3, 0.1, 0.2, 0.2),
        (0.8, 0.85, 1.4, 1.7),
        (0.5, 0.25, -0.7, 0.6),
        (0.9, 0.7, 2.3, 2.1),
    ]
    .map(|(pressure, tilt, azimuth, velocity)| {
        (
            pressure,
            Stylus {
                tilt,
                azimuth,
                velocity,
            },
        )
    });
    let samples = samples
        .into_iter()
        .enumerate()
        .map(|(index, (pressure, stylus))| PointerSample {
            action: PointerAreaAction::Moved {
                point: start + (12. * (index + 1) as f64, 0.),
                pressure,
            },
            stylus,
        })
        .collect::<Vec<_>>();

    let draw = |batched: bool| {
        let mut app = App::new();
        app.editor.canvas.resize(Size::new(800., 600.));
        app.editor.session.brush = Brush {
            tip: Tip::Pencil,
            diameter: 36,
            tilt_shading: 100,
            velocity_taper: 80,
            grain: 70,
            smoothing: 10,
            ..Brush::default()
        };
        app.pointer(PointerAreaAction::Pressed {
            point: start,
            pressure: 0.6,
        });
        if batched {
            assert!(app.paint_motion(&samples));
        } else {
            for sample in &samples {
                app.pen.stylus = sample.stylus;
                app.pointer(sample.action);
            }
        }
        assert_eq!(app.pen.stylus, samples.last().unwrap().stylus);
        app.pointer(PointerAreaAction::Released {
            point: start + (48., 0.),
            pressure: 0.9,
        });
        app
    };
    let batched = draw(true);
    let streamed = draw(false);
    assert!(!batched.editor.session.current_layer().raster().is_empty());
    assert_eq!(
        batched.editor.session.current_layer().raster(),
        streamed.editor.session.current_layer().raster()
    );
    assert_eq!(batched.editor.session.past().count(), 1);
}

#[test]
fn batched_selection_preserves_the_lasso_bends_and_final_box_corner() {
    use super::widgets::PointerAreaAction::*;

    for tool in [Command::Lasso, Command::Select] {
        let mut app = App::new();
        app.editor.canvas.resize(Size::new(800., 600.));
        app.dispatch(tool);
        let center = Point::new(400., 300.);
        let start = center - (40., 40.);
        let finish = center + (40., 40.);
        app.pointer(Pressed {
            point: start,
            pressure: 1.,
        });
        let moves = [center + (40., -40.), finish].map(|point| Moved {
            point,
            pressure: 1.,
        });
        assert!(app.paint_motion(&moves.map(Into::into)));
        assert!(app.editor.session.selection.is_none());
        let point = if tool == Command::Lasso {
            center + (-40., 40.)
        } else {
            finish
        };
        app.pointer(Released {
            point,
            pressure: 1.,
        });
        let at = app.editor.canvas.document_point(center);
        let selection = app.editor.session.selection.as_ref().unwrap();
        assert!(selection.contains(at.x as i32, at.y as i32));
        let expected_tool = if tool == Command::Lasso {
            Tool::Lasso
        } else {
            Tool::Select
        };
        assert_eq!(app.editor.session.tool, expected_tool);
        assert!(!app.dirty());
    }
}

#[test]
fn dragging_inside_lasso_selection_lifts_and_moves_pixels_without_ctrl_t() {
    use super::widgets::PointerAreaAction::*;

    let mut app = App::new();
    app.editor.canvas.resize(Size::new(800., 600.));
    let center = Point::new(400., 300.);
    // Paint a mark at the center first.
    app.pointer(Pressed {
        point: center,
        pressure: 1.,
    });
    app.pointer(Released {
        point: center,
        pressure: 1.,
    });
    let doc_center = app.editor.canvas.document_point(center);
    assert_ne!(
        app.editor
            .session
            .document
            .sample(doc_center.x as i32, doc_center.y as i32),
        [255; 4]
    );

    // Lasso around the mark, then immediately drag inside — should auto-enter Transform!
    app.dispatch(Command::Lasso);
    app.pointer(Pressed {
        point: center - (40., 40.),
        pressure: 1.,
    });
    app.paint_motion(&[
        Moved {
            point: center + (40., -40.),
            pressure: 1.,
        }
        .into(),
        Moved {
            point: center + (40., 40.),
            pressure: 1.,
        }
        .into(),
    ]);
    app.pointer(Released {
        point: center + (-40., 40.),
        pressure: 1.,
    });
    assert!(app.editor.session.selection.is_some());
    assert!(app.editor.session.floating().is_none());

    app.pointer(Pressed {
        point: center,
        pressure: 1.,
    });
    assert!(app.editor.session.floating().is_some());
    assert_eq!(
        app.editor.session.floating().unwrap().mode,
        crate::editor::TransformMode::Move
    );
    app.pointer(Released {
        point: center + (60., 0.),
        pressure: 1.,
    });
    let floating = app.editor.session.floating().unwrap();
    assert_eq!(floating.mode, crate::editor::TransformMode::Move);
    let moved_center = floating.image.placement.center;
    assert!(moved_center.x > doc_center.x + 20.);

    // Pressing Ctrl+T upgrades Move to full Transform in-place without losing offset or undo.
    app.dispatch(Command::Transform);
    let floating = app.editor.session.floating().unwrap();
    assert_eq!(floating.mode, crate::editor::TransformMode::Transform);
    assert_eq!(floating.image.placement.center, moved_center);
    assert!(app.editor.session.can_undo());
}

#[test]
fn tabs_preserve_view_layer_and_history() {
    let mut app = App::new();
    app.dispatch(Command::NewLayer);
    let active = app.editor.session.active();
    let mark = Point::new(130., 120.);
    app.editor.session.begin(mark).unwrap();
    app.editor.session.finish();
    let ink = app.editor.session.document.sample(130, 120);
    assert_ne!(ink, [255; 4]);
    app.editor.canvas.viewport.set_zoom(1.75);
    app.dispatch(Command::Home);
    assert_eq!(app.page, Page::Home);
    assert!(app.dirty());
    app.dispatch(Command::Canvas);
    assert_eq!(app.editor.canvas.viewport.zoom(), 1.75);
    assert_eq!(app.editor.session.active(), active);
    assert_eq!(app.editor.session.document.sample(130, 120), ink);
    app.dispatch(Command::Undo);
    assert_eq!(app.editor.session.document.sample(130, 120), [255; 4]);
    app.dispatch(Command::Redo);
    assert_eq!(app.editor.session.document.sample(130, 120), ink);
}

#[test]
fn preset_waits_for_confirmation_before_replacing_dirty_session() {
    let mut app = App::new();
    app.dispatch(Command::NewLayer);
    app.dispatch(Command::Home);
    let preset = Intent::Preset(1600, 2000);
    app.request(preset);
    assert!(matches!(app.overlay, Overlay::Confirm(Intent::Preset(..))));
    assert_eq!(app.editor.session.document.layers.len(), 2);
    app.proceed(preset);
    assert_eq!(app.page, Page::Canvas);
    assert_eq!(app.editor.session.document.height, 2000);
    assert_eq!(app.editor.session.document.tile_count(), 0);
    assert!(app.io.target.is_none());
}

#[test]
fn saving_during_layer_adjustment_preserves_exact_undo_point() {
    let mut app = App::new();
    let s = &mut app.editor.session;
    s.configure(EditorConfig::parse("history_steps=8\nopacity_merge_ms=400").unwrap());
    s.begin((180., 130.).into()).unwrap();
    s.finish();
    s.layer_opacity(90);
    s.layer_opacity(50);
    assert_eq!(s.past().len(), 2);
    assert_ne!(s.document.sample(180, 130), s.brush.ink);
    let saved = s.revision();
    let snapshot = s.snapshot();
    s.layer_opacity(40);
    let branch = s.revision();
    app.receive(Reply::Saved(saved, Location::Quick, None));
    assert!(app.dirty());
    app.dispatch(Command::Undo);
    assert!(!app.dirty());
    assert_eq!(
        app.editor.session.document.sample(180, 130),
        snapshot.sample(180, 130)
    );
    app.dispatch(Command::Redo);
    assert!(app.dirty());
    app.dispatch(Command::Undo);
    app.dispatch(Command::NewLayer);
    assert_eq!(app.editor.session.future().len(), 0);
    assert_ne!(app.editor.session.revision(), branch);
    assert!(app.dirty());
}

#[test]
fn replacement_refits_without_waiting_for_window_resize() {
    let mut a = App::new();
    a.editor.canvas.resize(Size::new(840., 740.));
    a.install(Document::new("Portrait".into(), 1600, 2000).unwrap(), None);
    assert_eq!(a.editor.canvas.viewport.zoom(), 0.35);
    assert!(
        a.editor
            .canvas
            .document_point(Point::new(420., 370.))
            .distance((800., 1000.).into())
            < 1e-6
    );
}

#[test]
fn releasing_a_held_tool_mid_drag_does_not_add_a_stroke() {
    use super::root::AppEvents;
    use super::widgets::PointerAreaAction::*;
    use xilem::masonry::core::keyboard::{Code, Key, KeyState, KeyboardEvent};
    let mut a = App::new();
    a.editor.canvas.resize(Size::new(800., 600.));
    let press = |state| {
        AppEvents::KeyboardEvent(KeyboardEvent {
            code: Code::Space,
            key: Key::Character(" ".into()),
            state,
            ..Default::default()
        })
    };
    a.event(press(KeyState::Down));
    let point = Point::new(460., 300.);
    a.pointer(Pressed {
        point,
        pressure: 1.,
    });
    a.pointer(Moved {
        point: point + (20., 0.),
        pressure: 1.,
    });
    a.event(press(KeyState::Up));
    a.pointer(Moved {
        point,
        pressure: 1.,
    });
    a.pointer(Released {
        point,
        pressure: 1.,
    });
    assert_eq!(a.editor.session.revision(), 0);
    assert!(!a.editor.busy());
    a.event(press(KeyState::Down));
    a.event(AppEvents::FocusChanged(false));
    assert!(a.shortcuts.held.is_none());
    a.pointer(Pressed {
        point,
        pressure: 1.,
    });
    a.event(AppEvents::FocusChanged(false));
    assert_eq!(a.editor.session.document.tile_count(), 0);
    a.pointer(Pressed {
        point,
        pressure: 1.,
    });
    a.pointer(Released {
        point,
        pressure: 1.,
    });
    assert!(a.dirty());
}

#[test]
fn store_new_brush_and_reopen_library_with_current_color() {
    let mut a = App::new();
    a.brushes.shelf.loaded = true;
    let (tx, mut rx) = xilem::tokio::sync::mpsc::unbounded_channel();
    a.io.jobs = Some(tx);
    a.dispatch(Command::Studio);
    a.brushes.name = "Linen".into();
    let mut brush = a.editor.session.brush;
    brush.diameter = 23;
    brush.sensitivity = 85;
    a.create_brush(brush);
    let Request::WriteBrushes(data) = rx.try_recv().unwrap() else {
        panic!()
    };
    let mut b = App::new();
    b.receive(Reply::BrushesLoaded(Ok(data)));
    b.editor.session.brush.ink = [36, 90, 150, 255];
    b.select_brush(b.brushes.shelf.entries().len() - 1);
    assert_eq!(b.brushes.shelf.active().name, "Linen");
    assert_eq!(b.editor.session.brush.diameter, 23);
    assert_eq!(b.editor.session.brush.ink, [36, 90, 150, 255]);
    assert_eq!(b.brushes.shelf.category, Some(Category::Custom));
}

#[test]
fn reset_size_keeps_recipe_ink_opacity_and_other_brush_sizes() {
    let mut app = App::new();
    let recipe = app.brushes.shelf.active().clone();
    assert_eq!(recipe.name, "Pencil");
    assert_eq!(app.editor.session.brush, recipe.brush);
    app.dispatch(Command::Larger);
    app.select_brush(1);
    app.dispatch(Command::Smaller);
    let round = app.editor.session.brush.diameter;
    app.select_brush(0);
    assert_eq!(app.editor.session.brush.diameter, recipe.brush.diameter + 2);
    app.editor.session.brush.opacity = 35;
    app.dispatch(Command::Swap);
    app.dispatch(Command::ResetSize);
    assert_eq!(app.brushes.shelf.active(), &recipe);
    assert_eq!(app.editor.session.brush.diameter, recipe.brush.diameter);
    assert_eq!(app.editor.session.brush.ink, [255; 4]);
    assert_eq!(app.editor.session.brush.opacity, 35);
    app.select_brush(1);
    assert_eq!(app.editor.session.brush.diameter, round);
    app.select_brush(0);
    assert_eq!(app.editor.session.brush.diameter, recipe.brush.diameter);
}

#[test]
fn practice_preserves_the_project_and_only_saves_on_request() {
    use super::widgets::PointerAreaAction::*;
    use Command::*;
    let mut app = App::new();
    app.dispatch(NewLayer);
    let project_revision = app.editor.session.revision();
    let (tx, mut rx) = xilem::tokio::sync::mpsc::unbounded_channel();
    app.io.jobs = Some(tx);
    app.dispatch(Training);
    let mut practice = training::Practice::with_seed(training::DrillKind::Boxes, 42);
    practice.session.set_sprint_total(Some(3));
    app.training.practice = Some(practice);
    let editor = app.drawing_editor();
    editor
        .session
        .configure(EditorConfig::parse("history_steps=3\nhistory_mib=8").unwrap());
    editor.canvas.resize(Size::new(800., 600.));
    let point = Point::new(400., 300.);
    for i in 0..3 {
        let point = point + (25. * i as f64, 0.);
        app.pointer(Pressed {
            point,
            pressure: 1.,
        });
        app.pointer(Released {
            point,
            pressure: 1.,
        });
        app.advance_practice();
    }
    assert!(matches!(app.overlay, Overlay::ReviewPractice));
    assert_eq!(app.activity.days.values().next(), Some(&[0, 3]));
    assert!(rx.try_recv().is_err());
    app.overlay = Overlay::None;
    app.dispatch(Canvas);
    assert_eq!(app.editor.session.revision(), project_revision);
    assert_eq!(app.editor.session.document.tile_count(), 0);
    app.dispatch(Training);
    // Round 3 stays intact on sprint completion; add two strokes then undo one.
    for i in 0..2 {
        let pt = point + (0., 30. * i as f64);
        app.pointer(Pressed {
            point: pt,
            pressure: 1.,
        });
        app.pointer(Released {
            point: pt,
            pressure: 1.,
        });
    }
    app.dispatch(Undo);
    assert_eq!(app.drawing_editor().session.past().len(), 2);
    app.dispatch(Save);
    assert!(matches!(app.overlay, Overlay::SavePractice));
    app.save_practice();
    let Request::Save {
        location,
        revision,
        doc,
        mode: SaveMode::Create,
    } = rx.try_recv().unwrap()
    else {
        panic!("expected new project")
    };
    assert!(doc.tile_count() > 0 && location.private());
    app.receive(Reply::Saved(revision, location, None));
    assert!(app.io.target.is_none() && app.dirty());
    assert_eq!(app.editor.session.past().len(), 1);
    assert!(!app.training.practice.as_ref().unwrap().unsaved());
}

#[test]
fn history_and_camera_motion_do_not_count_as_drawing() {
    use super::widgets::PointerAreaAction::*;
    let mut app = App::new();
    app.editor.canvas.resize(Size::new(800., 600.));
    let point = Point::new(400., 300.);
    for cmd in [
        Command::Brush,
        Command::Hand,
        Command::Rotate,
        Command::Picker,
    ] {
        app.dispatch(cmd);
        app.pointer(Pressed {
            point,
            pressure: 1.,
        });
        app.pointer(Released {
            point,
            pressure: 1.,
        });
    }
    app.dispatch(Command::Undo);
    app.dispatch(Command::Redo);
    assert_eq!(app.activity.days.values().next(), Some(&[1, 0]));
}

#[test]
fn local_activity_flush_preserves_marks_made_while_writing() {
    let mut app = App::new();
    let (tx, mut rx) = xilem::tokio::sync::mpsc::unbounded_channel();
    app.io.jobs = Some(tx);
    app.receive(Reply::ActivityLoaded(Ok(String::new())));
    for _ in 0..16 {
        app.count_mark(false)
    }
    let Request::WriteActivity(first) = rx.try_recv().unwrap() else {
        panic!()
    };
    assert!(first.ends_with(" 16 0\n"));
    app.count_mark(true);
    app.request(Intent::Close);
    assert!(app.running);
    app.receive(Reply::ActivityWritten(Ok(())));
    let Request::WriteActivity(last) = rx.try_recv().unwrap() else {
        panic!()
    };
    assert!(last.ends_with(" 16 1\n"));
    app.receive(Reply::ActivityWritten(Ok(())));
    assert!(!app.running);
}

#[test]
#[ignore = "local CPU timing fixture, no graphics driver or file access"]
fn timed_pen_replay() {
    use crate::editor::Session;
    for diameter in [16, 96] {
        let mut s = Session::new(Document::new("Replay".into(), 2048, 2048).unwrap());
        for _ in 0..3 {
            s.add_layer().unwrap();
        }
        s.brush.diameter = diameter;
        let mut times = Vec::with_capacity(10_000);
        for y in 0..20 {
            s.begin((20., 50. + 96. * y as f64).into()).unwrap();
            for i in 1..=500 {
                let point = (
                    20. + i as f64 * 4.,
                    50. + 96. * y as f64 + 32. * (i as f64 / 25.).sin(),
                )
                    .into();
                let t = Instant::now();
                s.extend(point).unwrap();
                times.push(t.elapsed());
            }
            s.finish();
        }
        times.sort();
        println!(
            "CPU raster only, {diameter}px, 10000 samples. Median {:?}, p95 {:?}",
            times[4999], times[9499]
        );
    }
}

#[test]
fn pinch_never_fills_or_deletes_a_path() {
    use super::widgets::PointerAreaAction::*;
    let mut a = App::new();
    a.editor.canvas.resize(Size::new(800., 600.));
    let point = Point::new(400., 300.);
    let down = TouchPressed {
        point,
        pressure: 1.,
    };
    a.dispatch(Command::Fill);
    a.pointer(down);
    assert!(a.io.pending.is_none());
    a.pointer(Cancelled);
    assert!(a.io.pending.is_none());
    a.pointer(Released {
        point,
        pressure: 1.,
    });
    assert!(a.io.pending.is_none());
    a.dispatch(Command::VectorLayer);
    let at = a.editor.canvas.document_point(point);
    a.editor
        .session
        .add_path(vec![at, at + (40., 10.)])
        .unwrap();
    a.dispatch(Command::Eraser);
    let before = a.editor.session.revision();
    a.pointer(down);
    a.pointer(Cancelled);
    assert_eq!(a.editor.session.revision(), before);
    a.pointer(down);
    a.pointer(Released {
        point,
        pressure: 1.,
    });
    assert_ne!(a.editor.session.revision(), before);
}

#[test]
fn working_tools_survive_switches_documents_and_clean_close() {
    let mut a = App::new();
    a.receive(Reply::EditorSettings(Ok("eraser_diameter_px=26".into())));
    a.receive(Reply::BrushesLoaded(Ok(a.brushes.shelf.encode())));
    a.receive(Reply::ToolsLoaded(Ok(String::new())));
    a.editor.session.set_tool_diameter(9);
    a.editor.session.brush.opacity = 43;
    a.dispatch(Command::Eraser);
    assert_eq!(a.editor.session.tool_diameter(), 26);
    a.dispatch(Command::Larger);
    a.dispatch(Command::Brush);
    assert_eq!(a.editor.session.tool_diameter(), 9);
    a.select_brush(1);
    a.editor.session.set_tool_diameter(17);
    a.dispatch(Command::Eraser);
    assert_eq!(a.editor.session.tool_diameter(), 28);
    a.dispatch(Command::ResetSize);
    assert_eq!(a.editor.session.tool_diameter(), 26);
    a.dispatch(Command::Smaller);
    a.install(Document::new("Next".into(), 128, 128).unwrap(), None);
    assert_eq!(a.editor.session.tool_diameter(), 17);
    a.dispatch(Command::Eraser);
    assert_eq!(a.editor.session.tool_diameter(), 24);
    assert!(!a.dirty());
    let (tx, mut rx) = xilem::tokio::sync::mpsc::unbounded_channel();
    a.io.jobs = Some(tx);
    a.request(Intent::Close);
    let Request::WriteTools(data) = rx.try_recv().unwrap() else {
        panic!()
    };
    assert!(a.running);
    a.receive(Reply::ToolsWritten(Ok(())));
    assert!(!a.running);

    let mut b = App::new();
    b.receive(Reply::BrushesLoaded(Ok(b.brushes.shelf.encode())));
    b.receive(Reply::ToolsLoaded(Ok(data)));
    assert_eq!(b.brushes.shelf.active, 1);
    assert_eq!(b.editor.session.tool_diameter(), 17);
    b.dispatch(Command::Eraser);
    assert_eq!(b.editor.session.tool_diameter(), 24);
    b.select_brush(0);
    assert_eq!(b.brushes.shelf.active().name, "Pencil");
    assert_eq!(b.editor.session.tool_diameter(), 9);
    assert_eq!(b.editor.session.brush.opacity, 43);
    b.select_brush(1);
    assert_eq!(b.editor.session.tool_diameter(), 17);
    assert!(!b.dirty());
}

#[test]
fn tool_restore_is_atomic_and_preserves_early_input() {
    let mut app = App::new();
    app.editor.session.set_tool_diameter(7);
    app.dispatch(Command::Eraser);
    app.editor.session.set_tool_diameter(55);
    app.receive(Reply::BrushesLoaded(Ok(app.brushes.shelf.encode())));
    let saved = "eraser\t40\nPencils\tPencil\t31\t83\t11\n";
    app.receive(Reply::ToolsLoaded(Ok(saved.into())));
    assert_eq!(app.editor.session.tool_diameter(), 55);
    app.dispatch(Command::Brush);
    assert_eq!(app.editor.session.tool_diameter(), 7);
    let mut b = App::new();
    b.receive(Reply::BrushesLoaded(Ok(b.brushes.shelf.encode())));
    b.receive(Reply::ToolsLoaded(Ok(format!("{saved}eraser\t900\n"))));
    assert!(b.brushes.saved_tools.is_none());
    assert_eq!(b.editor.session.brush, b.brushes.shelf.active().brush);
    assert_eq!(b.editor.session.eraser_override_px, None);
}

#[test]
fn retired_brush_adjustments_do_not_disable_tool_persistence() {
    let mut app = App::new();
    app.receive(Reply::BrushesLoaded(Ok(app.brushes.shelf.encode())));
    let retired = "Pencils\tDrafting HB\t18\t85\t12\n";
    let saved = format!("{retired}eraser\t40\nPencils\tPencil\t31\t83\t11\n");
    app.receive(Reply::ToolsLoaded(Ok(saved)));
    assert!(app.brushes.saved_tools.is_some());
    assert!(app.notice.is_empty());
    assert_eq!(app.editor.session.tool_diameter(), 31);
    app.editor.session.set_tool_diameter(42);
    let text = app.brushes.shelf.encode_tools(
        app.editor.session.brush,
        app.editor.session.eraser_override_px,
    );
    assert!(text.contains(retired));
    assert!(text.contains("Pencils\tPencil\t42\t83\t11\n"));
}

#[test]
fn flipping_the_pen_erases_then_restores_brush() {
    use super::widgets::PointerAreaAction::*;
    let mut a = App::new();
    a.editor.canvas.resize(Size::new(800., 600.));
    let point = Point::new(400., 300.);
    let at = a.editor.canvas.document_point(point);
    let pixel = |a: &App| a.editor.session.document.sample(at.x as i32, at.y as i32);
    a.pointer(Pressed {
        point,
        pressure: 1.,
    });
    a.pointer(Released {
        point,
        pressure: 1.,
    });
    assert_ne!(pixel(&a), [255; 4]);
    a.dispatch(Command::Eraser);
    a.editor.session.set_tool_diameter(47);
    a.dispatch(Command::Brush);
    a.pointer(EraserPressed {
        point,
        pressure: 1.,
    });
    assert_eq!(a.editor.session.tool_diameter(), 47);
    a.pointer(Cancelled);
    assert_ne!(pixel(&a), [255; 4]);
    assert_eq!(a.editor.tool(), Tool::Brush);
    a.pointer(EraserPressed {
        point,
        pressure: 1.,
    });
    a.pointer(Released {
        point,
        pressure: 1.,
    });
    assert_eq!(pixel(&a), [255; 4]);
    assert_eq!(a.editor.tool(), Tool::Brush);
}

#[test]
fn line_stabilization_tracks_each_brush_without_changing_recipe_or_art() {
    let mut a = App::new();
    a.select_brush(1);
    for value in [35, 65, 90, 0, 35] {
        a.dispatch(Command::Stabilize);
        assert_eq!(a.editor.session.brush.smoothing, value);
    }
    a.select_brush(2);
    a.dispatch(Command::PreviousBrush);
    assert_eq!(a.editor.session.brush.smoothing, 35);
    assert_eq!(a.brushes.shelf.active().brush.smoothing, 0);
    assert!(!a.dirty());
}

#[test]
fn editor_preferences_survive_document_replacement() {
    let mut app = App::new();
    app.io.pending = Some(Command::Open);
    app.receive(Reply::EditorSettings(Ok(
        "history_steps=2\nopacity_merge_ms=0".into(),
    )));
    assert_eq!(app.io.pending, Some(Command::Open));
    let config = app.config;
    app.receive(Reply::EditorSettings(Ok("history_steps=0".into())));
    assert_eq!(app.config, config);
    app.install(Document::new("Blank".into(), 100, 100).unwrap(), None);
    let session = &mut app.editor.session;
    for opacity in [80, 60, 40] {
        session.layer_opacity(opacity);
    }
    session.undo();
    session.undo();
    session.undo();
    assert_eq!(session.current_layer().opacity, 80);
}

#[test]
fn drag_zoom_anchors_the_pen_and_never_draws() {
    use super::root::AppEvents;
    use super::widgets::PointerAreaAction::*;
    use xilem::masonry::core::keyboard::{Code, Key, KeyState, KeyboardEvent, Modifiers};

    let mut app = App::new();
    app.editor.canvas.resize(Size::new(800., 600.));
    let point = Point::new(210., 200.);
    let zoom = app.editor.canvas.viewport.zoom();
    let anchor = app.editor.canvas.document_point(point);
    let key = |state| {
        AppEvents::KeyboardEvent(KeyboardEvent {
            code: Code::Space,
            key: Key::Character(" ".into()),
            state,
            modifiers: Modifiers::CONTROL,
            ..Default::default()
        })
    };
    assert!(app.event(key(KeyState::Down)));
    app.pointer(Pressed {
        point,
        pressure: 1.,
    });
    app.pointer(Moved {
        point: point + (180., 0.),
        pressure: 1.,
    });
    assert!((app.editor.canvas.viewport.zoom() - zoom * 2.).abs() < 1e-6);
    assert!(app.editor.canvas.document_point(point).distance(anchor) < 1e-6);
    app.event(key(KeyState::Up));
    app.pointer(Released {
        point,
        pressure: 1.,
    });
    assert!(!app.dirty() && !app.editor.busy());
}

#[test]
fn removing_recents_is_reversible_and_deleting_detaches_the_open_target() {
    let mut app = App::new();
    let (tx, mut rx) = xilem::tokio::sync::mpsc::unbounded_channel();
    app.io.jobs = Some(tx);
    app.collection.catalog.visit(&Location::Quick, None);
    app.io.target = Some(Location::Quick);
    app.overlay = Overlay::RemoveProject(None);
    app.confirm_removal();
    assert!(rx.try_recv().is_err());
    assert!(app.collection.catalog.entries[0].hidden);
    app.toggle_hidden(&Location::Quick);
    assert!(!app.collection.catalog.entries[0].hidden);
    app.overlay = Overlay::RemoveProject(Some(Location::Quick));
    app.confirm_removal();
    assert!(matches!(
        rx.try_recv(),
        Ok(Request::DeleteProject(Location::Quick))
    ));
    assert!(app.io.target.is_some());
    app.receive(Reply::DeletedProject(Location::Quick));
    assert!(app.io.target.is_none() && app.dirty() && app.collection.catalog.entries.is_empty());
}

#[test]
fn thumbnails_follow_layer_content_through_history() {
    let mut app = App::new();
    app.dispatch(Command::NewLayer);
    let session = &mut app.editor.session;
    let first = session.document.layers[0].content_epoch;
    let initial = session.current_layer().content_epoch;
    session.begin(Point::new(130., 120.)).unwrap();
    session.finish();
    let painted = session.current_layer().content_epoch;
    assert_ne!(painted, initial);
    session.undo();
    let undone = session.current_layer().content_epoch;
    assert_ne!(undone, painted);
    session.redo();
    let restored = session.current_layer().content_epoch;
    assert_ne!(restored, undone);
    session.layer_opacity(80);
    session.move_layer(-1);
    assert_eq!(session.current_layer().content_epoch, restored);
    assert_eq!(session.document.layers[1].content_epoch, first);
}

#[test]
fn focus_switch_preserves_selection_transform_and_absorbs_refocus_click() {
    use super::{root::AppEvents, widgets::PointerAreaAction};
    let mut app = App::new();
    app.editor.canvas.resize(Size::new(1000., 800.));
    app.editor.session.begin(Point::new(400., 300.)).unwrap();
    app.editor.session.extend(Point::new(500., 360.)).unwrap();
    app.editor.session.finish();
    app.editor.session.tool = Tool::Select;
    app.editor.session.selection = Some(Rect::new(360., 260., 540., 400.).into());

    // Losing and regaining OS window focus must keep the selection intact.
    assert!(app.event(AppEvents::FocusChanged(false)));
    assert!(app.editor.session.selection.is_some());
    app.event(AppEvents::FocusChanged(true));
    assert!(app.editor.session.selection.is_some());

    // Clicking back onto the canvas to activate the window must not clear selection.
    let outside = app.editor.canvas.transform() * Point::new(80., 80.);
    app.pointer(PointerAreaAction::Pressed {
        point: outside,
        pressure: 1.,
    });
    app.pointer(PointerAreaAction::Released {
        point: outside,
        pressure: 1.,
    });
    assert!(app.editor.session.selection.is_some());

    // Same for an active Transform session: Alt+Tab + refocus click keeps it live.
    app.editor.session.begin_transform().unwrap();
    app.editor.session.flip_floating(true);
    assert!(app.event(AppEvents::FocusChanged(false)));
    assert!(app.editor.session.floating().is_some());
    app.event(AppEvents::FocusChanged(true));
    app.pointer(PointerAreaAction::Pressed {
        point: outside,
        pressure: 1.,
    });
    app.pointer(PointerAreaAction::Released {
        point: outside,
        pressure: 1.,
    });
    assert!(app.editor.session.floating().is_some());
    assert!(app.editor.session.floating().unwrap().flip_x);
}

#[test]
fn mode_scoped_hotkeys_apply_flip_nudge_and_switch_finish_modes() {
    use super::root::AppEvents;
    use xilem::masonry::core::keyboard::{Code, Key, KeyboardEvent, Modifiers, NamedKey};

    let mut app = App::new();
    app.editor.canvas.resize(Size::new(1000., 800.));
    app.editor.session.begin(Point::new(400., 300.)).unwrap();
    app.editor.session.extend(Point::new(500., 360.)).unwrap();
    app.editor.session.finish();
    app.editor.session.tool = Tool::Lasso;
    app.editor.session.selection = Some(Rect::new(360., 260., 540., 400.).into());

    let press = |code: Code, key: Key| AppEvents::KeyboardEvent(KeyboardEvent::key_down(key, code));

    // Selection mode (Lasso): T lifts into Transform.
    assert!(app.event(press(Code::KeyT, Key::Character("t".into()))));
    assert!(app.editor.session.floating().is_some());
    let origin = app
        .editor
        .session
        .floating()
        .unwrap()
        .image
        .placement
        .center;

    // Transform mode: H/V flip, Arrows nudge (Shift = 10 px), R resets, A applies.
    assert!(app.event(press(Code::KeyH, Key::Character("h".into()))));
    assert!(app.event(press(Code::KeyV, Key::Character("v".into()))));
    assert!(app.editor.session.floating().unwrap().flip_x);
    assert!(app.editor.session.floating().unwrap().flip_y);

    assert!(app.event(press(Code::ArrowRight, Key::Named(NamedKey::ArrowRight))));
    let mut shift_down = KeyboardEvent::key_down(Key::Named(NamedKey::ArrowDown), Code::ArrowDown);
    shift_down.modifiers = Modifiers::SHIFT;
    assert!(app.event(AppEvents::KeyboardEvent(shift_down)));
    let nudged = app
        .editor
        .session
        .floating()
        .unwrap()
        .image
        .placement
        .center;
    assert!((nudged.x - (origin.x + 1.)).abs() < 1e-6);
    assert!((nudged.y - (origin.y + 10.)).abs() < 1e-6);

    assert!(app.event(press(Code::KeyR, Key::Character("r".into()))));
    assert!(app.editor.session.floating().unwrap().unchanged());

    assert!(app.event(press(Code::ArrowRight, Key::Named(NamedKey::ArrowRight))));
    assert!(app.event(press(Code::KeyA, Key::Character("a".into()))));
    assert!(app.editor.session.floating().is_none());
    assert_eq!(app.editor.session.past().next(), Some("Transform"));

    // Selection mode: D and Esc both deselect; Brush mode keeps global keys intact.
    app.editor.session.tool = Tool::Select;
    app.editor.session.selection = Some(Rect::new(360., 260., 540., 400.).into());
    assert!(app.event(press(Code::KeyD, Key::Character("d".into()))));
    assert!(app.editor.session.selection.is_none());

    app.editor.session.selection = Some(Rect::new(360., 260., 540., 400.).into());
    assert!(app.event(press(Code::Escape, Key::Named(NamedKey::Escape))));
    assert!(app.editor.session.selection.is_none());

    app.editor.session.tool = Tool::Brush;
    app.editor.session.selection = Some(Rect::new(360., 260., 540., 400.).into());
    assert!(app.event(press(Code::KeyT, Key::Character("t".into()))));
    assert_eq!(app.editor.tool(), Tool::Rectangle);
    assert!(app.editor.session.floating().is_none());

    // Finish mode: 2 switches to Curve, R resets, 3 switches to Blur, A commits.
    app.editor.session.selection = None;
    app.editor.session.begin_finish().unwrap();
    assert!(app.event(press(Code::Digit2, Key::Character("2".into()))));
    assert_eq!(
        app.editor.session.finish_draft().unwrap().mode,
        crate::editor::FinishMode::Curve
    );
    app.editor.session.update_finish(|d| d.curve.shadows = 25);
    assert!(app.event(press(Code::KeyR, Key::Character("r".into()))));
    assert_eq!(app.editor.session.finish_draft().unwrap().curve.shadows, 0);
    assert!(app.event(press(Code::Digit3, Key::Character("3".into()))));
    assert_eq!(
        app.editor.session.finish_draft().unwrap().mode,
        crate::editor::FinishMode::Blur
    );
    app.editor.session.update_finish(|d| d.blur_radius = 2);
    assert!(app.event(press(Code::KeyA, Key::Character("a".into()))));
    assert!(app.editor.session.finish_draft().is_none());
}

#[test]
fn liquify_mode_hotkeys_drag_resize_and_focus_preservation() {
    use super::{root::AppEvents, widgets::PointerAreaAction};
    use crate::editor::{LiquifyMode, LiquifyScope};
    use xilem::masonry::core::keyboard::{Code, Key, KeyboardEvent};

    let mut app = App::new();
    app.editor.canvas.resize(Size::new(1000., 800.));
    app.editor.session.brush.diameter = 24;
    app.editor.session.begin(Point::new(500., 400.)).unwrap();
    app.editor.session.finish();

    let press = |code: Code, key: Key| AppEvents::KeyboardEvent(KeyboardEvent::key_down(key, code));

    app.dispatch(Command::Liquify);
    assert!(app.editor.session.liquify_draft().is_some());

    // Number keys switch modes; L cycles scope; [ / ] resizes Liquify brush.
    assert!(app.event(press(Code::Digit3, Key::Character("3".into()))));
    assert_eq!(
        app.editor.session.liquify_draft().unwrap().mode,
        LiquifyMode::Expand
    );
    assert!(app.event(press(Code::Digit1, Key::Character("1".into()))));
    assert_eq!(
        app.editor.session.liquify_draft().unwrap().mode,
        LiquifyMode::Push
    );
    let size_before = app.editor.session.liquify_draft().unwrap().diameter;
    app.dispatch(Command::Larger);
    assert!(app.editor.session.liquify_draft().unwrap().diameter > size_before);
    assert!(app.event(press(Code::KeyL, Key::Character("l".into()))));
    assert_eq!(
        app.editor.session.liquify_draft().unwrap().scope,
        LiquifyScope::Clipped
    );
    assert!(app.event(press(Code::KeyL, Key::Character("l".into()))));
    assert_eq!(
        app.editor.session.liquify_draft().unwrap().scope,
        LiquifyScope::Visible
    );

    // Drag across the dot on canvas to push it rightward.
    let from = app.editor.canvas.transform() * Point::new(500., 400.);
    let to = app.editor.canvas.transform() * Point::new(540., 400.);
    app.pointer(PointerAreaAction::Pressed {
        point: from,
        pressure: 1.,
    });
    app.pointer(PointerAreaAction::Moved {
        point: to,
        pressure: 1.,
    });
    app.pointer(PointerAreaAction::Released {
        point: to,
        pressure: 1.,
    });
    assert!(app.editor.session.liquify_draft().unwrap().is_modified());

    // Alt+Tab focus loss preserves live Liquify session.
    assert!(app.event(AppEvents::FocusChanged(false)));
    assert!(app.editor.session.liquify_draft().is_some());

    // Pressing A commits Liquify as one undoable edit.
    assert!(app.event(press(Code::KeyA, Key::Character("a".into()))));
    assert!(app.editor.session.liquify_draft().is_none());
    assert_eq!(app.editor.session.past().next(), Some("Liquify"));
}

#[test]
fn escape_while_holding_pan_with_selection_never_sticks_held_tool() {
    use xilem::kurbo::Rect;
    use xilem::masonry::core::keyboard::{Code, Key, KeyboardEvent, NamedKey};

    use super::root::AppEvents;

    let mut app = App::new();
    app.editor.session.selection = Some(Rect::new(10., 10., 80., 80.).into());

    // Hold Space (Hand) while a selection exists, then press Escape.
    assert!(app.event(AppEvents::KeyboardEvent(KeyboardEvent::key_down(
        Key::Character(" ".into()),
        Code::Space,
    ))));
    assert_eq!(app.editor.tool(), Tool::Hand);
    assert!(app.event(AppEvents::KeyboardEvent(KeyboardEvent::key_down(
        Key::Named(NamedKey::Escape),
        Code::Escape,
    ))));
    // Both shortcuts.held and editor.held must clear immediately.
    assert_eq!(app.editor.tool(), Tool::Brush);
    assert!(app.editor.session.selection.is_none());
}

#[test]
fn unsaved_draft_marks_dirty_and_stale_training_reply_cannot_corrupt_canvas() {
    use crate::workspace::Reply;

    let mut app = App::new();
    app.editor.session.begin(Point::new(40., 40.)).unwrap();
    app.editor.session.finish();
    app.io.saved_revision = Some(app.editor.session.revision());
    assert!(!app.dirty());

    // Modifying a Finish draft marks the document dirty so close prompts instead of wiping.
    app.editor.session.begin_finish().unwrap();
    app.editor.session.update_finish(|d| d.hsv.hue = 45);
    assert!(app.dirty());
    app.editor.session.cancel_finish();
    assert!(!app.dirty());

    // A late Fill reply originating from a closed Training sheet must never touch the main canvas.
    app.start_drill(super::training::DrillKind::Boxes);
    app.page = super::Page::Training;
    let fill = app
        .training
        .practice
        .as_ref()
        .unwrap()
        .editor
        .session
        .prepare_fill(Point::new(40., 40.))
        .unwrap()
        .run()
        .unwrap();
    app.io.pending = Some(Command::Fill);
    app.io.pending_target = Some(app.current_target());
    app.close_practice_to_hub();
    app.page = super::Page::Canvas;
    let before_rev = app.editor.session.revision();
    app.receive(Reply::Filled(Ok(fill)));
    assert_eq!(app.editor.session.revision(), before_rev);
}
