//! Render the real editor and modal surfaces without a desktop, window, or user data.
use std::{
    fs::{self, File},
    sync::Arc,
};

use imaging_vello::{VelloRenderer, wgpu};
use png::{ColorType, Encoder};
use xilem::{
    Color,
    dpi::PhysicalSize,
    kurbo::{Affine, Point, Rect},
    masonry::{
        app::VisualLayerKind,
        imaging::{Painter, RgbaImage, record::Scene},
    },
    tokio::runtime::Builder,
};

use crate::config::Command::{Opacity, Preset, QuickKeys, ShadowLayer};
use crate::document::Document;

use super::{
    App, BASE, Colors, Eraser, Intent, Layouts, NewLayer, Overlay, Settings, Studio, Tablet, drag,
    geometry, mount, pen, replay,
};

fn new_headless_renderer() -> VelloRenderer {
    let runtime = Builder::new_current_thread().build().unwrap();
    runtime.block_on(async {
        let instance = wgpu::Instance::default();
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::default(),
                force_fallback_adapter: false,
                compatible_surface: None,
                apply_limit_buckets: false,
            })
            .await
            .expect("no compatible WGPU adapter found");
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .expect("failed to request WGPU device");
        VelloRenderer::new(device, queue).expect("failed to create VelloRenderer")
    })
}

fn render_frame(
    renderer: &mut VelloRenderer,
    width: u32,
    height: u32,
    scale: f64,
    base: Color,
    root_scene: &Scene,
    overlays: &[(&Scene, Affine)],
) -> RgbaImage {
    let mut composed = Scene::new();
    {
        let mut painter = Painter::new(&mut composed);
        painter.fill_rect(Rect::new(0., 0., f64::from(width), f64::from(height)), base);
        let scale_tx = Affine::scale(scale);
        painter.replay_transformed(root_scene, scale_tx);
        for (scene, transform) in overlays {
            painter.replay_transformed(scene, scale_tx * *transform);
        }
    }
    let encoded = renderer
        .encode_scene(&composed, width, height)
        .expect("failed to encode scene");
    renderer
        .render(&encoded, width, height)
        .expect("failed to render scene")
}

