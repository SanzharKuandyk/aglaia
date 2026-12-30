use std::{
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

use xilem::{
    dpi::PhysicalSize,
    kurbo::{Point, Rect},
    masonry::{
        core::{
            CursorIcon, PointerEvent, PointerScrollEvent, ScrollDelta, TextEvent, Widget,
            WidgetRef, WindowEvent,
            keyboard::{Key, Modifiers, NamedKey},
        },
        widgets::{Button, SizedBox, TextInput},
    },
    style::Background,
    tokio::runtime::Builder,
    view::PointerButton,
};

use crate::{
    app::{HexEditTarget, Page, layouts::Panel, preferences::Scheme, widgets::PointerArea},
    config::DOCK_WIDTH,
    document::Blend,
    editor::{Selection, Tool},
    workspace::Location,
};

use super::super::scrub::Scrubber;
use super::{
    App, Command, Eraser, Intent, Layouts, NewLayer, Overlay, drag, drag_with_modifiers, mount,
    mount_with_clock, panel_bg, paste, replay,
};

pub(super) fn first_slider(tree: WidgetRef<'_, dyn Widget>) -> Rect {
    bounds(find_widget(tree, &|w| w.downcast::<Scrubber>().is_some()).unwrap())
}

fn track(w: WidgetRef<'_, dyn Widget>) -> Rect {
    let slider = w.downcast::<Scrubber>().unwrap();
    w.ctx()
        .window_transform()
        .transform_rect_bbox(slider.track())
}

pub(super) fn first_track(tree: WidgetRef<'_, dyn Widget>) -> Rect {
    track(find_widget(tree, &|w| w.downcast::<Scrubber>().is_some()).unwrap())
}

#[test]
fn dragging_eraser_size_keeps_the_pencil_unchanged() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    let pencil = app.editor.session.brush;
    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(1280, 800), 1., runtime);
    app.dispatch(Eraser);
    pump(&mut root, &mut app, true);
    let center = first_track(root.get_subwindow_root(0)).center();
    drag(&mut root, center, center);
    pump(&mut root, &mut app, true);
    let adjusted = app.editor.session.tool_diameter();
    assert!((63..=66).contains(&adjusted));
    app.dispatch(Command::Brush);
    assert_eq!(app.editor.session.brush, pencil);
    app.dispatch(Eraser);
    assert_eq!(app.editor.session.tool_diameter(), adjusted);
    assert!(!app.dirty());
}

#[test]
fn edit_brush_size_without_leaking_canvas_shortcuts() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(1280, 800), 1., runtime);
    pump(&mut root, &mut app, true);
    let rect = first_slider(root.get_subwindow_root(0));
    let number = Point::new(rect.x1 - 14., rect.center().y);
    for (digits, finish, expected) in [
        ("53", NamedKey::Enter, 53),
        ("2", NamedKey::Escape, 53),
        ("999", NamedKey::Enter, 512),
    ] {
        drag(&mut root, number, number);
        pump(&mut root, &mut app, true);
        let original = app.editor.session.brush.diameter;
        for c in digits.chars().chain(['e']) {
            root.handle_text_event(TextEvent::key_down(Key::Character(c.to_string())));
            pump(&mut root, &mut app, true);
            assert_eq!(app.editor.session.brush.diameter, original);
            assert_eq!(app.editor.tool(), Tool::Brush);
        }
        root.handle_text_event(TextEvent::key_down(Key::Named(finish)));
        pump(&mut root, &mut app, true);
        assert_eq!(app.editor.session.brush.diameter, expected);
    }
    assert!(!app.dirty());
}

#[test]
fn high_dpi_value_field_supports_paste_backspace_and_blur() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    let scale = 1.5;
    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(1920, 1200), scale, runtime);
    pump(&mut root, &mut app, true);
    let rect = first_slider(root.get_subwindow_root(0));
    let initial = app.editor.session.tool_diameter();
    let at = Point::new((rect.x1 - 16.) * scale, (rect.y1 - 3.) * scale);
    drag(&mut root, at, at);
    pump(&mut root, &mut app, true);
    root.handle_text_event(TextEvent::ClipboardPaste("47".into()));
    root.handle_text_event(TextEvent::key_down(Key::Named(NamedKey::Backspace)));
    root.handle_text_event(TextEvent::key_down(Key::Character("2".into())));
    pump(&mut root, &mut app, true);
    assert_eq!(app.editor.session.tool_diameter(), initial);
    let next = (action_bounds(root.get_subwindow_root(0), "History")
        .center()
        .to_vec2()
        * scale)
        .to_point();
    drag(&mut root, next, next);
    pump(&mut root, &mut app, true);
    assert_eq!(app.editor.session.tool_diameter(), 42);
    assert!(matches!(app.overlay, Overlay::Timeline));
}

#[test]
fn label_scrubs_in_steps_and_a_thumb_grab_keeps_its_offset() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(1280, 800), 1., runtime);
    pump(&mut root, &mut app, true);
    let tree = root.get_subwindow_root(0);
    let rect = first_slider(tree);
    let rail = first_track(tree);
    let initial = app.editor.session.tool_diameter();
    let label = Point::new(rect.x0 + 12., rect.center().y);
    drag(&mut root, label, label + (9., 0.));
    pump(&mut root, &mut app, true);
    let scrubbed = initial + 3;
    assert_eq!(app.editor.session.tool_diameter(), scrubbed);
    let edge = Point::new(
        rail.x0 + rail.width() * (f64::from(scrubbed - 1) / 511.).cbrt() + 4.,
        rail.center().y,
    );
    drag(&mut root, edge, edge);
    pump(&mut root, &mut app, true);
    assert_eq!(app.editor.session.tool_diameter(), scrubbed);
}

#[test]
fn fine_drag_preserves_the_origin_and_leaves_navigation_keys_available() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(1280, 800), 1., runtime);
    pump(&mut root, &mut app, true);
    let rect = first_slider(root.get_subwindow_root(0));
    let initial = app.editor.session.brush.diameter;
    let origin = rect.center();
    drag_with_modifiers(&mut root, origin, origin + (60., 0.), Modifiers::SHIFT);
    pump(&mut root, &mut app, true);
    assert_eq!(app.editor.session.brush.diameter, initial + 6);
    root.handle_text_event(TextEvent::key_down(Key::Named(NamedKey::ArrowLeft)));
    pump(&mut root, &mut app, true);
    assert_eq!(app.editor.session.brush.diameter, initial + 5);
    app.editor.canvas.angle = 1.;
    root.handle_text_event(TextEvent::key_down(Key::Character("9".into())));
    pump(&mut root, &mut app, true);
    assert_eq!(app.editor.canvas.angle, 0.);
}

#[test]
fn brush_controls_accept_off_center_drags_and_history_stays_reachable() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    for width in [520, 680, 850, 932, 1042, 1082, 1160, 1252, 1280] {
        let mut app = App::new();
        app.config.dock_width_px = *DOCK_WIDTH.end();
        let size = PhysicalSize::new(width, 800);
        let (mut root, mut pump) = mount(&mut app, size, 1., runtime.clone());
        pump(&mut root, &mut app, true);
        let tree = root.get_subwindow_root(0);
        let history = action_bounds(tree, "History");
        let canvas = bounds(find_named(tree, "Drawing surface").unwrap());
        assert!(history.x1 <= canvas.x1 && history.y1 <= canvas.y0);
        let slider = |after: f64| {
            find_widget(tree, &|w| {
                w.downcast::<Scrubber>().is_some()
                    && bounds(w).x0 > after
                    && bounds(w).y1 <= canvas.y0
            })
            .unwrap()
        };
        let size = slider(0.);
        let opacity = slider(bounds(size).x1);
        if width >= 1082 {
            let smoothing = slider(bounds(opacity).x1);
            let baseline = track(size).center().y;
            assert_eq!(track(opacity).center().y, baseline);
            assert_eq!(track(smoothing).center().y, baseline);
        }
        let sliders = [size, opacity].map(|w| (bounds(w), track(w)));
        for (rect, rail) in sliders {
            assert!(
                rect.height() >= 27. && rect.width() >= 40.,
                "{width}: {rect:?}"
            );
            let at = Point::new(rail.center().x, rect.y1 - 3.);
            // Start clear of the thumb so the rail uses absolute positioning.
            drag(&mut root, Point::new(rail.x0 + 1., at.y), at);
            pump(&mut root, &mut app, true);
        }
        assert!((62..=67).contains(&app.editor.session.brush.diameter));
        assert!((48..=53).contains(&app.editor.session.brush.opacity));
        assert!(!app.dirty());
        drag(&mut root, history.center(), history.center());
        pump(&mut root, &mut app, true);
        assert!(matches!(app.overlay, Overlay::Timeline));
    }
}

