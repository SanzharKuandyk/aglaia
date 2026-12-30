//! Exercise the real Xilem view, including layout changes and action routing,
//! without opening a window or reading user preferences.
use std::fmt::Debug;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};

use xilem::{
    ViewCtx,
    core::{
        DynMessage, MessageCtx, MessageResult, ProxyError, RawProxy, SendMessage, View, ViewId,
    },
    dpi::{PhysicalPosition, PhysicalSize},
    kurbo::{Point, Rect, Size, Vec2},
    masonry::{
        app::{RenderRoot, RenderRootOptions, RenderRootSignal, WindowSizePolicy},
        core::{
            NewWidget, PointerButtonEvent, PointerEvent, PointerState, PointerUpdate, SubwindowId,
            TextEvent, Widget, WidgetRef,
            keyboard::{Key, Modifiers, NamedKey},
            pointer::{PointerId, PointerInfo, PointerType},
        },
    },
    tokio::runtime::{Builder, Runtime},
    view::PointerButton,
};

use crate::{
    app::{
        TouchMode,
        root::{AppEvents, AppRootView},
        training::{DrillKind, Practice},
    },
    brush::{Brush, Category},
    config::EditorConfig,
};

use super::*;

mod geometry;
mod offscreen;
mod paste;
mod pen;
mod replay;

#[derive(Debug)]
struct Local;

impl RawProxy for Local {
    fn send_message(&self, _: Arc<[ViewId]>, _: SendMessage) -> Result<(), ProxyError> {
        unreachable!()
    }

    fn dyn_debug(&self) -> &dyn Debug {
        self
    }
}

fn inspect(w: WidgetRef<'_, dyn Widget>, window: Rect, controls: &mut Vec<(String, Rect)>) {
    inspect_visible(w, window, None, controls);
}

fn inspect_visible(
    w: WidgetRef<'_, dyn Widget>,
    window: Rect,
    clip: Option<Rect>,
    controls: &mut Vec<(String, Rect)>,
) {
    let b = w
        .ctx()
        .window_transform()
        .transform_rect_bbox(w.ctx().border_box());
    if let Some(name) = w.get_debug_text()
        && b.area() > 0.
        && clip.is_none_or(|rect| rect.contains(b.center()))
    {
        assert!(window.contains(b.center()), "{name} beyond window {b:?}");
        controls.push((name, b));
    }
    let clip = if let Some(local) = w.ctx().clip_path() {
        let bounds = w.ctx().window_transform().transform_rect_bbox(local);
        Some(clip.map_or(bounds, |outer| bounds.intersect(outer)))
    } else {
        clip
    };
    for child in w.children() {
        inspect_visible(child, window, clip, controls)
    }
}

fn drag(root: &mut RenderRoot, start: Point, end: Point) {
    drag_with_modifiers(root, start, end, Modifiers::default());
}

fn drag_with_modifiers(root: &mut RenderRoot, start: Point, end: Point, modifiers: Modifiers) {
    let pointer = PointerInfo {
        pointer_id: Some(PointerId::PRIMARY),
        persistent_device_id: None,
        pointer_type: PointerType::Mouse,
    };
    let mut state = PointerState {
        modifiers,
        ..Default::default()
    };
    let button = Some(PointerButton::Primary);
    state.position = PhysicalPosition::new(start.x, start.y);
    root.handle_pointer_event(PointerEvent::Move(PointerUpdate {
        pointer,
        current: state.clone(),
        coalesced: vec![],
        predicted: vec![],
    }));
    state.buttons.insert(PointerButton::Primary);
    root.handle_pointer_event(PointerEvent::Down(PointerButtonEvent {
        pointer,
        button,
        state: state.clone(),
    }));
    state.position = PhysicalPosition::new(end.x, end.y);
    root.handle_pointer_event(PointerEvent::Move(PointerUpdate {
        pointer,
        current: state.clone(),
        coalesced: vec![],
        predicted: vec![],
    }));
    state.buttons.clear();
    root.handle_pointer_event(PointerEvent::Up(PointerButtonEvent {
        pointer,
        button,
        state,
    }));
}

