use std::collections::BTreeMap;
use std::sync::Arc;

use xilem::Color;
use xilem::kurbo::Point;
use xilem::{
    kurbo::{Affine, Rect},
    masonry::imaging::{Painter, record::Scene},
    peniko::{Blob, ImageAlphaType, ImageBrush, ImageData, ImageFormat, ImageQuality},
};

use crate::document::{Blend, Document, EDGE, Layer, LayerId, Tile, TileKey};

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
        for layer in doc.layers.iter().filter(|l| l.visible) {
            let grouped =
                layer.blend != Blend::Normal || (layer.is_vector() && layer.opacity < 100);
            if grouped {
                use xilem::{
                    masonry::imaging::{Composite, GroupRef},
                    peniko::Mix,
                };
                let mix = match layer.blend {
                    Blend::Multiply => Mix::Multiply,
                    Blend::Screen => Mix::Screen,
                    Blend::Normal => Mix::Normal,
                };
                let params = Composite::new(mix.into(), f32::from(layer.opacity) / 100.);
                painter.push_group(GroupRef::new().with_composite(params));
            }
            if layer.is_vector() {
                draw_paths(painter, layer, transform, visible);
            } else {
                let opacity = if grouped { 100 } else { layer.opacity };
                self.draw_tiles(painter, layer, transform, visible, opacity);
            }
            if grouped {
                painter.pop_group()
            }
        }
    }

    fn draw_tiles(
        &mut self,
        painter: &mut Painter<'_, Scene>,
        layer: &Layer,
        transform: Affine,
        visible: Rect,
        opacity: u8,
    ) {
        for (&key, tile) in layer.raster() {
            let rect = key.rect();
            if rect.intersect(visible).area() == 0. {
                continue;
            }
            let Tile::Pixels(tile) = tile else {
                let [r, g, b, alpha] = tile.pixel(0);
                let alpha = ((u16::from(alpha) * u16::from(opacity) + 50) / 100) as u8;
                painter
                    .fill(rect, Color::from_rgba8(r, g, b, alpha))
                    .transform(transform)
                    .draw();
                continue;
            };
            let brush = self
                .visible
                .entry((layer.id, key))
                .or_insert_with(|| image(tile));
            if brush.image.data.data().as_ptr() != tile.as_ptr() {
                *brush = image(tile)
            }

            brush.sampler.alpha = f32::from(opacity) / 100.;
            painter.draw_image(
                &*brush,
                transform * Affine::translate(rect.origin().to_vec2()),
            );
        }
    }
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