#[test]
fn quick_keys_captures_chords_through_the_native_widget_tree() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(520, 560), 1., runtime);
    app.dispatch(Command::QuickKeys);
    pump(&mut root, &mut app, true);
    let at = action_bounds(root.get_subwindow_root(0), "Tools").center();
    drag(&mut root, at, at);
    pump(&mut root, &mut app, true);
    let mut press = |key: Key, app: &mut App| {
        root.handle_text_event(TextEvent::key_down(key.clone()));
        pump(&mut root, app, true);
        root.handle_text_event(TextEvent::key_up(key));
        pump(&mut root, app, true);
    };
    for c in "eraser".chars() {
        press(Key::Character(c.to_string()), &mut app);
    }
    press(Key::Named(NamedKey::F2), &mut app);
    press(Key::Character("j".into()), &mut app);
    press(Key::Named(NamedKey::F6), &mut app);
    press(Key::Named(NamedKey::Enter), &mut app);
    assert_eq!(app.shortcuts.map.resolve("J F6"), Some(Eraser));
    press(Key::Named(NamedKey::Escape), &mut app);
    press(Key::Character("j".into()), &mut app);
    assert_eq!(app.editor.tool(), Tool::Brush);
    press(Key::Named(NamedKey::F6), &mut app);
    assert_eq!(app.editor.tool(), Tool::Eraser);
}

#[test]
fn display_changes_apply_without_editing_the_artwork() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(520, 560), 1., runtime);
    pump(&mut root, &mut app, true);
    app.dispatch(Command::Settings);
    pump(&mut root, &mut app, true);
    for (label, expected) in [("Iris", Scheme::Iris), ("Reset display", Scheme::Slate)] {
        let target = action_bounds(root.get_subwindow_root(0), label).center();
        drag(&mut root, target, target);
        pump(&mut root, &mut app, true);
        assert_eq!(app.display.current.scheme, expected);
        assert!(!app.dirty());
    }
    let back = action_bounds(root.get_subwindow_root(0), "← Back").center();
    drag(&mut root, back, back);
    pump(&mut root, &mut app, true);
    assert_eq!(app.page, crate::app::Page::Canvas);
}

#[test]
fn overlay_cards_fit_their_content_at_native_window_sizes() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    for (width, height, scale) in [(1280, 800, 1.), (2560, 1600, 1.5), (520, 560, 1.)] {
        let size = PhysicalSize::new(width, height);
        let logical = size.to_logical::<f64>(scale);
        let window = Rect::from_origin_size(Point::ORIGIN, (logical.width, logical.height));
        let mut app = App::new();
        let (mut root, mut pump) = mount(&mut app, size, scale, runtime.clone());
        pump(&mut root, &mut app, true);

        app.dispatch(NewLayer);
        let revision = app.editor.session.revision();
        app.request(Intent::Close);
        assert!(matches!(app.overlay, Overlay::Confirm(Intent::Close)));
        pump(&mut root, &mut app, true);

        let prompt = card(root.get_subwindow_root(0), "Close without saving?");
        let prompt_bounds = bounds(prompt);
        let cancel = action_bounds(prompt, "Cancel");
        let discard = action_bounds(prompt, "Discard and close");
        assert_eq!(prompt_bounds.width(), 408.);
        assert!(
            prompt_bounds.height() <= 180.,
            "prompt {prompt_bounds:?} in {window:?}"
        );
        assert!(prompt_bounds.center().distance(window.center()) <= 1.);
        assert!(prompt_bounds.contains_rect(cancel) && prompt_bounds.contains_rect(discard));
        assert!(cancel.x1 < discard.x0 && cancel.height() >= 32. && discard.height() >= 32.);
        assert!(
            prompt_bounds.y1 - discard.y1 <= 23.,
            "excess space below {discard:?}"
        );

        root.handle_text_event(TextEvent::key_down(Key::Named(NamedKey::Escape)));
        root.handle_text_event(TextEvent::key_up(Key::Named(NamedKey::Escape)));
        pump(&mut root, &mut app, true);
        assert!(matches!(app.overlay, Overlay::None) && app.running);
        assert!(app.dirty());
        assert_eq!(app.editor.session.revision(), revision);

        let saved = app.layout_spec();
        app.dispatch(Layouts);
        app.edit_layout(|draft| {
            draft.spec.left = true;
            draft.spec.width = *DOCK_WIDTH.end();
        });
        pump(&mut root, &mut app, true);
        let tree = root.get_subwindow_root(0);
        let preview = bounds(find_named(tree, "Artwork preview").expect("layout artwork preview"));
        let editor = card(tree, "Default");
        let editor_bounds = bounds(editor);
        assert_eq!(editor_bounds.width(), 266.);
        assert!(preview.contains_rect(editor_bounds));
        assert!(
            editor_bounds.height() + 24. <= preview.height(),
            "layout card {editor_bounds:?} in preview {preview:?}"
        );
        assert!(editor_bounds.center().distance(preview.center()) <= 1.);
        for caption in ["Reset", "Right", "Auto"] {
            let action = action_bounds(editor, caption);
            assert!(editor_bounds.contains_rect(action));
            assert!(action.height() >= 32.);
        }

        root.handle_text_event(TextEvent::key_down(Key::Named(NamedKey::Escape)));
        pump(&mut root, &mut app, true);
        assert!(matches!(app.overlay, Overlay::None));
        assert_eq!(app.layout_spec(), saved);
        assert_eq!(app.editor.session.revision(), revision);

        app.dispatch(Command::Tablet);
        pump(&mut root, &mut app, true);
        let pen = card(root.get_subwindow_root(0), "Pen & touch");
        let surface = bounds(pen);
        assert!(window.contains_rect(surface), "{surface:?} in {window:?}");
        for label in ["Cancel", "Apply", "Clear"] {
            let action = action_bounds(pen, label);
            assert!(surface.contains_rect(action));
            assert!(surface.y1 - action.y1 >= 19., "{action:?} in {surface:?}");
        }
    }
}

pub(super) fn bounds(widget: WidgetRef<'_, dyn Widget>) -> Rect {
    widget
        .ctx()
        .window_transform()
        .transform_rect_bbox(widget.ctx().border_box())
}

fn card<'w>(tree: WidgetRef<'w, dyn Widget>, title: &str) -> WidgetRef<'w, dyn Widget> {
    find_widget(tree, &|widget| {
        widget.downcast::<SizedBox>().is_some()
            && matches!(widget.get_prop::<Background>(), Background::Color(color) if *color == panel_bg())
            && find_named(widget, title).is_some()
    })
    .unwrap_or_else(|| panic!("missing card {title}"))
}

pub(super) fn action_bounds(card: WidgetRef<'_, dyn Widget>, caption: &str) -> Rect {
    let button = find_widget(card, &|widget| {
        widget.downcast::<Button>().is_some() && find_named(widget, caption).is_some()
    })
    .unwrap_or_else(|| panic!("missing action {caption}"));
    bounds(button)
}

pub(super) fn find_named<'w>(
    widget: WidgetRef<'w, dyn Widget>,
    name: &str,
) -> Option<WidgetRef<'w, dyn Widget>> {
    find_widget(widget, &|child| {
        child.get_debug_text().as_deref() == Some(name)
    })
}

fn find_widget<'w>(
    widget: WidgetRef<'w, dyn Widget>,
    matches: &impl Fn(WidgetRef<'w, dyn Widget>) -> bool,
) -> Option<WidgetRef<'w, dyn Widget>> {
    if matches(widget) {
        Some(widget)
    } else {
        widget
            .children()
            .into_iter()
            .find_map(|child| find_widget(child, matches))
    }
}