fn pinch(root: &mut RenderRoot, center: Point) {
    let finger = |id| PointerInfo {
        pointer_id: PointerId::new(id),
        persistent_device_id: None,
        pointer_type: PointerType::Touch,
    };
    let at = |x| PointerState {
        position: PhysicalPosition::new(center.x + x, center.y),
        pressure: 0.5,
        ..Default::default()
    };
    let contact = |id, x| PointerButtonEvent {
        pointer: finger(id),
        button: None,
        state: at(x),
    };
    root.handle_pointer_event(PointerEvent::Down(contact(2, -25.)));
    root.handle_pointer_event(PointerEvent::Down(contact(3, 25.)));
    root.handle_pointer_event(PointerEvent::Move(PointerUpdate {
        pointer: finger(3),
        current: at(75.),
        coalesced: vec![],
        predicted: vec![],
    }));
    root.handle_pointer_event(PointerEvent::Up(contact(3, 75.)));
    root.handle_pointer_event(PointerEvent::Up(contact(2, -25.)));
}

#[test]
fn native_layout_and_canvas_input() {
    exercise_ui(false);
}

#[test]
#[ignore = "native input and frame replay, no GPU"]
fn timed_native_drags() {
    exercise_ui(true);
}

#[derive(Clone)]
struct TestClock(Arc<Mutex<Instant>>);

impl TestClock {
    fn new() -> Self {
        Self(Arc::new(Mutex::new(Instant::now())))
    }

    fn now(&self) -> Instant {
        *self.0.lock().unwrap()
    }

    fn advance(&self, delta: Duration) {
        *self.0.lock().unwrap() += delta;
    }
}

fn mount(
    app: &mut App,
    size: PhysicalSize<u32>,
    scale_factor: f64,
    runtime: Arc<Runtime>,
) -> (
    RenderRoot,
    impl FnMut(&mut RenderRoot, &mut App, bool) -> usize + use<>,
) {
    let (root, pump, _, _) = mount_with_clock(app, size, scale_factor, runtime);
    (root, pump)
}