#[test]
#[ignore = "requires a GPU adapter and writes PNGs under target/insomnia-ui"]
fn render_workspace_offscreen() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut renderer = new_headless_renderer();
    fs::create_dir_all("target/insomnia-ui").unwrap();
    for (width, height, scale) in [(1280, 800, 1.), (2560, 1600, 1.5), (520, 560, 1.)] {
        let mut app = App::new();
        let (mut root, mut pump) = mount(
            &mut app,
            PhysicalSize::new(width, height),
            scale,
            runtime.clone(),
        );
        pump(&mut root, &mut app, true);
        app.editor.session.toggle_fill_reference();
        app.dispatch(NewLayer);
        for name in [
            "editor",
            "blend",
            "brushes",
            "finish",
            "color-sheet",
            "quick-actions",
            "cookbook",
            "cookbook-tools",
            "history",
            "drag-layer",
            "close",
            "layout",
            "pad",
            "pressure",
            "studio",
            "mixer",
            "slider",
            "entry",
            "eraser",
            "selection",
            "transform",
            "liquify",
            "keys",
            "record",
            "macro",
            "settings",
            "timelapse",
            "home",
            "clear-recent",
            "project",
            "paste",
            "save-project",
            "folders",
            "library",
            "export",
            "training-hub",
            "training-sessions",
            "training-boxes",
            "training-ref",
            "training-head",
            "quick-home",
        ] {
            app.overlay = Overlay::None;
            app.io.destinations.folders = None;
            app.layer_ui.blend_open = name == "blend";
            app.layer_ui.blend_preview = None;
            app.layer_ui.brushes_open = name == "brushes";
            app.color.sheet_open = name == "color-sheet";
            app.layer_ui.quick_actions_open = name == "quick-actions";
            app.layer_ui.quick_actions_at = (name == "quick-actions").then_some(Point::new(
                app.editor.canvas.viewport.view_rect().center().x - 36.,
                app.editor.canvas.viewport.view_rect().center().y,
            ));
            if app.page == crate::app::Page::Cookbook
                && name != "cookbook"
                && name != "cookbook-tools"
            {
                app.dispatch(super::Command::Canvas);
            }
            if name != "finish" {
                app.editor.session.cancel_finish();
            }
            if name != "transform" {
                app.editor.session.cancel_transform();
            }
            if name != "liquify" {
                app.editor.session.cancel_liquify();
            }
            if name != "selection" && name != "transform" {
                app.editor.session.selection = None;
                if matches!(
                    app.editor.session.tool,
                    crate::editor::Tool::Lasso | crate::editor::Tool::Select
                ) {
                    app.editor.session.tool = crate::editor::Tool::Brush;
                }
            }
            if app.layer_ui.brushes_open {
                app.brushes.shelf.open();
                app.brushes.previews.prepare(&app.brushes.shelf);
            }
            match name {
                "color-sheet" => {
                    if app.editor.session.document.color_sets.is_empty() {
                        let skin = app
                            .editor
                            .session
                            .add_color_set(
                                "Skin",
                                vec![
                                    [246, 212, 192],
                                    [224, 172, 148],
                                    [184, 118, 102],
                                    [134, 82, 86],
                                ],
                            )
                            .unwrap();
                        let _hair = app
                            .editor
                            .session
                            .add_color_set(
                                "Hair",
                                vec![[44, 58, 92], [86, 116, 178], [164, 198, 240]],
                            )
                            .unwrap();
                        let active = app.editor.session.active();
                        app.editor.session.bind_layer_color_set(active, Some(skin));
                        app.record_used_color([246, 212, 192]);
                        app.record_used_color([44, 58, 92]);
                        app.record_used_color([244, 102, 70]);
                    }
                    app.color.sheet_all = false;
                }
                "cookbook" => {
                    app.cookbook.item =
                        Some(crate::app::layout::CookbookItem::Brush("G-Pen".to_owned()));
                    if app.page != crate::app::Page::Cookbook {
                        app.dispatch(super::Command::Cookbook);
                    }
                }
                "cookbook-tools" => {
                    app.cookbook.item = Some(crate::app::layout::CookbookItem::Guide(0));
                    if app.page != crate::app::Page::Cookbook {
                        app.dispatch(super::Command::Cookbook);
                    }
                }
                "selection" => {
                    if !app.editor.session.current_layer().visible {
                        app.dispatch(super::Visibility);
                    }
                    app.editor.session.tool = crate::editor::Tool::Brush;
                    app.editor.session.begin(Point::new(520., 360.)).unwrap();
                    app.editor.session.extend(Point::new(820., 560.)).unwrap();
                    app.editor.session.finish();
                    app.editor.session.tool = crate::editor::Tool::Lasso;
                    app.editor.session.selection = Some(Rect::new(480., 320., 860., 600.).into());
                }
                "transform" => {
                    if !app.editor.session.current_layer().visible {
                        app.dispatch(super::Visibility);
                    }
                    app.editor.session.selection = Some(Rect::new(480., 320., 860., 600.).into());
                    app.editor.session.begin_transform().unwrap();
                }
                "liquify" => {
                    if !app.editor.session.current_layer().visible {
                        app.dispatch(super::Visibility);
                    }
                    app.editor.session.begin_liquify().unwrap();
                    let _ = app
                        .editor
                        .session
                        .set_liquify_scope(crate::editor::LiquifyScope::Visible);
                    app.editor.session.liquify_dab(
                        Point::new(660., 450.),
                        Point::new(720., 410.),
                        1.,
                    );
                }
                "history" => {
                    for _ in 0..7 {
                        app.dispatch(super::Visibility);
                    }
                    app.editor.travel(false, 2);
                    app.overlay = Overlay::Timeline;
                }
                "finish" => {
                    let _ = app.editor.session.begin_finish();
                    app.editor.session.update_finish(|d| {
                        d.mode = crate::editor::FinishMode::Curve;
                        d.curve.shadows = -16;
                        d.curve.midtones = 4;
                        d.curve.highlights = 16;
                        d.curve.split_tone = 24;
                    });
                }
                "save-project" => app.dispatch(super::Save),
                "folders" => {
                    app.dispatch(super::Save);
                    app.io.library.folder = "DayToDay".into();
                    app.io.destinations.folders = Some(vec![
                        "Characters".into(),
                        "DayToDay".into(),
                        "Sketches".into(),
                    ]);
                }
                "library" => app.dispatch(super::Library),
                "export" => app.dispatch(super::Export),
                "paste" => {
                    // Replace the drawing without losing the measured window size.
                    app.install(Document::new("Study".into(), 1600, 1000).unwrap(), None);
                    app.editor
                        .session
                        .paste_image(super::paste::image())
                        .unwrap();
                    app.reference.install(super::paste::image());
                }
                "training-hub" => {
                    app.training.practice = None;
                    app.training.hub_tab = crate::app::training::HubTab::Drills;
                    app.dispatch(super::Training);
                }
                "training-sessions" => {
                    app.training.practice = None;
                    app.training.hub_tab = crate::app::training::HubTab::Sessions;
                    if app.training.sessions.is_empty() {
                        let doc = Document::new("Boxes".into(), 320, 228).unwrap();
                        let thumb = crate::workspace::capture_session_thumb(&doc);
                        app.training
                            .sessions
                            .push(crate::workspace::TrainingSessionRecord {
                                id: "demo-1".into(),
                                date: "2026-12-22".into(),
                                drill_id: "boxes".into(),
                                mode: "copy".into(),
                                rounds: 5,
                                marks: 48,
                                duration_secs: 194,
                                entries: vec![
                                    crate::workspace::RoundMeta {
                                        seed: 0x12AB_44C9,
                                        has_thumb: true,
                                    },
                                    crate::workspace::RoundMeta {
                                        seed: 0x3344_5566,
                                        has_thumb: true,
                                    },
                                    crate::workspace::RoundMeta {
                                        seed: 0x7788_99AA,
                                        has_thumb: true,
                                    },
                                ],
                            });
                        let mut thumbs = std::collections::BTreeMap::new();
                        thumbs.insert(0, thumb.clone());
                        thumbs.insert(1, thumb.clone());
                        thumbs.insert(2, thumb);
                        app.training.session_thumbs.insert("demo-1".into(), thumbs);
                        app.training.thumbs_requested = true;
                    }
                    app.dispatch(super::Training);
                }
                "training-boxes" => {
                    app.training.practice = None;
                    app.dispatch(super::Training);
                    app.training.practice = Some(crate::app::training::Practice::with_seed(
                        crate::app::training::DrillKind::Boxes,
                        0x12AB_44C9,
                    ));
                    if let Some(p) = &mut app.training.practice {
                        p.session.toggle_compare();
                        p.bump_overlay();
                    }
                }
                "training-ref" => {
                    app.training.practice = None;
                    app.dispatch(super::Training);
                    app.training.practice = Some(crate::app::training::Practice::with_seed(
                        crate::app::training::DrillKind::Boxes,
                        0x12AB_44C9,
                    ));
                    app.overlay = Overlay::PracticeRef;
                }
                "training-head" => {
                    app.training.practice = None;
                    app.reference.visible = false;
                    app.dispatch(super::Training);
                    app.training.practice = Some(crate::app::training::Practice::with_seed(
                        crate::app::training::DrillKind::HeadLandmarks,
                        0x004A_91E2,
                    ));
                    if let Some(p) = &mut app.training.practice {
                        p.session.placement = crate::app::training::RefPlacement::Sidebar;
                        p.session.set_mode(crate::app::training::DrillMode::Copy);
                        p.session.toggle_compare();
                        p.bump_overlay();
                    }
                }
                "quick-home" => {
                    app = App::launch();
                    app.collection
                        .catalog
                        .visit(&crate::workspace::Location::Quick, None);
                    app.dispatch(super::Home);
                }
                "keys" => app.dispatch(QuickKeys),
                "record" => {
                    app.dispatch(QuickKeys);
                    app.capture(ShadowLayer);
                    app.edit_keys(|s| {
                        s.capture.as_mut().unwrap().keys = vec!["Ctrl+Shift+J".into(), "S".into()]
                    });
                }
                "macro" => {
                    app.dispatch(QuickKeys);
                    app.open_macro(None);
                    let index = app
                        .brushes
                        .shelf
                        .entries()
                        .iter()
                        .position(|r| r.name == "Soft airbrush")
                        .unwrap();
                    app.edit_macro(|d| {
                        d.name = "Soft shadows".into();
                        d.steps = vec![ShadowLayer, Preset(index), Opacity(35)];
                    });
                }
                "close" => app.request(Intent::Close),
                "layout" => app.dispatch(Layouts),
                "pressure" | "pad" => app.dispatch(Tablet),
                "home" => {
                    for (folder, title) in [
                        ("Portraits", "Evening light"),
                        ("Studies", "Hands"),
                        ("Portraits", "Wind study"),
                    ] {
                        let loc =
                            crate::workspace::Location::named(folder, title, false, false).unwrap();
                        app.collection.catalog.visit(&loc, None);
                    }
                    app.dispatch(super::Home);
                }
                "clear-recent" => app.overlay = Overlay::RemoveProject(None),
                "project" => {
                    app.edit_project(Some(app.collection.catalog.entries[0].location.clone()))
                }
                "timelapse" => {
                    app.editor.session.start_recording();
                    app.show_replay();
                }
                "settings" => app.dispatch(Settings),
                "studio" => app.dispatch(Studio),
                "mixer" => app.dispatch(Colors),
                "slider" => app.editor.session.brush.opacity = 49,
                _ => {}
            }
            pump(&mut root, &mut app, true);
            if name == "drag-layer" && width >= 1280 {
                let tree = root.get_subwindow_root(0);
                let start = geometry::action_bounds(tree, "Layer 2").center();
                let end = geometry::action_bounds(tree, "Layer 1").center();
                let physical = |p: Point| (p.to_vec2() * scale).to_point();
                root.handle_pointer_event(replay::event(physical(start), Some(true)));
                root.handle_pointer_event(replay::event(physical(end), None));
                pump(&mut root, &mut app, true);
            }
            if name == "entry" {
                let rect = geometry::first_slider(root.get_subwindow_root(0));
                let number = Point::new(rect.x1 - 18., rect.center().y);
                let at = (number.to_vec2() * scale).to_point();
                drag(&mut root, at, at);
                pump(&mut root, &mut app, true);
            }
            if name == "pressure" {
                let pad = pen::pad_bounds(&root);
                pen::draw_trials(&mut root, pad, scale);
                pump(&mut root, &mut app, true);
                assert_eq!(app.brushes.test_pad.calibration.count(), 3);
            }
            if name == "slider" {
                let rect = geometry::first_track(root.get_subwindow_root(0));
                let target =
                    rect.origin() + (rect.width() * (52_f64 / 511.).cbrt(), rect.height() / 2.);
                let at = (target.to_vec2() * scale).to_point();
                drag(&mut root, at, at);
                pump(&mut root, &mut app, true);
                assert_eq!(app.editor.session.brush.diameter, 53);
            }
            let center = Point::new(f64::from(width / 2), f64::from(height / 2));
            if name == "eraser" {
                // Switch at a stationary pointer. A hover must not paint.
                replay::hover(&mut root, center);
                pump(&mut root, &mut app, true);
                app.dispatch(Eraser);
                pump(&mut root, &mut app, true);
                assert_eq!(app.editor.session.document.tile_count(), 0);
            }
            let (layers, _) = root.redraw();
            if name == "drag-layer" && width >= 1280 {
                root.handle_pointer_event(replay::event(center, Some(false)));
                pump(&mut root, &mut app, true);
            }
            let VisualLayerKind::Scene(scene) = &layers.root_layer().unwrap().kind else {
                unreachable!()
            };
            let overlays = layers
                .overlay_layers()
                .map(|layer| {
                    let VisualLayerKind::Scene(scene) = &layer.kind else {
                        unreachable!()
                    };
                    (scene, layer.transform)
                })
                .collect::<Vec<_>>();
            let image = render_frame(&mut renderer, width, height, scale, BASE, scene, &overlays);
            if name == "eraser" {
                let radius = f64::from(app.editor.session.tool_diameter())
                    * app.editor.canvas.viewport.zoom()
                    * scale
                    / 2.;
                let mut quadrants = [false; 4];
                let reach = (radius + 32. * scale).ceil() as i32;
                for y in -reach..=reach {
                    for x in -reach..=reach {
                        let i = ((center.y as i32 + y) * width as i32 + center.x as i32 + x)
                            as usize
                            * 4;
                        let pixel = &image.data[i..i + 3];
                        if pixel == [255; 3] {
                            continue;
                        }
                        let distance = (f64::from(x) + 0.5).hypot(f64::from(y) + 0.5);
                        assert!(
                            (distance - radius).abs() <= 2.5 * scale || distance <= 3.0 * scale,
                            "off-ring mark at {x},{y} for {width}"
                        );
                        if pixel[2] > pixel[0].saturating_add(20) {
                            quadrants[usize::from(x > 0) + 2 * usize::from(y > 0)] = true;
                        }
                    }
                }
                assert_eq!(quadrants, [true; 4], "missing ring at {width}");
            }
            let file = File::create(format!("target/insomnia-ui/{name}-{width}.png")).unwrap();
            let mut encoder = Encoder::new(file, width, height);
            encoder.set_color(ColorType::Rgba);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&image.data)
                .unwrap();
        }
    }
}