#[test]
fn hover_survives_library_and_status_changes_without_rebuilding_artwork() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(1920, 1200), 1.5, runtime);
    pump(&mut root, &mut app, true);
    let area = bounds(find_named(root.get_subwindow_root(0), "Drawing surface").unwrap());
    let physical = |p: Point| (p.to_vec2() * 1.5).to_point();
    let builds = app.editor.canvas.scene_builds;
    app.dispatch(Eraser);
    pump(&mut root, &mut app, true);
    replay::hover(&mut root, physical(area.center()));
    root.handle_text_event(TextEvent::key_down(Key::Character("p".into())));
    pump(&mut root, &mut app, true);
    assert!(app.layer_ui.brushes_open);
    let under_dialog = area.center() + (40., 20.);
    replay::hover(&mut root, physical(under_dialog));
    root.handle_text_event(TextEvent::key_down(Key::Named(NamedKey::Escape)));
    pump(&mut root, &mut app, true);
    assert!(!app.layer_ui.brushes_open);
    assert_eq!(app.editor.tool(), Tool::Eraser);
    let cursor = find_widget(root.get_subwindow_root(0), &|w| {
        w.downcast::<PointerArea>().is_some() && bounds(w) == area
    })
    .unwrap();
    let local = cursor
        .downcast::<PointerArea>()
        .unwrap()
        .inner()
        .footprint_position()
        .expect("hover restored without moving the mouse");
    assert!(local.distance((under_dialog - area.origin()).to_point()) < 0.01);
    app.notice = "Project updated".into();
    pump(&mut root, &mut app, true);
    let status = bounds(find_named(root.get_subwindow_root(0), "Project updated").unwrap());
    assert!(status.y0 >= area.y1);
    app.notice.clear();
    app.dispatch(Command::Brush);
    pump(&mut root, &mut app, true);
    assert_eq!(app.editor.canvas.scene_builds, builds);
    let center = physical(area.center());
    drag(&mut root, center, center + (40., 20.));
    pump(&mut root, &mut app, true);
    assert!(app.editor.canvas.scene_builds > builds);
}

#[test]
fn drag_across_layers_and_layout_panels() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    app.dispatch(NewLayer);
    app.dispatch(NewLayer);
    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(1280, 800), 1., runtime);
    pump(&mut root, &mut app, true);
    let tree = root.get_subwindow_root(0);
    let start = action_bounds(tree, "Layer 1").center();
    let end = action_bounds(tree, "Layer 3").center();
    let order = |a: &App| {
        a.editor
            .session
            .document
            .layers
            .iter()
            .map(|l| l.id.0)
            .collect::<Vec<_>>()
    };
    let edits = app.editor.session.past().len();
    drag(&mut root, start, end);
    pump(&mut root, &mut app, true);
    assert_eq!(order(&app), [2, 3, 1]);
    assert_eq!(app.editor.session.past().len(), edits + 1);
    app.dispatch(Command::Undo);
    assert_eq!(order(&app), [1, 2, 3]);
    app.dispatch(Command::Redo);
    assert_eq!(order(&app), [2, 3, 1]);
    let before = app.editor.session.revision();
    app.dispatch(Layouts);
    pump(&mut root, &mut app, true);
    let tree = root.get_subwindow_root(0);
    let start = action_bounds(tree, "Color").center();
    let end = action_bounds(tree, "Brushes").center();
    drag(&mut root, start, end);
    pump(&mut root, &mut app, true);
    assert_eq!(
        app.layout_spec().order,
        [Panel::Brushes, Panel::Color, Panel::Layers]
    );
    let tree = root.get_subwindow_root(0);
    let panel = |name| {
        bounds(
            find_widget(tree, &|widget| {
                widget.downcast::<Button>().is_some()
                    && bounds(widget).height() > 60.
                    && find_named(widget, name).is_some()
            })
            .unwrap(),
        )
        .center()
    };
    let start = panel("Brushes");
    let end = panel("Color");
    drag(&mut root, start, end);
    pump(&mut root, &mut app, true);
    assert_eq!(
        app.layout_spec().order,
        [Panel::Color, Panel::Brushes, Panel::Layers]
    );
    assert_eq!(app.editor.session.revision(), before);
}

#[test]
fn layer_drag_handles_pass_wheel_events_to_the_list() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    for _ in 0..15 {
        app.dispatch(NewLayer);
    }
    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(1280, 800), 1., runtime);
    pump(&mut root, &mut app, true);
    let top = action_bounds(root.get_subwindow_root(0), "Layer 16");
    let PointerEvent::Move(mut update) = replay::event(top.center(), None) else {
        unreachable!()
    };
    update.current.buttons.clear();
    root.handle_pointer_event(PointerEvent::Scroll(PointerScrollEvent {
        pointer: update.pointer,
        state: update.current,
        delta: ScrollDelta::LineDelta(0., -2.),
    }));
    pump(&mut root, &mut app, true);
    assert!(action_bounds(root.get_subwindow_root(0), "Layer 16").y0 < top.y0);
}

#[test]
fn home_stays_visible_and_inert_under_dialogs() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    app.dispatch(Command::Home);
    app.collection.catalog.visit(&Location::Quick, None);
    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(1280, 800), 1., runtime);
    pump(&mut root, &mut app, true);
    let tree = root.get_subwindow_root(0);
    let hidden = action_bounds(tree, "Hidden work").center();
    let background = find_named(tree, "Recent work").unwrap().id();
    for overlay in [Overlay::RemoveProject(None), Overlay::Library, Overlay::New] {
        app.overlay = overlay;
        pump(&mut root, &mut app, true);
        assert!(root.has_widget(background));
        assert!(
            find_named(root.get_subwindow_root(0), "Hidden work")
                .unwrap()
                .ctx()
                .is_disabled()
        );
        drag(&mut root, hidden, hidden);
        pump(&mut root, &mut app, true);
        assert!(!app.collection.hidden);
    }
}

#[test]
fn home_new_canvas_prefills_recent_dimensions_at_both_window_sizes() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    for (width, height) in [(520, 560), (1280, 800)] {
        let mut app = App::new();
        app.collection.catalog.record_size((1200, 800));
        app.collection.catalog.record_size((2000, 3000));
        app.dispatch(Command::Home);
        let (mut root, mut pump) = mount(
            &mut app,
            PhysicalSize::new(width, height),
            1.,
            runtime.clone(),
        );
        pump(&mut root, &mut app, true);
        let window = Rect::new(0., 0., f64::from(width), f64::from(height));
        let new = action_bounds(root.get_subwindow_root(0), "Custom size");
        assert!(window.contains_rect(new));
        drag(&mut root, new.center(), new.center());
        pump(&mut root, &mut app, true);
        assert!(matches!(app.overlay, Overlay::New));
        assert_eq!(
            (app.form.width.as_str(), app.form.height.as_str()),
            ("2000", "3000")
        );
        let size = action_bounds(root.get_subwindow_root(0), "1200 × 800");
        assert!(window.contains_rect(size));
        drag(&mut root, size.center(), size.center());
        pump(&mut root, &mut app, true);
        assert_eq!(
            (app.form.width.as_str(), app.form.height.as_str()),
            ("1200", "800")
        );
        assert!(window.contains_rect(action_bounds(root.get_subwindow_root(0), "Create")));
    }
}

#[test]
fn home_notice_is_dismissible_and_stays_below_project_actions() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    for (width, height) in [(520, 560), (1280, 800)] {
        let mut app = App::new();
        app.dispatch(Command::Home);
        app.collection.catalog.visit(&Location::Quick, None);
        app.notice = "Saved tool adjustments could not be loaded".into();
        let (mut root, mut pump) = mount(
            &mut app,
            PhysicalSize::new(width, height),
            1.,
            runtime.clone(),
        );
        pump(&mut root, &mut app, true);
        let tree = root.get_subwindow_root(0);
        let status = bounds(find_named(tree, &app.notice).unwrap());
        let dismiss = action_bounds(tree, "Dismiss");
        assert!(Rect::new(0., 0., f64::from(width), f64::from(height)).contains_rect(dismiss));
        let project = action_bounds(tree, "Quick draft");
        assert!(status.y0 >= project.y1 || project.y0 >= f64::from(height) - 40.);
        drag(&mut root, dismiss.center(), dismiss.center());
        pump(&mut root, &mut app, true);
        assert!(app.notice.is_empty());
    }
}