fn mount_with_clock(
    app: &mut App,
    size: PhysicalSize<u32>,
    scale_factor: f64,
    runtime: Arc<Runtime>,
) -> (
    RenderRoot,
    impl FnMut(&mut RenderRoot, &mut App, bool) -> usize + use<>,
    TestClock,
    Arc<AtomicUsize>,
) {
    let mut ctx = ViewCtx::new(Arc::new(Local), runtime);
    let mut view = AppRootView(content(app), App::event);
    let (pod, mut state) = view.build(&mut ctx, app);
    enum RootSignal {
        Action(
            xilem::masonry::core::ErasedAction,
            xilem::masonry::core::WidgetId,
        ),
        UnhandledText(TextEvent),
        NewSubwindow(SubwindowId, Box<NewWidget<dyn Widget>>, Point),
        RemoveSubwindow(SubwindowId),
        RepositionSubwindow(SubwindowId, Point),
    }

    let clock = TestClock::new();
    let clock_reader = clock.clone();
    let subwindows = Arc::new(AtomicUsize::new(0));
    let subwindow_count = subwindows.clone();
    let (tx, rx) = mpsc::channel();
    let root = RenderRoot::new_with_clock(
        pod.new_widget,
        move |sig| match sig {
            RenderRootSignal::Action(action, id) => {
                tx.send(RootSignal::Action(action, id)).unwrap();
            }
            RenderRootSignal::UnhandledTextEvent(event) => {
                tx.send(RootSignal::UnhandledText(event)).unwrap();
            }
            RenderRootSignal::NewSubwindow(id, _, widget, pos) => {
                tx.send(RootSignal::NewSubwindow(id, Box::new(widget), pos))
                    .unwrap();
            }
            RenderRootSignal::RemoveSubwindow(id) => {
                tx.send(RootSignal::RemoveSubwindow(id)).unwrap();
            }
            RenderRootSignal::RepositionSubwindow(id, pos) => {
                tx.send(RootSignal::RepositionSubwindow(id, pos)).unwrap();
            }
            _ => {}
        },
        RenderRootOptions {
            default_properties: Arc::new(super::theme()),
            use_system_fonts: true,
            size_policy: WindowSizePolicy::User,
            size,
            scale_factor,
            test_font: None,
        },
        move || clock_reader.now(),
    );
    let pump = move |root: &mut RenderRoot, app: &mut App, force: bool| {
        let mut rebuilds = 0;
        for pass in 0..12 {
            let mut rebuild = force && pass == 0;
            while let Ok(signal) = rx.try_recv() {
                let (action, id) = match signal {
                    RootSignal::Action(action, id) => (action, id),
                    RootSignal::UnhandledText(event) => {
                        let Some(action) = AppEvents::from_text_event(&event) else {
                            continue;
                        };
                        (Box::new(action) as _, root.get_subwindow_root(0).id())
                    }
                    RootSignal::NewSubwindow(id, widget, pos) => {
                        root.add_subwindow(id, *widget, pos);
                        subwindow_count.fetch_add(1, Ordering::Relaxed);
                        continue;
                    }
                    RootSignal::RemoveSubwindow(id) => {
                        root.remove_subwindow(id);
                        subwindow_count.fetch_sub(1, Ordering::Relaxed);
                        continue;
                    }
                    RootSignal::RepositionSubwindow(id, pos) => {
                        root.reposition_subwindow(id, pos);
                        continue;
                    }
                };
                if !root.has_widget(id) {
                    continue;
                }
                let path = ctx.get_id_path(id).unwrap().clone();
                let mut msg = MessageCtx::new(Default::default(), path, DynMessage(action));
                let result = root.edit_main_subwindow(|mut w| {
                    view.message(&mut state, &mut msg, w.downcast(), app)
                });
                rebuild |= matches!(
                    result,
                    MessageResult::Action(()) | MessageResult::RequestRebuild
                );
            }
            if !rebuild {
                return rebuilds;
            }
            ctx.reset_changed_props();
            ctx.reset_changed_transforms();
            let next = AppRootView(content(app), App::event);
            root.edit_main_subwindow(|mut w| {
                next.rebuild(&view, &mut state, &mut ctx, w.downcast(), app)
            });
            view = next;
            rebuilds += 1;
            if force {
                let _ = root.redraw();
            }
        }
        panic!("layout did not settle")
    };
    (root, pump, clock, subwindows)
}

