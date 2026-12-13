//! Render the real editor and modal surfaces without a desktop, window, or user data.
use std::{
    fs::{self, File},
    sync::Arc,
};

use masonry_imaging::{ImageRenderer, Layer, PreparedFrame, image_render::new_headless_renderer};
use png::{ColorType, Encoder};
use xilem::{dpi::PhysicalSize, masonry::app::VisualLayerKind, tokio::runtime::Builder};

use super::{App, BASE, Intent, Layouts, NewLayer, Overlay, Tablet, mount, pen};

#[test]
#[ignore = "requires a GPU adapter and writes PNGs under target/insomnia-ui"]
fn render_workspace_offscreen() {
    let runtime = Arc::new(Builder::new_current_thread().build().unwrap());
    let mut renderer = new_headless_renderer().unwrap();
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
        app.dispatch(NewLayer);
        for name in ["editor", "close", "layout", "pressure"] {
            app.overlay = Overlay::None;
            match name {
                "close" => app.request(Intent::Close),
                "layout" => app.dispatch(Layouts),
                "pressure" => app.dispatch(Tablet),
                _ => {}
            }
            pump(&mut root, &mut app, true);
            if name == "pressure" {
                let pad = pen::pad_bounds(&root);
                pen::draw_trials(&mut root, pad, scale);
                pump(&mut root, &mut app, true);
                assert_eq!(app.test_pad.calibration.count(), 3);
            }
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
                    Layer {
                        scene,
                        transform: layer.transform,
                    }
                })
                .collect::<Vec<_>>();
            let mut frame = PreparedFrame::new(width, height, scale, BASE, scene, &overlays);
            let image = renderer.render_source(&mut frame, width, height).unwrap();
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