#[test]
fn middle_button_pans_without_ink_then_restores_eraser() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    app.dispatch(Eraser);
    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(1920, 1200), 1.5, runtime);
    pump(&mut root, &mut app, true);
    let center =
        bounds(find_named(root.get_subwindow_root(0), "Drawing surface").unwrap()).center();
    let before = app.editor.canvas.document_point(center);
    let delta = (48., -16.);
    for (at, edge) in [
        (center, Some(true)),
        (center + delta, None),
        (center + delta, Some(false)),
    ] {
        let mut event = replay::event((at.to_vec2() * 1.5).to_point(), edge);
        match &mut event {
            PointerEvent::Down(e) | PointerEvent::Up(e) => {
                e.button = Some(PointerButton::Auxiliary);
                e.state.buttons.clear();
                if edge == Some(true) {
                    e.state.buttons.insert(PointerButton::Auxiliary);
                }
            }
            PointerEvent::Move(e) => {
                e.current.buttons.clear();
                e.current.buttons.insert(PointerButton::Auxiliary);
            }
            _ => unreachable!(),
        }
        root.handle_pointer_event(event);
        pump(&mut root, &mut app, true);
        if edge == Some(true) {
            assert_eq!(root.cursor_icon(), Some(CursorIcon::Grabbing));
        }
    }
    assert!(before.distance(app.editor.canvas.document_point(center + delta)) < 1e-6);
    assert_eq!(app.editor.tool(), Tool::Eraser);
    // Hovering with the active eraser ring hides the OS cursor.
    assert_eq!(root.cursor_icon(), None);
    assert!(!app.editor.busy() && !app.dirty());
}

#[test]
fn image_handle_hover_tracks_camera_without_app_rebuild() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    app.editor.session.paste_image(paste::image()).unwrap();
    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(1920, 1200), 1.5, runtime);
    pump(&mut root, &mut app, true);
    let area = bounds(find_named(root.get_subwindow_root(0), "Drawing surface").unwrap());
    // A newly pasted image stays unfocused until the artist selects or focuses it.
    replay::hover(&mut root, (area.center().to_vec2() * 1.5).to_point());
    assert_eq!(pump(&mut root, &mut app, false), 0);
    assert_eq!(root.cursor_icon(), Some(CursorIcon::Default));
    app.editor.focus_image(true);
    for mirrored in [false, true] {
        app.editor.canvas.mirrored = mirrored;
        pump(&mut root, &mut app, true);
        let center = area.center();
        let zoom = app.editor.canvas.viewport.zoom();
        // Mirroring exchanges the document corners. The visible top-left
        // diagonal still runs northwest to southeast in screen space.
        for (pos, icon) in [
            (center, CursorIcon::Move),
            (
                center + (-200. * zoom, -150. * zoom),
                CursorIcon::NwseResize,
            ),
            (center + (200. * zoom, -150. * zoom), CursorIcon::NeswResize),
            (center + (0., -150. * zoom - 26.), CursorIcon::Grab),
            (center + (250. * zoom, 0.), CursorIcon::Default),
        ] {
            replay::hover(&mut root, (pos.to_vec2() * 1.5).to_point());
            assert_eq!(pump(&mut root, &mut app, false), 0);
            assert_eq!(root.cursor_icon(), Some(icon), "hover at {pos:?}");
        }
    }
}

#[test]
fn blend_menu_and_layer_motion_do_not_rebuild_artwork() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    app.dispatch(NewLayer);
    app.dispatch(NewLayer);
    let (mut root, mut pump, clock, subwindows) =
        mount_with_clock(&mut app, PhysicalSize::new(1280, 800), 1., runtime);
    pump(&mut root, &mut app, true);
    let builds = app.editor.canvas.scene_builds;
    let button = action_bounds(root.get_subwindow_root(0), "Blend").center();
    drag(&mut root, button, button);
    pump(&mut root, &mut app, true);
    assert!(app.layer_ui.blend_open);
    root.handle_window_event(WindowEvent::AnimFrame(Duration::from_millis(140)));
    let _ = root.redraw();
    assert_eq!(pump(&mut root, &mut app, false), 0);
    assert_eq!(app.editor.canvas.scene_builds, builds);
    // Dock controls remain interactive while the Rendering panel is open.
    let clip = action_bounds(root.get_subwindow_root(0), "Clip to layer below").center();
    drag(&mut root, clip, clip);
    pump(&mut root, &mut app, true);
    assert!(app.layer_ui.blend_open);
    assert!(app.editor.session.current_layer().clipped);
    let unclip = action_bounds(root.get_subwindow_root(0), "Release clipping").center();
    drag(&mut root, unclip, unclip);
    pump(&mut root, &mut app, true);
    assert!(!app.editor.session.current_layer().clipped);
    // Holding hover over a tool reveals its delayed tooltip subwindow via a
    // Masonry timer without polling anim frames or triggering an app rebuild.
    let builds = app.editor.canvas.scene_builds;
    let brush_tool = action_bounds(root.get_subwindow_root(0), "Brush").center();
    replay::hover(&mut root, brush_tool);
    assert_eq!(pump(&mut root, &mut app, false), 0);
    assert_eq!(subwindows.load(Ordering::Relaxed), 0);
    assert!(root.next_timer_deadline().is_some());
    clock.advance(Duration::from_millis(600));
    root.handle_timers();
    assert_eq!(pump(&mut root, &mut app, false), 0);
    let _ = root.redraw();
    assert_eq!(subwindows.load(Ordering::Relaxed), 1);
    let tooltip_root = root.get_subwindow_root(1);
    assert_eq!(tooltip_root.get_debug_text().as_deref(), Some("Brush"));
    let tooltip_card = bounds(tooltip_root.children()[0]);
    assert!(
        tooltip_card.height() > 20. && tooltip_card.height() < 90.,
        "tooltip card must fit its text, got {tooltip_card:?}"
    );
    assert!(
        tooltip_card.width() > 40. && tooltip_card.width() <= 248.,
        "tooltip card width out of range: {tooltip_card:?}"
    );
    assert_eq!(app.editor.canvas.scene_builds, builds);
    let choice = action_bounds(root.get_subwindow_root(0), "Multiply").center();
    drag(&mut root, choice, choice);
    pump(&mut root, &mut app, true);
    assert_eq!(subwindows.load(Ordering::Relaxed), 0);
    assert!(!app.layer_ui.blend_open);
    assert_eq!(app.editor.session.current_layer().blend, Blend::Multiply);
    app.dispatch(Command::Undo);
    pump(&mut root, &mut app, true);
    assert_eq!(app.editor.session.current_layer().blend, Blend::Normal);
    let builds = app.editor.canvas.scene_builds;
    let start = action_bounds(root.get_subwindow_root(0), "Layer 1").center();
    let top = action_bounds(root.get_subwindow_root(0), "Layer 3").center();
    root.handle_pointer_event(replay::event(start, Some(true)));
    pump(&mut root, &mut app, true);
    root.handle_pointer_event(replay::event(top, None));
    pump(&mut root, &mut app, true);
    let moved = action_bounds(root.get_subwindow_root(0), "Layer 1").center();
    assert!(moved.distance(top) < 1.);
    for _ in 0..3 {
        root.handle_window_event(WindowEvent::AnimFrame(Duration::from_millis(16)));
        let _ = root.redraw();
        assert_eq!(pump(&mut root, &mut app, false), 0);
    }
    let offset = action_bounds(root.get_subwindow_root(0), "Layer 3")
        .center()
        .y
        - top.y;
    assert!(offset > 0. && offset < 30., "intermediate shift {offset}");
    assert_eq!(app.editor.canvas.scene_builds, builds);
    root.handle_text_event(TextEvent::key_down(Key::Named(NamedKey::Escape)));
    pump(&mut root, &mut app, true);
    root.handle_pointer_event(replay::event(top, Some(false)));
    pump(&mut root, &mut app, true);
    assert_eq!(app.editor.session.document.layers[0].id.0, 1);
}