fn exercise_ui(timed: bool) {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    for (width, height) in [(1280, 800), (1160, 720), (850, 560), (680, 560), (520, 560)] {
        let mut app = App::new();
        if !timed {
            // Use a fully opaque tip for exact pixel equality checks.
            app.editor.session.brush = Brush::default();
            // Pixel assertions below exercise a specific dock width.
            app.config =
                EditorConfig::parse("dock_width_px=176\nhistory_steps=256\nhistory_mib=128")
                    .unwrap();
            app.editor.session.configure(app.config);
        }
        let (mut root, mut pump_step) = mount(
            &mut app,
            PhysicalSize::new(width, height),
            1.,
            runtime.clone(),
        );
        let bounds = Rect::new(0., 0., width as f64, height as f64);
        pump_step(&mut root, &mut app, true);
        assert_eq!(app.viewport.compact, width < 850);
        let mut controls = vec![];
        inspect(root.get_subwindow_root(0), bounds, &mut controls);
        let area = controls
            .iter()
            .find(|(name, _)| name == "Drawing surface")
            .unwrap()
            .1;
        assert_eq!(area.size(), app.editor.canvas.viewport.view_rect().size());
        assert!(area.width() > 360.);
        if timed {
            replay::measure(&mut root, &mut app, area.center(), &mut pump_step);
            return;
        }
        if width == 1280 {
            replay::verify_live_input(&mut root, &mut app, area.center(), &mut pump_step);
        }
        let mut pump = |root: &mut RenderRoot, app: &mut App| pump_step(root, app, true);
        if width == 1280 {
            let next = controls
                .iter()
                .find(|(name, _)| name == "Next brush category")
                .unwrap()
                .1
                .center();
            drag(&mut root, next, next);
            pump(&mut root, &mut app);
            assert_eq!(app.brushes.shelf.dock_category(), Some(Category::Ink));
            assert_eq!(app.brushes.shelf.active().name, "Pencil");
            controls.clear();
            inspect(root.get_subwindow_root(0), bounds, &mut controls);
            assert!(controls.iter().any(|(name, _)| name == "G-Pen"));
            assert_eq!(area.width(), 1062.);
            assert!(area.height() >= 696.);
            let wheel = controls
                .iter()
                .find(|(name, _)| name.starts_with("Hue ring"))
                .unwrap()
                .1;
            assert_eq!(wheel.size(), Size::new(164., 140.));
            let red = wheel.center() + (62., 0.);
            drag(&mut root, red, red);
            pump(&mut root, &mut app);
            let [r, g, b, _] = app.editor.session.brush.ink;
            assert!(r > g && g == b);
            let gray = wheel.center() + (-35., 0.);
            drag(&mut root, gray, gray);
            pump(&mut root, &mut app);
            assert!(app.editor.session.brush.ink[0] > 110);
            assert!(!app.dirty());
        }
        if width == 1280 {
            verify_dock(&mut root, &mut app, bounds, &mut pump);
        }
        let p = area.center();
        root.handle_text_event(TextEvent::key_down(Key::Character("r".into())));
        pump(&mut root, &mut app);
        assert_eq!(app.editor.tool(), Tool::Rotate);
        drag(&mut root, p + (70., 0.), p + (0., 70.));
        root.handle_text_event(TextEvent::key_up(Key::Character("r".into())));
        pump(&mut root, &mut app);
        assert!((app.editor.canvas.angle.to_degrees() - 90.).abs() < 0.01);
        assert_eq!(app.editor.tool(), Tool::Brush);
        assert!(!app.dirty());
        drag(&mut root, p, p);
        pump(&mut root, &mut app);
        assert_eq!(app.editor.session.past().next(), Some("Stroke"));
        assert_eq!(
            app.editor.session.document.sample(800, 500),
            app.editor.session.brush.ink
        );
        root.handle_text_event(TextEvent::key_down(Key::Character("e".into())));
        pump(&mut root, &mut app);
        assert_eq!(app.editor.tool(), Tool::Eraser);
        drag(&mut root, p, p);
        pump(&mut root, &mut app);
        assert_eq!(app.editor.session.document.sample(800, 500), [255; 4]);
        app.dispatch(Undo);
        pump(&mut root, &mut app);
        assert_ne!(app.editor.session.document.sample(800, 500), [255; 4]);
        root.handle_text_event(TextEvent::key_down(Key::Named(NamedKey::Alt)));
        pump(&mut root, &mut app);
        assert_eq!(app.editor.tool(), Tool::Eraser);
        root.handle_text_event(TextEvent::key_down(Key::Character("d".into())));
        pump(&mut root, &mut app);
        assert_eq!(app.editor.tool(), Tool::Picker);
        drag(&mut root, p + (15., 30.), p + (15., 30.));
        root.handle_text_event(TextEvent::key_up(Key::Character("d".into())));
        pump(&mut root, &mut app);
        assert_eq!(app.editor.tool(), Tool::Eraser);
        assert_eq!(app.editor.session.brush.ink, [255; 4]);
        assert_eq!(app.editor.session.past().len(), 1);
        app.dispatch(Undo);
        assert!(!app.dirty());
        if width == 1280 {
            app.dispatch(Brush);
            for mode in [TouchMode::Navigate, TouchMode::Draw] {
                app.pen.settings.touch = mode;
                app.editor.canvas.fit();
                pump(&mut root, &mut app);
                let before = app.editor.canvas.viewport.zoom();
                pinch(&mut root, p);
                pump(&mut root, &mut app);
                assert!((app.editor.canvas.viewport.zoom() - before * 2.).abs() < 1e-6);
                assert!(!app.editor.busy());
                assert!(!app.dirty());
                assert_eq!(app.editor.session.document.tile_count(), 0);
            }
            app.pen.settings.touch = TouchMode::Navigate;
        }
        for command in [
            Line, Rectangle, Ellipse, Fill, Object, PickLayer, Select, Lasso, Brush, LayerMenu,
            Reference, Tablet, Resize, Brushes, Studio, History, QuickKeys, Colors, Rename,
            Library, Export, New, Layouts, Settings, Home, Training,
        ] {
            app.overlay = Overlay::None;
            app.dispatch(command);
            pump(&mut root, &mut app);
            controls.clear();
            inspect(root.get_subwindow_root(0), bounds, &mut controls);
            if command == Layouts {
                assert!(app.layout_selection().is_some());
                let original = app.editor.session.revision();
                let up = controls
                    .iter()
                    .filter(|(name, _)| name == "Up")
                    .nth(1)
                    .unwrap()
                    .1
                    .center();
                drag(&mut root, up, up);
                pump(&mut root, &mut app);
                assert_eq!(app.layout_spec().order[0].label(), "Brushes");
                root.handle_text_event(TextEvent::key_down(Key::Named(NamedKey::Escape)));
                pump(&mut root, &mut app);
                assert_eq!(app.layout_spec().order[0].label(), "Color");
                assert_eq!(app.editor.session.revision(), original);
                assert!(matches!(app.overlay, Overlay::None));
            }
            if command == Studio {
                app.brushes.test_pad.manual = true;
                pump(&mut root, &mut app);
                controls.clear();
                inspect(root.get_subwindow_root(0), bounds, &mut controls);
                let pad = controls
                    .iter()
                    .find(|(name, _)| name.starts_with("Brush test area"))
                    .unwrap()
                    .1;
                drag(
                    &mut root,
                    pad.center() - (Vec2::new(90., 10.)),
                    pad.center() + (90., 10.),
                );
                pump(&mut root, &mut app);
                assert!(!app.dirty());
                controls.clear();
                inspect(root.get_subwindow_root(0), bounds, &mut controls);
                assert!(controls.iter().any(|(name, _)| name == "Replay"));
            }
            if command == Home {
                app.io.home_preview = true;
                pump(&mut root, &mut app);
                inspect(root.get_subwindow_root(0), bounds, &mut controls);
            }
            if command == Training {
                app.training.practice = Some(Practice::with_seed(DrillKind::Boxes, 99));
                for overlay in [
                    Overlay::None,
                    Overlay::PracticeRef,
                    Overlay::ReviewPractice,
                    Overlay::SavePractice,
                ] {
                    app.overlay = overlay;
                    pump(&mut root, &mut app);
                    inspect(root.get_subwindow_root(0), bounds, &mut controls);
                }
                if let Some(p) = &mut app.training.practice {
                    p.sidebar_tab = crate::app::training::SidebarTab::Session;
                }
                app.overlay = Overlay::None;
                pump(&mut root, &mut app);
                inspect(root.get_subwindow_root(0), bounds, &mut controls);
                app.training.practice = None;
            }
            if command == Brushes {
                let samples = controls
                    .iter()
                    .filter(|(name, b)| name == "Pressure stroke" && b.height() > 45.)
                    .collect::<Vec<_>>();
                let expected = app.brushes.shelf.filtered().count();
                assert_eq!(samples.len(), expected);
                if width >= 850 && height >= 680 {
                    assert!(samples[0].1.width() >= 170.);
                }
                let pencil = samples[0].1.center();
                drag(&mut root, pencil, pencil);
                pump(&mut root, &mut app);
                assert_eq!(app.brushes.shelf.active().name, "Pencil");
                assert!(app.layer_ui.brushes_open);
                controls.clear();
                inspect(root.get_subwindow_root(0), bounds, &mut controls);
                let hair = controls
                    .iter()
                    .find(|(name, _)| name == "Hair")
                    .unwrap()
                    .1
                    .center();
                drag(&mut root, hair, hair);
                pump(&mut root, &mut app);
                assert_eq!(app.brushes.shelf.category, Some(Category::Hair));
                assert_eq!(app.brushes.shelf.active().name, "Pencil");
                controls.clear();
                inspect(root.get_subwindow_root(0), bounds, &mut controls);
                let silk = controls
                    .iter()
                    .find(|(name, _)| name == "Silk threads")
                    .unwrap()
                    .1
                    .center();
                drag(&mut root, silk, silk);
                pump(&mut root, &mut app);
                assert_eq!(app.brushes.shelf.active().name, "Silk threads");
                assert_eq!(app.brushes.shelf.dock_category(), Some(Category::Hair));
                assert!(matches!(app.overlay, Overlay::None));
            }
        }
    }
}

