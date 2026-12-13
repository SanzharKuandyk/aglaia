use std::collections::BTreeMap;
use std::sync::Arc;

use xilem::{
    Color,
    kurbo::{Affine, Point, Rect},
    masonry::imaging::{ClipRef, Composite, GroupRef, Painter, record::Scene},
    peniko::{
        Blob, Compose, ImageAlphaType, ImageBrush, ImageData, ImageFormat, ImageQuality, Mix,
    },
};

use crate::document::{Blend, Document, EDGE, Layer, LayerId, Tile, TileKey};

#[cfg(test)]
mod tests;

#[derive(Default)]
pub struct Images {
    visible: BTreeMap<(LayerId, TileKey), ImageBrush>,
}

fn image(tile: &Arc<Vec<u8>>) -> ImageBrush {
    ImageBrush::new(ImageData {
        data: Blob::new(tile.clone()),
        width: EDGE,
        height: EDGE,
        format: ImageFormat::Rgba8,
        alpha_type: ImageAlphaType::Alpha,
    })
    .with_quality(ImageQuality::Low)
}

impl Images {
    pub fn draw(
        &mut self,
        painter: &mut Painter<'_, Scene>,
        doc: &Document,
        transform: Affine,
        clip: Rect,
    ) {
        let visible = transform.inverse().transform_rect_bbox(clip);
        // An image holds its Arc alive. Pointer equality is therefore a valid identity
        // check even after history exchanges and copy-on-write mutations.
        self.visible.retain(|(id, key), _| {
            key.rect().intersect(visible).area() > 0.
                && doc.layer(*id).is_some_and(|l| {
                    l.visible
                        && !l.is_vector()
                        && matches!(l.raster().get(key), Some(Tile::Pixels(_)))
                })
        });
        for layer in doc.layers.iter().filter(|l| l.visible && l.opacity > 0) {
            let composite = layer_composite(layer);
            if layer.is_vector() {
                let grouped = layer.blend != Blend::Normal || layer.opacity < 100;
                if grouped {
                    painter.push_group(GroupRef::new().with_composite(composite));
                }
                draw_paths(painter, layer, transform, visible);
                if grouped {
                    painter.pop_group();
                }
            } else {
                self.draw_tiles(painter, layer, transform, clip, visible, composite);
            }
        }
    }

    fn draw_tiles(
        &mut self,
        painter: &mut Painter<'_, Scene>,
        layer: &Layer,
        transform: Affine,
        clip: Rect,
        visible: Rect,
        composite: Composite,
    ) {
        let tile_bounds = Rect::new(0., 0., f64::from(EDGE), f64::from(EDGE));
        let mut tiles = layer
            .raster()
            .iter()
            .filter(|(key, _)| key.rect().intersect(visible).area() > 0.)
            .peekable();
        if tiles.peek().is_none() {
            return;
        }

        // Adjacent clips partition device-pixel coverage. Add their premultiplied
        // contributions in isolation, then blend the layer at its opacity. Source-over
        // between tiles would leave background even where their coverages sum to one.
        painter.push_group(GroupRef::new().with_composite(composite));
        let accumulate = Composite::new(Compose::Plus.into(), 1.);
        for (&key, tile) in tiles {
            let tile_transform = transform * Affine::translate(key.rect().origin().to_vec2());
            let bounds = tile_transform
                .transform_rect_bbox(tile_bounds)
                .intersect(clip);
            if bounds.area() == 0. {
                continue;
            }
            painter.push_group(
                GroupRef::new()
                    .with_clip(ClipRef::fill(tile_bounds).with_transform(tile_transform))
                    .with_composite(accumulate),
            );

            // Give the paint a full sample under the clip's antialiased boundary.
            // Only the clip contributes coverage. Image sampling stays in tile space,
            // with the default Pad extend mode providing the last texel at the edge.
            let paint_bounds = bounds.inflate(1., 1.);
            match tile {
                Tile::Solid([r, g, b, a]) => {
                    painter.fill_rect(paint_bounds, Color::from_rgba8(*r, *g, *b, *a));
                }
                Tile::Pixels(tile) => {
                    let brush = self
                        .visible
                        .entry((layer.id, key))
                        .or_insert_with(|| image(tile));
                    if brush.image.data.data().as_ptr() != tile.as_ptr() {
                        *brush = image(tile);
                    }
                    painter
                        .fill(paint_bounds, &*brush)
                        .brush_transform(Some(tile_transform))
                        .draw();
                }
            }
            painter.pop_group();
        }
        painter.pop_group();
    }
}

fn layer_composite(layer: &Layer) -> Composite {
    let mix = match layer.blend {
        Blend::Multiply => Mix::Multiply,
        Blend::Screen => Mix::Screen,
        Blend::Normal => Mix::Normal,
    };
    Composite::new(mix.into(), f32::from(layer.opacity) / 100.)
}

pub fn draw_paths(
    painter: &mut Painter<'_, Scene>,
    layer: &Layer,
    transform: Affine,
    visible: Rect,
) {
    for path in layer
        .paths()
        .iter()
        .filter(|p| p.bounds.intersect(visible).area() > 0.)
    {
        draw_ink(painter, &path.points, path.width, path.color, transform);
    }
}

pub fn draw_ink(
    painter: &mut Painter<'_, Scene>,
    points: &[Point],
    width: u32,
    ink: [u8; 4],
    transform: Affine,
) {
    use xilem::kurbo::{BezPath, Cap, Circle, Join, Stroke};
    let Some((&first, rest)) = points.split_first() else {
        return;
    };
    let [r, g, b, a] = ink;
    let color = Color::from_rgba8(r, g, b, a);
    if rest.is_empty() {
        painter
            .fill(Circle::new(first, width as f64 * 0.5), color)
            .transform(transform)
            .draw();
        return;
    }
    let mut line = BezPath::new();
    line.move_to(first);
    for &point in rest {
        line.line_to(point)
    }
    let style = Stroke::new(width as f64)
        .with_caps(Cap::Round)
        .with_join(Join::Round);
    painter
        .stroke(&line, &style, color)
        .transform(transform)
        .draw();
}
