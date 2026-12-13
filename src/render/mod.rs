//! Record the visible layer stack for the GPU. Vector layers replay paths
//! at the camera scale. Raster layers reuse visible tile images and average
//! fine detail when zoomed out. Placed images cache reduced mip levels so
//! downscaled artwork stays smooth. The export path uses the document directly.

use std::collections::BTreeMap;

use xilem::{
    Color,
    kurbo::{Affine, Point, Rect},
    masonry::imaging::{ClipRef, Composite, GroupRef, Painter, record::Scene},
    peniko::{BlendMode, Compose, ImageBrush, ImageQuality, Mix},
};

use crate::document::{Blend, Document, EDGE, Layer, LayerId, Placement, Tile, TileKey};

mod sampling;
#[cfg(test)]
mod tests;

use sampling::{PlacedMip, Sampling, TileImage};

#[derive(Default)]
pub struct Images {
    pub(crate) placement_preview: Option<(LayerId, Placement)>,
    pub(crate) blend_preview: Option<(LayerId, Blend)>,
    visible: BTreeMap<(LayerId, TileKey), TileImage>,
    placed: BTreeMap<LayerId, PlacedMip>,
}

impl Images {
    pub fn draw(
        &mut self,
        painter: &mut Painter<'_, Scene>,
        doc: &Document,
        transform: Affine,
        clip: Rect,
        device_scale: f64,
    ) {
        let preview = self.placement_preview.take();
        let blend_preview = self.blend_preview.take();
        let sampling = Sampling::for_camera(transform, device_scale);
        let visible = transform.inverse().transform_rect_bbox(clip);
        self.visible.retain(|(id, key), _| {
            key.rect().intersect(visible).area() > 0.
                && doc.layer(*id).is_some_and(|l| {
                    l.visible
                        && l.opacity > 0
                        && l.is_raster()
                        && matches!(l.raster().get(key), Some(Tile::Pixels(_)))
                })
        });
        self.placed.retain(|id, _| {
            doc.layer(*id)
                .is_some_and(|l| l.visible && l.opacity > 0 && l.image().is_some())
        });

        let mut index = 0;
        while index < doc.layers.len() {
            let base = &doc.layers[index];
            let mut end = index + 1;
            while end < doc.layers.len() && doc.layers[end].clipped {
                end += 1;
            }
            let children = &doc.layers[index + 1..end];
            index = end;
            if !base.visible || base.opacity == 0 {
                continue;
            }
            let base_blend = effective_blend(base, blend_preview);
            let base_composite = layer_composite(base_blend, base.opacity, Compose::SrcOver);
            let has_visible_children = children.iter().any(|c| c.visible && c.opacity > 0);
            if !has_visible_children {
                self.draw_layer(
                    painter,
                    base,
                    base_composite,
                    preview,
                    transform,
                    clip,
                    visible,
                    sampling,
                    device_scale,
                );
                continue;
            }

            // Isolate the base and its clipped stack once so base alpha masks
            // every child before blending the group onto the backdrop.
            painter.push_group(GroupRef::new().with_composite(base_composite));
            let normal = Composite::new(Compose::SrcOver.into(), 1.);
            self.draw_layer(
                painter,
                base,
                normal,
                preview,
                transform,
                clip,
                visible,
                sampling,
                device_scale,
            );
            for child in children.iter().filter(|c| c.visible && c.opacity > 0) {
                let child_blend = effective_blend(child, blend_preview);
                if child_blend == Blend::Add {
                    // Mask additive glow by base alpha so light never spills past the silhouette.
                    painter.push_group(
                        GroupRef::new().with_composite(Composite::new(Compose::Plus.into(), 1.)),
                    );
                    let child_normal =
                        Composite::new(Compose::SrcOver.into(), f32::from(child.opacity) / 100.);
                    self.draw_layer(
                        painter,
                        child,
                        child_normal,
                        preview,
                        transform,
                        clip,
                        visible,
                        sampling,
                        device_scale,
                    );
                    painter.push_group(
                        GroupRef::new().with_composite(Composite::new(Compose::DestIn.into(), 1.)),
                    );
                    self.draw_layer(
                        painter,
                        base,
                        normal,
                        preview,
                        transform,
                        clip,
                        visible,
                        sampling,
                        device_scale,
                    );
                    painter.pop_group();
                    painter.pop_group();
                } else {
                    let child_composite =
                        layer_composite(child_blend, child.opacity, Compose::SrcAtop);
                    self.draw_layer(
                        painter,
                        child,
                        child_composite,
                        preview,
                        transform,
                        clip,
                        visible,
                        sampling,
                        device_scale,
                    );
                }
            }
            painter.pop_group();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_layer(
        &mut self,
        painter: &mut Painter<'_, Scene>,
        layer: &Layer,
        composite: Composite,
        preview: Option<(LayerId, Placement)>,
        transform: Affine,
        clip: Rect,
        visible: Rect,
        sampling: Sampling,
        device_scale: f64,
    ) {
        if let Some(image) = layer.image() {
            painter.push_group(GroupRef::new().with_composite(composite));
            let mut placed = image.clone();
            if let Some((id, placement)) = preview
                && id == layer.id
            {
                placed.placement = placement;
            }
            let image_transform = transform * placed.transform();
            let image_sampling = Sampling::for_camera(image_transform, device_scale);
            let cached = self
                .placed
                .entry(layer.id)
                .or_insert_with(|| PlacedMip::new(&placed.data, image_sampling));
            if !cached.matches(&placed.data, image_sampling) {
                *cached = PlacedMip::new(&placed.data, image_sampling);
            }
            let scale_x = f64::from(placed.data.width) / f64::from(cached.image.width);
            let scale_y = f64::from(placed.data.height) / f64::from(cached.image.height);
            let brush = ImageBrush::new(cached.image.clone()).with_quality(
                if image_sampling.quality == ImageQuality::Low {
                    ImageQuality::Low
                } else {
                    ImageQuality::Medium
                },
            );
            painter.draw_image(
                &brush,
                image_transform * Affine::scale_non_uniform(scale_x, scale_y),
            );
            painter.pop_group();
        } else if layer.is_vector() {
            let grouped = composite.blend != BlendMode::default()
                || (composite.alpha - 1.).abs() > f32::EPSILON;
            if grouped {
                painter.push_group(GroupRef::new().with_composite(composite));
            }
            draw_paths(painter, layer, transform, visible);
            if grouped {
                painter.pop_group();
            }
        } else {
            self.draw_tiles(
                painter, layer, composite, transform, clip, visible, sampling,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tiles(
        &mut self,
        painter: &mut Painter<'_, Scene>,
        layer: &Layer,
        composite: Composite,
        transform: Affine,
        clip: Rect,
        visible: Rect,
        sampling: Sampling,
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
                    let image = self
                        .visible
                        .entry((layer.id, key))
                        .or_insert_with(|| TileImage::new(tile, sampling));
                    if !image.matches(tile, sampling) {
                        *image = TileImage::new(tile, sampling);
                    }
                    painter
                        .fill(paint_bounds, &image.brush)
                        .brush_transform(Some(sampling.transform(tile_transform)))
                        .draw();
                }
            }
            painter.pop_group();
        }
        painter.pop_group();
    }
}

fn effective_blend(layer: &Layer, preview: Option<(LayerId, Blend)>) -> Blend {
    match preview {
        Some((id, blend)) if id == layer.id => blend,
        _ => layer.blend,
    }
}

fn layer_composite(blend: Blend, opacity: u8, compose: Compose) -> Composite {
    let alpha = f32::from(opacity) / 100.;
    if blend == Blend::Add {
        return Composite::new(Compose::Plus.into(), alpha);
    }
    let mix = match blend {
        Blend::Normal | Blend::Add => Mix::Normal,
        Blend::Multiply => Mix::Multiply,
        Blend::Screen => Mix::Screen,
        Blend::Overlay => Mix::Overlay,
        Blend::Darken => Mix::Darken,
        Blend::Lighten => Mix::Lighten,
        Blend::ColorDodge => Mix::ColorDodge,
        Blend::ColorBurn => Mix::ColorBurn,
        Blend::HardLight => Mix::HardLight,
        Blend::SoftLight => Mix::SoftLight,
        Blend::Hue => Mix::Hue,
        Blend::Saturation => Mix::Saturation,
        Blend::Color => Mix::Color,
        Blend::Luminosity => Mix::Luminosity,
    };
    Composite::new(BlendMode::new(mix, compose), alpha)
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