fn verify_dock(
    root: &mut RenderRoot,
    app: &mut App,
    bounds: Rect,
    pump: &mut impl FnMut(&mut RenderRoot, &mut App) -> usize,
) {
    let original = app.editor.session.document.layers.len();
    for _ in original..9 {
        app.dispatch(NewLayer);
    }
    pump(root, app);
    let mut controls = Vec::new();
    inspect(root.get_subwindow_root(0), bounds, &mut controls);
    let footer = controls
        .iter()
        .find(|(name, _)| name == "Move layer up")
        .unwrap()
        .1;
    let layers = controls
        .iter()
        .filter(|(name, _)| name == "Hide layer")
        .collect::<Vec<_>>();
    assert!(
        (5..=9).contains(&layers.len()),
        "visible layers: {}",
        layers.len()
    );
    assert!(layers.iter().all(|(_, rect)| rect.y1 < footer.y0));
    let flag = controls
        .iter()
        .find(|(name, _)| name == "Use as fill reference")
        .unwrap()
        .1;
    drag(root, flag.center(), flag.center());
    pump(root, app);
    assert!(app.editor.session.current_layer().fill_reference);
    let mut marked = Vec::new();
    inspect(root.get_subwindow_root(0), bounds, &mut marked);
    assert!(marked.iter().any(|(name, _)| name == "Fill reference"));
    let unmark = marked
        .iter()
        .find(|(name, _)| name == "Unmark fill reference")
        .unwrap()
        .1;
    assert_eq!(
        flag, unmark,
        "Focus and selection must preserve hit targets"
    );
    app.dispatch(Fill);
    for source in ["Current layer", "Visible layers", "Reference layers"] {
        pump(root, app);
        let target = geometry::action_bounds(root.get_subwindow_root(0), source);
        drag(root, target.center(), target.center());
    }
    app.dispatch(Brush);
    app.dispatch(Undo);
    pump(root, app);
    let side = controls
        .iter()
        .find(|(name, _)| name == "Switch panel side")
        .unwrap()
        .1;
    assert!(side.x1 < bounds.x1);
    drag(root, side.center(), side.center());
    pump(root, app);
    assert!(app.layout_spec().left);
    let original_width = app.config.dock_width_px;
    app.config.dock_width_px = 196;
    pump(root, app);
    controls.clear();
    inspect(root.get_subwindow_root(0), bounds, &mut controls);
    let wheel = controls
        .iter()
        .find(|(name, _)| name.starts_with("Hue ring"))
        .unwrap()
        .1;
    assert_eq!(wheel.center().x, 98.);
    assert_eq!(app.editor.canvas.viewport.view_rect().width(), 1042.);
    app.config.dock_width_px = original_width;
    app.dispatch(Dock);
    for _ in original..9 {
        app.dispatch(Undo);
    }
    pump(root, app);
    assert!(!app.dirty());
}