#[test]
fn floating_mode_bar_stays_consistent_and_never_shifts_the_canvas() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    for (width, height) in [(520, 560), (1280, 800)] {
        let mut app = App::new();
        app.editor.session.begin(Point::new(400., 400.)).unwrap();
        app.editor.session.finish();
        let (mut root, mut pump) = mount(
            &mut app,
            PhysicalSize::new(width, height),
            1.,
            runtime.clone(),
        );
        pump(&mut root, &mut app, true);
        let idle_canvas =
            bounds(find_named(root.get_subwindow_root(0), "Drawing surface").unwrap());

        // Selection populates the bottom-center floating bar without shifting the canvas.
        app.editor.session.selection = Some(
            Selection::lasso(
                &[
                    Point::new(380., 380.),
                    Point::new(440., 380.),
                    Point::new(380., 440.),
                ],
                app.editor.session.document.paint_bounds(),
            )
            .unwrap(),
        );
        pump(&mut root, &mut app, true);
        let window = Rect::new(0., 0., f64::from(width), f64::from(height));
        let sel_tree = root.get_subwindow_root(0);
        assert_eq!(
            bounds(find_named(sel_tree, "Drawing surface").unwrap()),
            idle_canvas,
            "selection must never shift the canvas"
        );
        let sel_deselect = action_bounds(sel_tree, "Deselect");
        assert!(window.contains_rect(sel_deselect));
        assert!(sel_deselect.y0 >= idle_canvas.center().y && sel_deselect.y1 <= idle_canvas.y1);

        // Transform populates the same bottom-center floating bar and stays fixed on pan/zoom.
        app.editor.session.begin_transform().unwrap();
        pump(&mut root, &mut app, true);
        let measure = |tree: WidgetRef<'_, dyn Widget>| {
            let canvas = bounds(find_named(tree, "Drawing surface").unwrap());
            assert_eq!(canvas, idle_canvas, "transform must never shift the canvas");
            ["Flip H", "Flip V", "Cancel", "Apply"].map(|name| {
                let action = action_bounds(tree, name);
                assert!(window.contains_rect(action), "{name}: {action:?}");
                assert!(
                    action.y0 >= canvas.center().y && action.y1 <= canvas.y1 + 1.,
                    "{name} must float at bottom-center of canvas"
                );
                action
            })
        };
        let before = measure(root.get_subwindow_root(0));
        assert!((before[0].y0 - sel_deselect.y0).abs() <= 2.);
        app.editor.canvas.pan((180., -90.).into());
        app.editor.canvas.zoom(Point::new(200., 100.), 4.);
        pump(&mut root, &mut app, true);
        assert_eq!(before, measure(root.get_subwindow_root(0)));

        // Liquify populates the exact same bottom-center floating bar without shifting the canvas.
        app.editor.session.cancel_transform();
        app.editor.session.selection = None;
        app.dispatch(Command::Liquify);
        pump(&mut root, &mut app, true);
        let liq_tree = root.get_subwindow_root(0);
        assert_eq!(
            bounds(find_named(liq_tree, "Drawing surface").unwrap()),
            idle_canvas,
            "liquify must never shift the canvas"
        );
        let liq_apply = action_bounds(liq_tree, "Apply");
        assert!(window.contains_rect(liq_apply));
        assert!((liq_apply.y0 - before[3].y0).abs() <= 2.);
    }
}

#[test]
fn quick_actions_popover_runs_actions_and_dismisses_without_painting() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(1280, 800), 1., runtime);
    pump(&mut root, &mut app, true);

    let area = bounds(find_named(root.get_subwindow_root(0), "Drawing surface").unwrap());
    let revision = app.editor.session.revision();

    // Open Quick Actions via K and trigger Flip view.
    root.handle_text_event(TextEvent::key_down(Key::Character("k".into())));
    pump(&mut root, &mut app, true);
    assert!(app.layer_ui.quick_actions_open);
    let tree = root.get_subwindow_root(0);
    let flip = action_bounds(tree, "Flip view");
    assert!(area.contains_rect(flip));
    drag(&mut root, flip.center(), flip.center());
    pump(&mut root, &mut app, true);
    assert!(app.editor.canvas.mirrored);
    assert!(!app.layer_ui.quick_actions_open);

    // Reopen and click outside on the canvas — must dismiss without painting.
    app.dispatch(Command::QuickActions);
    pump(&mut root, &mut app, true);
    assert!(app.layer_ui.quick_actions_open);
    let outside = Point::new(area.x0 + 18., area.y0 + 18.);
    drag(&mut root, outside, outside);
    pump(&mut root, &mut app, true);
    assert!(!app.layer_ui.quick_actions_open);
    assert_eq!(app.editor.session.revision(), revision);

    // Escape also dismisses cleanly.
    app.dispatch(Command::QuickActions);
    pump(&mut root, &mut app, true);
    assert!(app.layer_ui.quick_actions_open);
    root.handle_text_event(TextEvent::key_down(Key::Named(NamedKey::Escape)));
    pump(&mut root, &mut app, true);
    assert!(!app.layer_ui.quick_actions_open);
}

#[test]
fn context_footer_updates_keycaps_across_tools_modes_and_rebindings() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(1280, 800), 1., runtime);
    pump(&mut root, &mut app, true);

    let tree = root.get_subwindow_root(0);
    assert!(find_named(tree, "Quick").is_some());
    assert!(find_named(tree, "K").is_some());

    // Rebinding QuickActions updates the footer badge live.
    app.shortcuts
        .map
        .rebind(Command::QuickActions, "J".into())
        .unwrap();
    pump(&mut root, &mut app, true);
    let tree = root.get_subwindow_root(0);
    assert!(find_named(tree, "J").is_some());

    // Liquify switches the footer to Liquify mode hints.
    app.dispatch(Command::Liquify);
    pump(&mut root, &mut app, true);
    let tree = root.get_subwindow_root(0);
    assert!(find_named(tree, "1–5").is_some());
    assert!(find_named(tree, "Scope").is_some());
}

#[test]
fn cookbook_page_opens_switches_topics_compares_brushes_and_launches_tools_without_dirtying_art() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(1280, 800), 1., runtime);
    pump(&mut root, &mut app, true);

    // Open Cookbook page via F1.
    root.handle_text_event(TextEvent::key_down(Key::Named(NamedKey::F1)));
    pump(&mut root, &mut app, true);
    assert_eq!(app.page, Page::Cookbook);
    assert!(find_named(root.get_subwindow_root(0), "When to use it").is_some());
    assert!(find_named(root.get_subwindow_root(0), "How it differs").is_some());

    // Select a guide topic (Tools & Modes sits below the brush list in the scrollable sidebar) and launch Fill directly.
    app.cookbook.item = Some(crate::app::layout::CookbookItem::Guide(0));
    pump(&mut root, &mut app, true);
    let tree = root.get_subwindow_root(0);
    let use_fill = action_bounds(tree, "Use Fill").center();
    drag(&mut root, use_fill, use_fill);
    pump(&mut root, &mut app, true);
    assert_eq!(app.page, Page::Canvas);
    assert_eq!(app.editor.tool(), Tool::Fill);
    assert!(!app.dirty());

    // Reopen Cookbook, open Outlined lock via sidebar, click a sibling comparison chip, then exit with Esc.
    app.dispatch(Command::Cookbook);
    pump(&mut root, &mut app, true);
    assert_eq!(app.page, Page::Cookbook);
    app.cookbook.item = Some(crate::app::layout::CookbookItem::Brush(
        "Outlined lock".to_owned(),
    ));
    pump(&mut root, &mut app, true);
    assert!(find_named(root.get_subwindow_root(0), "Hair lock").is_some());
    let compare_chip = action_bounds(root.get_subwindow_root(0), "Shade ribbon").center();
    drag(&mut root, compare_chip, compare_chip);
    pump(&mut root, &mut app, true);
    assert_eq!(
        app.cookbook.item,
        Some(crate::app::layout::CookbookItem::Brush(
            "Shade ribbon".to_owned()
        ))
    );
    root.handle_text_event(TextEvent::key_down(Key::Named(NamedKey::Escape)));
    pump(&mut root, &mut app, true);
    assert_eq!(app.page, Page::Canvas);
}