#[test]
#[ignore = "requires a GPU adapter"]
fn floating_selection_renders_before_drag() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut renderer = new_headless_renderer();
    let count_dark = |img: &xilem::masonry::imaging::RgbaImage, paper: Rect| -> usize {
        let mut n = 0;
        let x0 = (paper.x0.ceil() as i32).max(0);
        let y0 = (paper.y0.ceil() as i32).max(0);
        let x1 = (paper.x1.floor() as i32).min(img.width as i32);
        let y1 = (paper.y1.floor() as i32).min(img.height as i32);
        for y in y0..y1 {
            for x in x0..x1 {
                let i = (y as usize * img.width as usize + x as usize) * 4;
                if img.data[i] < 120 && img.data[i + 1] < 120 && img.data[i + 2] < 120 {
                    n += 1;
                }
            }
        }
        n
    };
    let render = |root: &mut xilem::masonry::app::RenderRoot,
                  renderer: &mut imaging_vello::VelloRenderer| {
        let (layers, _) = root.redraw();
        let VisualLayerKind::Scene(scene) = &layers.root_layer().unwrap().kind else {
            unreachable!()
        };
        let overlays = layers
            .overlay_layers()
            .map(|layer| {
                let VisualLayerKind::Scene(scene) = &layer.kind else {
                    unreachable!()
                };
                (scene, layer.transform)
            })
            .collect::<Vec<_>>();
        render_frame(renderer, 1280, 800, 1., BASE, scene, &overlays)
    };

    for (label, p0, p1) in [
        ("small", Point::new(500., 350.), Point::new(820., 560.)),
        ("large", Point::new(60., 60.), Point::new(1500., 940.)),
    ] {
        let mut app = App::new();
        app.editor.session.brush.ink = [20, 20, 25, 255];
        app.editor.session.brush.diameter = 40;
        let (mut root, mut pump) =
            mount(&mut app, PhysicalSize::new(1280, 800), 1., runtime.clone());
        pump(&mut root, &mut app, true);
        app.editor.session.begin(p0).unwrap();
        app.editor.session.extend(p1).unwrap();
        app.editor.session.finish();
        pump(&mut root, &mut app, true);
        let area = geometry::bounds(
            geometry::find_named(root.get_subwindow_root(0), "Drawing surface").unwrap(),
        );
        let paper = app
            .editor
            .canvas
            .transform()
            .transform_rect_bbox(Rect::new(0., 0., 1600., 1000.))
            .inflate(-4., -4.)
            + area.origin().to_vec2();
        let baseline = count_dark(&render(&mut root, &mut renderer), paper);
        assert!(
            baseline > 50,
            "{label}: baseline had only {baseline} dark pixels"
        );

        // Select the entire stroke and click inside it without dragging.
        app.editor.session.tool = crate::editor::Tool::Select;
        let sel = Rect::from_points(p0, p1)
            .inflate(40., 40.)
            .intersect(Rect::new(0., 0., 1600., 1000.));
        app.editor.session.selection = Some(sel.into());
        pump(&mut root, &mut app, true);
        let hit_doc = sel.center();
        let hit_view = app.editor.canvas.transform() * hit_doc;
        let press_at = Point::new(area.x0 + hit_view.x, area.y0 + hit_view.y);
        root.handle_pointer_event(replay::event(press_at, Some(true)));
        pump(&mut root, &mut app, true);
        assert!(
            app.editor.session.floating().is_some(),
            "{label}: should lift to floating"
        );
        let before_drag = count_dark(&render(&mut root, &mut renderer), paper);
        assert!(
            before_drag > baseline / 2,
            "{label}: floating vanished before drag (baseline={baseline}, before_drag={before_drag})"
        );

        // Drag and confirm pixels stay visible.
        root.handle_pointer_event(replay::event(press_at + (40., 25.), None));
        pump(&mut root, &mut app, true);
        let during_drag = count_dark(&render(&mut root, &mut renderer), paper);
        assert!(
            during_drag > baseline / 2,
            "{label}: floating vanished during drag (baseline={baseline}, during_drag={during_drag})"
        );
    }
}
