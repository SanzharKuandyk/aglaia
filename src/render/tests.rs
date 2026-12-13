use std::sync::Arc;

use masonry_imaging::{ImageRenderer, PreparedFrame, image_render::new_headless_renderer};
use xilem::{
    Color,
    kurbo::{Affine, Rect},
    masonry::imaging::{
        Painter,
        record::{Clip, Command, Scene},
    },
    peniko::Compose,
};

use crate::document::{Document, EDGE, TILE_BYTES, Tile, TileKey};

use super::Images;

const CLIP: Rect = Rect::new(0., 0., 128., 128.);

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
    Images::default().draw(&mut painter, doc, camera, CLIP);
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
    let mut renderer = new_headless_renderer().unwrap();
    const SIDE: u32 = 160;
    for (alpha, opacity) in [(255, 100), (163, 59)] {
        let doc = mixed_tiles(alpha, opacity);
        let expected = doc.sample(-1, -1);
        for (angle, mirror) in [(0., 1.), (0., -1.), (0.52, -1.)] {
            let scene = scene(&doc, angle, mirror);
            let mut frame = PreparedFrame::new(SIDE, SIDE, 1.25, Color::WHITE, &scene, &[]);
            let image = renderer.render_source(&mut frame, SIDE, SIDE).unwrap();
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