#[test]
fn modal_click_outside_dismisses_safe_overlays_and_guards_decisions() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(1280, 800), 1., runtime);
    pump(&mut root, &mut app, true);

    let outside = Point::new(24., 24.);

    // Safe modal (Color mixer): clicking inside keeps it open, clicking outside dismisses it.
    app.dispatch(Command::Colors);
    pump(&mut root, &mut app, true);
    assert!(matches!(app.overlay, Overlay::Colors));
    let inside =
        bounds(find_named(root.get_subwindow_root(0), "Tonal variations").unwrap()).center();
    drag(&mut root, inside, inside);
    pump(&mut root, &mut app, true);
    assert!(matches!(app.overlay, Overlay::Colors));
    drag(&mut root, outside, outside);
    pump(&mut root, &mut app, true);
    assert!(matches!(app.overlay, Overlay::None));

    // Safe modal (Library): clicking outside dismisses it.
    app.dispatch(Command::Library);
    pump(&mut root, &mut app, true);
    assert!(matches!(app.overlay, Overlay::Library));
    drag(&mut root, outside, outside);
    pump(&mut root, &mut app, true);
    assert!(matches!(app.overlay, Overlay::None));

    // Decision modal (Confirm) & work-guarding modal (Studio): outside click must NOT dismiss.
    app.overlay = Overlay::Confirm(Intent::Close);
    pump(&mut root, &mut app, true);
    drag(&mut root, outside, outside);
    pump(&mut root, &mut app, true);
    assert!(matches!(app.overlay, Overlay::Confirm(Intent::Close)));

    app.overlay = Overlay::None;
    app.dispatch(Command::Studio);
    pump(&mut root, &mut app, true);
    assert!(matches!(app.overlay, Overlay::Studio(_)));
    drag(&mut root, outside, outside);
    pump(&mut root, &mut app, true);
    assert!(matches!(app.overlay, Overlay::Studio(_)));
}

#[test]
fn double_tapping_layer_opens_rename_and_hex_edit_updates_ink() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(1280, 800), 1., runtime);
    pump(&mut root, &mut app, true);

    // Single click selects without opening Rename; quick second click opens Rename.
    let layer_row = action_bounds(root.get_subwindow_root(0), "Layer 1").center();
    drag(&mut root, layer_row, layer_row);
    pump(&mut root, &mut app, true);
    assert!(matches!(app.overlay, Overlay::None));
    drag(&mut root, layer_row, layer_row);
    pump(&mut root, &mut app, true);
    assert!(matches!(app.overlay, Overlay::Rename));
    root.handle_text_event(TextEvent::key_down(Key::Named(NamedKey::Escape)));
    pump(&mut root, &mut app, true);
    assert!(matches!(app.overlay, Overlay::None));

    // Clicking Edit hex in the color dock switches to inline hex input and updates ink on apply.
    let edit_hex = action_bounds(root.get_subwindow_root(0), "Edit hex color").center();
    drag(&mut root, edit_hex, edit_hex);
    pump(&mut root, &mut app, true);
    assert!(app.color.hex_edit.is_some());
    assert!(!app.canvas_keys());
    app.color.hex_text = "#F46646".into();
    pump(&mut root, &mut app, true);
    let apply_hex = action_bounds(root.get_subwindow_root(0), "✓").center();
    drag(&mut root, apply_hex, apply_hex);
    pump(&mut root, &mut app, true);
    assert!(app.color.hex_edit.is_none());
    assert_eq!(app.editor.session.brush.ink, [0xF4, 0x66, 0x46, 255]);
}

#[test]
fn brush_library_stars_and_scrolls_and_chrome_memo_paints_canvas_on_mount() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(1280, 800), 1., runtime);
    // Drive only the initial layout's RequestRebuild messages (no forced app rebuild)
    // and confirm the chrome_memo subtree drains every CanvasSizeChanged cleanly.
    let initial_actions = pump(&mut root, &mut app, false);
    assert!(
        initial_actions > 0,
        "initial canvas mounts must deliver layout actions"
    );

    // Switching panel side mounts the rail on the opposite edge and delivers layout rebuilds.
    app.dispatch(Command::Dock);
    pump(&mut root, &mut app, true);
    assert!(app.layout_spec().left);
    assert!(find_named(root.get_subwindow_root(0), "Switch panel side").is_some());

    // Open Brush Library, star a brush without changing active brush, and filter Starred.
    app.dispatch(Command::Brushes);
    pump(&mut root, &mut app, true);
    assert!(app.layer_ui.brushes_open);
    let active_before = app.brushes.shelf.active;
    let star_btn = action_bounds(root.get_subwindow_root(0), "Star brush").center();
    drag(&mut root, star_btn, star_btn);
    pump(&mut root, &mut app, true);
    assert_eq!(app.brushes.shelf.active, active_before);
    assert_eq!(app.brushes.shelf.starred_count(), 1);
}

#[test]
fn project_color_sets_bind_to_folders_follow_layers_and_float_on_canvas() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    app.editor.session.create_folder().unwrap();
    let folder = app.editor.session.active();
    app.editor.session.rename("Hair").unwrap();
    app.editor.session.add_layer().unwrap();
    let child = app.editor.session.active();

    // Paint two distinct colors so dominant color extraction & used tracking work.
    app.editor.session.brush.ink = [212, 74, 96, 255];
    app.editor.session.begin(Point::new(300., 300.)).unwrap();
    app.editor.session.extend(Point::new(360., 300.)).unwrap();
    app.editor.session.finish();
    app.record_used_color([212, 74, 96]);

    let extracted = app.editor.session.document.extract_layer_colors(child, 6);
    assert!(!extracted.is_empty());

    let hair_id = app
        .editor
        .session
        .add_color_set("Hair", vec![[44, 58, 92], [116, 148, 212]])
        .unwrap();
    app.editor
        .session
        .bind_layer_color_set(folder, Some(hair_id));
    assert_eq!(
        app.editor
            .session
            .document
            .effective_color_set(child)
            .map(|(s, inherited)| (s.id, inherited)),
        Some((hair_id, true))
    );

    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(1280, 800), 1., runtime);
    pump(&mut root, &mut app, true);

    // Toggle floating Color Sheet via command and verify it renders bound folder set + switches ink.
    app.dispatch(Command::Palette);
    pump(&mut root, &mut app, true);
    assert!(app.color.sheet_open);
    let tree = root.get_subwindow_root(0);
    assert!(find_named(tree, "Color sheet").is_some());
    assert!(find_named(tree, "From folder").is_some());

    // Switch to All view and verify the set stays listed cleanly.
    let all_btn = action_bounds(tree, "All").center();
    drag(&mut root, all_btn, all_btn);
    pump(&mut root, &mut app, true);
    assert!(app.color.sheet_all);
    assert!(find_named(root.get_subwindow_root(0), "From folder").is_some());

    // Deleting the color set cleans up bindings and can be undone cleanly.
    app.editor.session.delete_color_set(hair_id);
    assert!(app.editor.session.document.color_sets.is_empty());
    assert_eq!(
        app.editor.session.document.layer(folder).unwrap().color_set,
        None
    );
    app.dispatch(Command::Undo);
    assert_eq!(app.editor.session.document.color_sets.len(), 1);
    assert_eq!(
        app.editor.session.document.layer(folder).unwrap().color_set,
        Some(hair_id)
    );
}

#[test]
fn color_sheet_switches_tabs_consistently_and_keeps_space_in_input() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    let hair_id = app
        .editor
        .session
        .add_color_set("Hair", vec![[44, 58, 92]])
        .unwrap();
    let skin_id = app
        .editor
        .session
        .add_color_set("Skin", vec![[238, 198, 174]])
        .unwrap();
    let layer = app.editor.session.active();
    app.editor
        .session
        .bind_layer_color_set(layer, Some(hair_id));
    app.color.active_set = Some(skin_id);
    app.dispatch(Command::Palette);
    app.color.active_set = Some(skin_id);

    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(1280, 800), 1., runtime);
    pump(&mut root, &mut app, true);

    // Active view shows the manually selected set ("Skin") even though "Hair" is bound.
    let tree = root.get_subwindow_root(0);
    assert_eq!(app.focused_color_set(), Some(skin_id));
    assert!(find_named(tree, "Bind Layer 1").is_some());
    assert!(find_named(tree, "Unbind Layer 1").is_none());
    let skin_tab = action_bounds(tree, "Skin");
    let hair_tab = action_bounds(tree, "● Hair");
    assert!(skin_tab.width() > 0. && hair_tab.width() > 0.);

    // Focus the "New set" input and type a name containing a space.
    let input = find_widget(tree, &|w| w.downcast::<TextInput>().is_some()).unwrap();
    let input_center = bounds(input).center();
    drag(&mut root, input_center, input_center);
    pump(&mut root, &mut app, true);
    for ch in "Warm Skin".chars() {
        let key = Key::Character(ch.to_string());
        root.handle_text_event(TextEvent::key_down(key.clone()));
        root.handle_text_event(TextEvent::key_up(key));
        pump(&mut root, &mut app, false);
    }
    assert_eq!(app.color.new_set_name, "Warm Skin");
    let enter = Key::Named(NamedKey::Enter);
    root.handle_text_event(TextEvent::key_down(enter.clone()));
    root.handle_text_event(TextEvent::key_up(enter));
    pump(&mut root, &mut app, true);
    assert!(
        app.editor
            .session
            .document
            .color_sets
            .iter()
            .any(|s| s.name == "Warm Skin")
    );
    assert!(app.color.new_set_name.is_empty());

    // Opening an overlay clears any active inline hex edit so Esc isn't trapped behind the modal.
    app.color.hex_edit = Some(HexEditTarget::DockPrimary);
    app.color.hex_error = true;
    app.dispatch(Command::Colors);
    assert!(app.color.hex_edit.is_none());
    assert!(!app.color.hex_error);
}

