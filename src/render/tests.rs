use std::sync::Arc;

use imaging_vello::{VelloRenderer, wgpu};
use xilem::{
    Color,
    kurbo::{Affine, Rect},
    masonry::imaging::{
        Painter, RgbaImage,
        record::{Clip, Command, Scene},
    },
    peniko::Compose,
    tokio::runtime::Builder,
};

use crate::document::{Document, EDGE, TILE_BYTES, Tile, TileKey};

use super::Images;

const CLIP: Rect = Rect::new(0., 0., 128., 128.);

pub(crate) fn new_headless_renderer() -> VelloRenderer {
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

pub(crate) fn render_frame(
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
        painter.fill_rect(
            Rect::new(0., 0., f64::from(width), f64::from(height)),
            base,
        );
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

// Alternate compressed and expanded tiles at a four-way join around the origin.
fn mixed_tiles(alpha: u8, opacity: u8) -> Document {
    let mut doc = Document::new("Seams".into(), EDGE, EDGE).unwrap();
    let ink = [12, 104, 230, alpha];
    let pixels = Arc::new(ink.repeat(TILE_BYTES / ink.len()));
    doc.layers[0].opacity = opacity;
    let tiles = doc.layers[0].raster_mut();
    for x in -1..=0 {
        for y in -1..=0 {
            let tile = if x == y {
                Tile::Solid(ink)
            } else {
                Tile::Pixels(Arc::clone(&pixels))
            };
            tiles.insert(TileKey { x, y }, tile);
        }
    }
    doc
}

fn scene(doc: &Document, angle: f64, mirror: f64) -> Scene {
    let camera = Affine::translate((64.4, 64.4))
        * Affine::rotate(angle)
        * Affine::scale_non_uniform(mirror * 2.17, 2.17);
    let mut scene = Scene::default();
    let mut painter = Painter::new(&mut scene);
    painter.fill_rect(CLIP, Color::WHITE);
    painter.push_fill_clip(CLIP);
    Images::default().draw(&mut painter, doc, camera, CLIP, 1.25);
    painter.pop_clip();
    scene
}

#[test]
fn mixed_tiles_accumulate_coverage_before_applying_layer_opacity() {
    let scene = scene(&mixed_tiles(163, 59), 0.52, -1.);
    let mut tiles = 0;
    let mut layers = 0;
    for command in scene.commands() {
        let Command::PushGroup(id) = *command else {
            continue;
        };
        let group = scene.group(id);
        if group.composite.blend.compose == Compose::Plus {
            assert!(matches!(group.clip, Some(Clip::Fill { .. })));
            assert_eq!(group.composite.alpha, 1.);
            tiles += 1;
        } else if group.composite.alpha < 1. {
            assert_eq!(group.composite.alpha, 0.59);
            layers += 1;
        }
    }
    assert_eq!((tiles, layers), (4, 1));
}

#[test]
#[ignore = "requires a GPU adapter"]
fn offscreen_tile_edges_match_document_across_transforms() {
    let mut renderer = new_headless_renderer();
    const SIDE: u32 = 160;
    for (alpha, opacity) in [(255, 100), (163, 59)] {
        let doc = mixed_tiles(alpha, opacity);
        let expected = doc.sample(-1, -1);
        for (angle, mirror) in [(0., 1.), (0., -1.), (0.52, -1.)] {
            let scene = scene(&doc, angle, mirror);
            let image = render_frame(&mut renderer, SIDE, SIDE, 1.25, Color::WHITE, &scene, &[]);
            // Sample both edges and their crossing. Allow rounding in GPU blending.
            for y in 56..104 {
                for x in 56..104 {
                    let offset = (y * SIDE as usize + x) * 4;
                    let actual = &image.data[offset..offset + 4];
                    assert!(
                        actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2),
                        "{x},{y} at rotation {angle}, mirror {mirror}: {actual:?} vs {expected:?}"
                    );
                }
            }
        }
    }
}

/// One-pixel hatching should keep the same tone as the camera moves.
/// Compare against equal coverage of black and white in our byte-space blend.
#[test]
#[ignore = "requires a GPU adapter, reports minification error by sample phase"]
fn offscreen_hatching_at_reduced_zoom() {
    let mut renderer = new_headless_renderer();
    let mut doc = Document::new("Hatching".into(), EDGE, EDGE).unwrap();
    let stripes = [0, 0, 0, 255, 255, 255, 255, 255].repeat(TILE_BYTES / 8);
    doc.layers[0]
        .raster_mut()
        .insert(TileKey { x: 0, y: 0 }, Tile::Pixels(Arc::new(stripes)));
    let mut images = Images::default();
    for zoom in [0.5, 0.25, 0.5] {
        let mut means = Vec::new();
        for phase in [0., 0.5, 1., 1.5] {
            let camera = Affine::scale(zoom) * Affine::translate((phase, 0.));
            let mut scene = Scene::default();
            let mut painter = Painter::new(&mut scene);
            painter.fill_rect(CLIP, Color::WHITE);
            images.draw(&mut painter, &doc, camera, CLIP, 1.);
            let image = render_frame(&mut renderer, 128, 128, 1., Color::WHITE, &scene, &[]);
            // Stay well inside the same tile for every pan and zoom.
            let row = &image.data[(16 * 128 + 8) * 4..(16 * 128 + 24) * 4];
            let pixels = row.as_chunks::<4>().0;
            assert!(pixels.iter().all(|p| (126..=129).contains(&p[0])));
            let sum = pixels.iter().map(|p| u32::from(p[0])).sum::<u32>();
            means.push(sum / 16);
        }
        println!("Hatching at {zoom}x, target 127–128, measured {means:?}");
        assert!(means.iter().all(|v| (126..=129).contains(v)));
    }
    assert_eq!(doc.layers[0].pixel(0, 0), Some([0, 0, 0, 255]));
    assert_eq!(doc.layers[0].pixel(1, 0), Some([255; 4]));
}

#[test]
fn reduced_tile_reuses_pans_but_invalidates_edits_undo_and_zoom() {
    let mut doc = mixed_tiles(255, 100);
    let key = TileKey { x: 0, y: -1 };
    let layer = doc.layers[0].id;
    let mut images = Images::default();
    let mut draw = |doc: &Document, zoom, pan| {
        let mut scene = Scene::default();
        let camera = Affine::translate((pan, 64.)) * Affine::scale(zoom);
        images.draw(&mut Painter::new(&mut scene), doc, camera, CLIP, 1.);
        images.visible[&(layer, key)].brush.image.clone()
    };
    let before = draw(&doc, 0.5, 0.);
    let panned = draw(&doc, 0.5, 0.25);
    assert_eq!(before.data.id(), panned.data.id());
    let original = doc.clone();
    let tile = doc.layers[0].raster_mut().get_mut(&key).unwrap();
    tile.edit()[..4].copy_from_slice(&[0; 4]);
    let edited = draw(&doc, 0.5, 0.);
    assert_eq!(edited.data.data()[3], 191);
    let undone = draw(&original, 0.5, 0.);
    assert_eq!(undone.data.data()[3], 255);
    assert_eq!(draw(&original, 1., 0.).width, EDGE);
    // Zooming back to 0.5 reuses the cached reduced mip without rebuilding or re-uploading.
    let reused = draw(&original, 0.5, 0.);
    assert_eq!(reused.data.id(), undone.data.id());
}

#[test]
fn clipping_group_masks_children_in_sample_scanline_and_scene() {
    use crate::document::{Blend, Layer, LayerId, Scanline};

    let mut doc = Document::new("Clip".into(), EDGE, EDGE).unwrap();
    // Base paints only tile (0,0) with opaque warm mid-tone; (1,0) stays empty.
    doc.layers[0]
        .raster_mut()
        .insert(TileKey { x: 0, y: 0 }, Tile::Solid([200, 120, 80, 255]));
    let mut shadow = Layer::new(LayerId(2));
    shadow.clipped = true;
    shadow.blend = Blend::Multiply;
    shadow
        .raster_mut()
        .insert(TileKey { x: 0, y: 0 }, Tile::Solid([128, 128, 128, 255]));
    shadow
        .raster_mut()
        .insert(TileKey { x: 1, y: 0 }, Tile::Solid([128, 128, 128, 255]));
    doc.layers.push(shadow);

    let mut glow = Layer::new(LayerId(3));
    glow.clipped = true;
    glow.blend = Blend::Add;
    glow.opacity = 50;
    glow.raster_mut()
        .insert(TileKey { x: 0, y: 0 }, Tile::Solid([40, 20, 10, 255]));
    glow.raster_mut()
        .insert(TileKey { x: 1, y: 0 }, Tile::Solid([255, 255, 255, 255]));
    doc.layers.push(glow);

    // Outside the base silhouette (x = 128), clipped shadow & Add glow must not leak onto white paper.
    assert_eq!(doc.sample(130, 10), [255, 255, 255, 255]);
    let inside = doc.sample(10, 10);
    assert!(inside[0] < 200 && inside[0] > 90);

    // Scanline renderer (used by PNG export & Fill) must agree with Document::sample.
    let mut scan = Scanline::new(140);
    let row = scan.render(&doc.layers, 0, 10, [255; 4]);
    assert_eq!(row[10], inside);
    assert_eq!(row[130], [255, 255, 255, 255]);

    // Hiding the base layer hides the entire clipping group.
    doc.layers[0].visible = false;
    assert_eq!(doc.sample(10, 10), [255, 255, 255, 255]);
    assert_eq!(scan.render(&doc.layers, 0, 10, [255; 4])[10], [255; 4]);

    // GPU scene records SrcAtop for W3C clipped children and DestIn mask for clipped Add.
    doc.layers[0].visible = true;
    let recorded = scene(&doc, 0., 1.);
    let has_src_atop = recorded.commands().iter().any(|cmd| {
        matches!(cmd, Command::PushGroup(id) if recorded.group(*id).composite.blend.compose == Compose::SrcAtop)
    });
    let has_dest_in = recorded.commands().iter().any(|cmd| {
        matches!(cmd, Command::PushGroup(id) if recorded.group(*id).composite.blend.compose == Compose::DestIn)
    });
    assert!(has_src_atop && has_dest_in);
}