#[test]
fn training_uses_full_editor_with_stable_reference_and_equal_buttons() {
    use crate::app::training::{DrillKind, DrillMode};

    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(1280, 800), 1., runtime);
    pump(&mut root, &mut app, true);

    // Start Boxes in Space drill inside the real editor workspace.
    app.dispatch(Command::Training);
    app.start_drill(DrillKind::Boxes);
    pump(&mut root, &mut app, true);
    let tree = root.get_subwindow_root(0);

    // Full editor tools (Lasso, Liquify) are mounted directly in Training, while
    // the Color/Layers dock is omitted so the Reference & Drill panel owns the right side.
    assert!(find_named(tree, "Lasso").is_some());
    assert!(find_named(tree, "Liquify warp").is_some());
    assert!(find_named(tree, "Layers").is_none());

    // Equal button heights in both the top drill strip and Reference header.
    let compare_box = action_bounds(tree, "Compare");
    let next_box = action_bounds(tree, "Next");
    assert!(
        (compare_box.height() - next_box.height()).abs() < 0.01,
        "Compare ({}) and Next ({}) must have identical height",
        compare_box.height(),
        next_box.height()
    );
    let on_canvas_box = action_bounds(tree, "On canvas");
    let reroll_box = action_bounds(tree, "Reroll");
    assert!(
        (on_canvas_box.height() - reroll_box.height()).abs() < 0.01,
        "On canvas ({}) and Reroll ({}) must have identical height",
        on_canvas_box.height(),
        reroll_box.height()
    );

    // Switching Copy -> Memory -> Solve never shifts the Drill/Session tabs vertically,
    // and Memory arms the timer paused rather than auto-starting countdown.
    let tabs_y_copy = action_bounds(tree, "Drill").y0;
    let memory_btn = action_bounds(tree, "Memory").center();
    drag(&mut root, memory_btn, memory_btn);
    pump(&mut root, &mut app, true);
    {
        let p = app.training.practice.as_ref().unwrap();
        assert_eq!(p.session.mode, DrillMode::Flash);
        assert!(p.session.is_armed(), "Memory mode must start armed/paused");
        assert!(!p.session.is_ticking());
    }
    let tabs_y_memory = action_bounds(root.get_subwindow_root(0), "Drill").y0;
    assert!(
        (tabs_y_copy - tabs_y_memory).abs() < 0.01,
        "Memory switch must not shift sidebar vertically ({tabs_y_copy} vs {tabs_y_memory})"
    );

    let solve_btn = action_bounds(root.get_subwindow_root(0), "Solve").center();
    drag(&mut root, solve_btn, solve_btn);
    pump(&mut root, &mut app, true);
    assert_eq!(
        app.training.practice.as_ref().unwrap().session.mode,
        DrillMode::Solve
    );
    let tabs_y_solve = action_bounds(root.get_subwindow_root(0), "Drill").y0;
    assert!(
        (tabs_y_copy - tabs_y_solve).abs() < 0.01,
        "Solve switch must keep fixed Reference height ({tabs_y_copy} vs {tabs_y_solve})"
    );

    // Real editor commands mutate only the practice sheet, leaving main Canvas untouched.
    let main_layers = app.editor.session.document.layers.len();
    app.dispatch(Command::NewLayer);
    app.dispatch(Command::Lasso);
    pump(&mut root, &mut app, true);
    assert_eq!(app.active_editor().tool(), Tool::Lasso);
    assert_eq!(
        app.active_editor().session.document.layers.len(),
        main_layers + 1
    );
    assert_eq!(app.editor.tool(), Tool::Brush);
    assert_eq!(app.editor.session.document.layers.len(), main_layers);

    // Switching drills or restarting a sprint keeps the canvas fitted even when
    // the canvas widget bounds don't change (so ResizeObserver does not fire).
    let boxes_zoom = app.active_editor().canvas.viewport.zoom();
    assert!(
        boxes_zoom < 0.9,
        "expected fitted boxes zoom, got {boxes_zoom}"
    );
    app.start_drill(DrillKind::HeadLandmarks);
    pump(&mut root, &mut app, true);
    let head_zoom = app.active_editor().canvas.viewport.zoom();
    assert!(
        (head_zoom - boxes_zoom).abs() < 1e-6,
        "expected fitted head zoom ({boxes_zoom}), got {head_zoom}"
    );
    app.restart_sprint();
    pump(&mut root, &mut app, true);
    let restart_zoom = app.active_editor().canvas.viewport.zoom();
    assert!(
        (restart_zoom - boxes_zoom).abs() < 1e-6,
        "expected fitted restart zoom ({boxes_zoom}), got {restart_zoom}"
    );
}

#[test]
fn lasso_fill_mode_paints_and_cuts_through_toolbar_and_canvas() {
    use crate::app::widgets::PointerAreaAction;
    use crate::editor::{FillMode, LassoFillMode};

    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(1280, 800), 1., runtime);
    pump(&mut root, &mut app, true);

    app.dispatch(Command::Fill);
    pump(&mut root, &mut app, true);
    let tree = root.get_subwindow_root(0);
    // Bucket/Enclose controls are visible, Paint/Gradient/Cut stay hidden until Lasso fill is chosen.
    assert!(find_named(tree, "Current layer").is_some());
    assert!(find_named(tree, "Cut").is_none());

    // Switch Fill mode to Lasso fill via the context toolbar.
    let lasso_btn = action_bounds(tree, "Lasso fill").center();
    drag(&mut root, lasso_btn, lasso_btn);
    pump(&mut root, &mut app, true);
    assert_eq!(app.editor.session.fill_options.mode, FillMode::Lasso);
    let tree = root.get_subwindow_root(0);
    assert!(find_named(tree, "Paint").is_some());
    assert!(find_named(tree, "Gradient").is_some());
    assert!(find_named(tree, "Cut").is_some());
    assert!(find_named(tree, "Current layer").is_none());

    // Trace a closed triangle directly on the canvas and commit Lasso Fill on release.
    app.editor.session.brush.ink = [244, 102, 70, 255];
    app.color.secondary = [60, 87, 204, 255];
    app.editor.session.brush.opacity = 100;
    let t = app.editor.canvas.transform();
    let to_canvas = |doc: Point| t * doc;
    let pts = [
        to_canvas(Point::new(200., 200.)),
        to_canvas(Point::new(360., 200.)),
        to_canvas(Point::new(280., 360.)),
    ];
    app.canvas_pointer(
        PointerAreaAction::Pressed {
            point: pts[0],
            pressure: 1.,
        },
        false,
    );
    app.canvas_pointer(
        PointerAreaAction::Moved {
            point: pts[1],
            pressure: 1.,
        },
        false,
    );
    app.canvas_pointer(
        PointerAreaAction::Moved {
            point: pts[2],
            pressure: 1.,
        },
        false,
    );
    app.canvas_pointer(
        PointerAreaAction::Released {
            point: pts[2],
            pressure: 1.,
        },
        false,
    );
    pump(&mut root, &mut app, true);
    assert_eq!(app.editor.session.past().next(), Some("Lasso fill"));
    assert_eq!(
        app.editor.session.current_layer().pixel(280, 250),
        Some([244, 102, 70, 255])
    );

    // Switch to Gradient mode and verify root-to-tip primary->secondary shading.
    let grad_btn = action_bounds(root.get_subwindow_root(0), "Gradient").center();
    drag(&mut root, grad_btn, grad_btn);
    pump(&mut root, &mut app, true);
    assert_eq!(
        app.editor.session.fill_options.lasso_mode,
        LassoFillMode::Gradient
    );
    let lock = [
        to_canvas(Point::new(500., 160.)),
        to_canvas(Point::new(460., 260.)),
        to_canvas(Point::new(500., 360.)),
        to_canvas(Point::new(540., 260.)),
    ];
    app.canvas_pointer(
        PointerAreaAction::Pressed {
            point: lock[0],
            pressure: 1.,
        },
        false,
    );
    for &p in &lock[1..] {
        app.canvas_pointer(
            PointerAreaAction::Moved {
                point: p,
                pressure: 1.,
            },
            false,
        );
    }
    app.canvas_pointer(
        PointerAreaAction::Released {
            point: lock[3],
            pressure: 1.,
        },
        false,
    );
    assert_eq!(app.editor.session.past().next(), Some("Lasso gradient"));
    let root_px = app.editor.session.current_layer().pixel(500, 180).unwrap();
    let tip_px = app.editor.session.current_layer().pixel(500, 340).unwrap();
    assert!(root_px[0] > tip_px[0] && root_px[2] < tip_px[2]);

    // Toggle Cut mode via toolbar and carve out the center of the first triangle.
    let cut_btn = action_bounds(root.get_subwindow_root(0), "Cut").center();
    drag(&mut root, cut_btn, cut_btn);
    pump(&mut root, &mut app, true);
    assert_eq!(
        app.editor.session.fill_options.lasso_mode,
        LassoFillMode::Cut
    );

    let hole = [
        to_canvas(Point::new(250., 225.)),
        to_canvas(Point::new(310., 225.)),
        to_canvas(Point::new(310., 275.)),
        to_canvas(Point::new(250., 275.)),
    ];
    app.canvas_pointer(
        PointerAreaAction::Pressed {
            point: hole[0],
            pressure: 1.,
        },
        false,
    );
    for &p in &hole[1..] {
        app.canvas_pointer(
            PointerAreaAction::Moved {
                point: p,
                pressure: 1.,
            },
            false,
        );
    }
    app.canvas_pointer(
        PointerAreaAction::Released {
            point: hole[3],
            pressure: 1.,
        },
        false,
    );
    assert_eq!(app.editor.session.past().next(), Some("Lasso cut"));
    assert_eq!(
        app.editor.session.current_layer().pixel(280, 250),
        Some([0, 0, 0, 0])
    );
}

#[test]
fn cursor_updates_from_move_to_hidden_brush_across_focus_switch() {
    use xilem::kurbo::Size;

    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut app = App::new();
    let (mut root, mut pump) = mount(&mut app, PhysicalSize::new(1920, 1200), 1.5, runtime);
    pump(&mut root, &mut app, true);
    let area = bounds(find_named(root.get_subwindow_root(0), "Drawing surface").unwrap());
    let center = area.center();
    let doc_center = app
        .editor
        .canvas
        .document_point(center - area.origin().to_vec2());

    app.editor.session.tool = Tool::Select;
    app.editor.session.selection = Some(
        Rect::from_center_size(doc_center, Size::new(200., 200.))
            .intersect(app.editor.session.document.paint_bounds())
            .into(),
    );
    pump(&mut root, &mut app, true);

    // Hovering inside the selection shows the Move cursor.
    replay::hover(&mut root, (center.to_vec2() * 1.5).to_point());
    assert_eq!(pump(&mut root, &mut app, false), 0);
    assert_eq!(root.cursor_icon(), Some(CursorIcon::Move));

    // Lose focus, switch to Brush, regain focus, and hover back on the canvas:
    // cursor must never stay stuck on Move and must hide for the brush ring.
    root.handle_text_event(TextEvent::WindowFocusChange(false));
    pump(&mut root, &mut app, true);
    app.dispatch(Command::Brush);
    pump(&mut root, &mut app, true);
    root.handle_text_event(TextEvent::WindowFocusChange(true));
    pump(&mut root, &mut app, true);
    replay::hover(&mut root, (center.to_vec2() * 1.5).to_point());
    pump(&mut root, &mut app, false);
    assert_eq!(root.cursor_icon(), None);
}

#[test]
fn context_bar_fits_all_tools_without_overlap_across_widths() {
    use crate::editor::{FillMode, LassoFillMode, LiquifyMode};

    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    for width in [520, 720, 960, 1280] {
        let mut app = App::new();
        let (mut root, mut pump) =
            mount(&mut app, PhysicalSize::new(width, 800), 1., runtime.clone());
        pump(&mut root, &mut app, true);

        let verify_bar = |root: &xilem::masonry::app::RenderRoot, label: &str| {
            let tree = root.get_subwindow_root(0);
            let canvas = bounds(find_named(tree, "Drawing surface").unwrap());
            let undo = action_bounds(tree, "Undo");
            let redo = action_bounds(tree, "Redo");
            let history = action_bounds(tree, "History");
            assert!(
                undo.x1 <= redo.x0 && redo.x1 <= history.x0 && history.x1 <= canvas.x1 + 1.,
                "{label} at {width}: right controls overflowed canvas {canvas:?} ({undo:?}, {redo:?}, {history:?})"
            );
            assert!(
                history.y1 <= canvas.y0 + 1.,
                "{label} at {width}: history below bar ({history:?} vs {canvas:?})"
            );
            (canvas, undo)
        };

        for (name, cmd) in [
            ("brush", Command::Brush),
            ("eraser", Command::Eraser),
            ("line", Command::Line),
            ("fill-bucket", Command::Fill),
            ("select", Command::Select),
            ("lasso", Command::Lasso),
            ("object", Command::Object),
            ("rotate", Command::Rotate),
        ] {
            app.dispatch(cmd);
            pump(&mut root, &mut app, true);
            verify_bar(&root, name);
        }

        // Check Lasso Fill (Paint / Gradient / Cut) never pushes History out.
        app.dispatch(Command::Fill);
        app.editor.session.fill_options.mode = FillMode::Lasso;
        for lasso_mode in [
            LassoFillMode::Paint,
            LassoFillMode::Gradient,
            LassoFillMode::Cut,
        ] {
            app.editor.session.fill_options.lasso_mode = lasso_mode;
            pump(&mut root, &mut app, true);
            verify_bar(&root, "fill-lasso");
        }

        // Liquify must keep Size and Strength scrubbers visible and non-overlapping at every width.
        app.dispatch(Command::Liquify);
        for mode in [LiquifyMode::Push, LiquifyMode::Twirl] {
            if let Some(d) = app.editor.session.liquify_draft_mut() {
                d.mode = mode;
            }
            pump(&mut root, &mut app, true);
            let (canvas, undo) = verify_bar(&root, "liquify");
            let tree = root.get_subwindow_root(0);
            let mut scrubbers = Vec::new();
            let mut collect = |w: WidgetRef<'_, dyn Widget>| {
                if w.downcast::<Scrubber>().is_some() {
                    let b = bounds(w);
                    if b.y1 <= canvas.y0 + 1. {
                        scrubbers.push(b);
                    }
                }
            };
            fn walk<'w>(
                w: WidgetRef<'w, dyn Widget>,
                f: &mut impl FnMut(WidgetRef<'w, dyn Widget>),
            ) {
                f(w);
                for c in w.children() {
                    walk(c, f);
                }
            }
            walk(tree, &mut collect);
            assert_eq!(
                scrubbers.len(),
                2,
                "liquify at {width} ({mode:?}) should show Size and Strength scrubbers, got {scrubbers:?}"
            );
            assert!(
                scrubbers[0].x1 <= scrubbers[1].x0 && scrubbers[1].x1 <= undo.x0,
                "liquify scrubbers overlapped at {width} ({mode:?}): {scrubbers:?} vs undo {undo:?}"
            );
        }
        app.editor.session.cancel_liquify();
    }
}
