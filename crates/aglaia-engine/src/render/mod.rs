//! Record the visible layer stack for the GPU. Vector layers replay paths
//! at the camera scale. Raster layers reuse visible tile images and average
//! fine detail when zoomed out. Placed images cache reduced mip levels so
//! downscaled artwork stays smooth. The export path uses the document directly.

use std::collections::BTreeMap;

use xilem::{
    Color,
    kurbo::{Affine, Point, Rect},
    masonry::imaging::{ClipRef, Composite, GroupRef, Painter, record::Scene},
    peniko::{BlendMode, Compose, Mix},
};

use crate::document::{
    Blend, Document, EDGE, Layer, LayerId, Placement, Tile, TileKey, clip_group_end,
};

mod sampling;
#[cfg(test)]
pub(crate) mod tests;

use sampling::{PlacedMip, Sampling, TileImage};

#[derive(Default)]
pub struct Images {
    pub placement_preview: Option<(LayerId, Placement)>,
    pub blend_preview: Option<(LayerId, Blend)>,
    pub hidden_path: Option<(LayerId, usize)>,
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
        let hidden_path = self.hidden_path.take();
        let sampling = Sampling::for_camera(transform, device_scale);
        let visible = transform.inverse().transform_rect_bbox(clip);
        self.visible.retain(|(id, key), _| {
            key.rect().intersect(visible).area() > 0.
                && doc.layer(*id).is_some_and(|l| {
                    doc.is_layer_visible(l)
                        && l.opacity > 0
                        && l.is_raster()
                        && matches!(l.raster().get(key), Some(Tile::Pixels(_)))
                })
        });
        self.placed.retain(|id, _| {
            doc.layer(*id)
                .is_some_and(|l| doc.is_layer_visible(l) && l.opacity > 0 && l.image().is_some())
        });

        let mut index = 0;
        while index < doc.layers.len() {
            let base = &doc.layers[index];
            if base.is_folder() {
                index += 1;
                continue;
            }
            let end = clip_group_end(&doc.layers, index);
            let children = &doc.layers[index + 1..end];
            index = end;
            if !doc.is_layer_visible(base) || base.opacity == 0 {
                continue;
            }
            let base_blend = effective_blend(base, blend_preview);
            let base_composite = layer_composite(base_blend, base.opacity, Compose::SrcOver);
            let has_visible_children = children
                .iter()
                .any(|c| doc.is_layer_visible(c) && c.opacity > 0);
            if !has_visible_children {
                self.draw_layer(
                    painter,
                    base,
                    base_composite,
                    preview,
                    hidden_path,
                    transform,
                    clip,
                    visible,
                    sampling,
                    device_scale,
                );
                continue;
            }

            // Isolate the base and its non-Add clipped children once so base
            // alpha masks every child via SrcAtop without altering silhouette alpha.
            painter.push_group(GroupRef::new().with_composite(base_composite));
            let normal = Composite::new(Compose::SrcOver.into(), 1.);
            self.draw_layer(
                painter,
                base,
                normal,
                preview,
                hidden_path,
                transform,
                clip,
                visible,
                sampling,
                device_scale,
            );
            let mut add_children = Vec::new();
            for child in children
                .iter()
                .filter(|c| doc.is_layer_visible(c) && c.opacity > 0)
            {
                let child_blend = effective_blend(child, blend_preview);
                if child_blend == Blend::Add {
                    add_children.push(child);
                } else {
                    let child_composite =
                        layer_composite(child_blend, child.opacity, Compose::SrcAtop);
                    self.draw_layer(
                        painter,
                        child,
                        child_composite,
                        preview,
                        hidden_path,
                        transform,
                        clip,
                        visible,
                        sampling,
                        device_scale,
                    );
                }
            }
            painter.pop_group();

            // Composite clipped Add (Glow) layers onto the backdrop *after*
            // the base group so semi-transparent base alpha is never inflated.
            let base_alpha = f32::from(base.opacity) / 100.;
            for child in add_children {
                painter.push_group(
                    GroupRef::new().with_composite(Composite::new(Compose::Plus.into(), 1.)),
                );
                let child_normal = Composite::new(
                    Compose::SrcOver.into(),
                    (f32::from(child.opacity) / 100.) * base_alpha,
                );
                self.draw_layer(
                    painter,
                    child,
                    child_normal,
                    preview,
                    hidden_path,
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
                    hidden_path,
                    transform,
                    clip,
                    visible,
                    sampling,
                    device_scale,
                );
                painter.pop_group();
                painter.pop_group();
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_layer(
        &mut self,
        painter: &mut Painter<'_, Scene>,
        layer: &Layer,
        composite: Composite,
        preview: Option<(LayerId, Placement)>,
        hidden_path: Option<(LayerId, usize)>,
        transform: Affine,
        clip: Rect,
        visible: Rect,
        sampling: Sampling,
        device_scale: f64,
    ) {
        if let Some(image) = layer.image() {
            painter.push_group(GroupRef::new().with_composite(composite));
            let placement = match preview {
                Some((id, next)) if id == layer.id => next,
                _ => image.placement,
            };
            let image_transform = transform * image.transform_for(placement);
            let image_sampling = Sampling::for_camera(image_transform, device_scale);
            let cached = self
                .placed
                .entry(layer.id)
                .or_insert_with(|| PlacedMip::new(&image.data, image_sampling));
            cached.update(&image.data, image_sampling);
            let mip_scale = f64::from(cached.block());
            // Scale by the exact reduction block and clip to image.rect() so
            // trailing partial blocks on non-power-of-two images never shift geometry.
            painter.push_fill_clip_transformed(image.rect(), image_transform);
            painter.draw_image(&cached.brush, image_transform * Affine::scale(mip_scale));
            painter.pop_clip();
            painter.pop_group();
        } else if layer.is_vector() {
            let grouped = composite.blend != BlendMode::default()
                || (composite.alpha - 1.).abs() > f32::EPSILON;
            if grouped {
                painter.push_group(GroupRef::new().with_composite(composite));
            }
            let skip = hidden_path.and_then(|(id, idx)| (id == layer.id).then_some(idx));
            draw_paths_skipping(painter, layer, transform, visible, skip);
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
                    image.update(tile, sampling);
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
    draw_paths_skipping(painter, layer, transform, visible, None);
}

fn draw_paths_skipping(
    painter: &mut Painter<'_, Scene>,
    layer: &Layer,
    transform: Affine,
    visible: Rect,
    skip: Option<usize>,
) {
    for (_, path) in layer
        .paths()
        .iter()
        .enumerate()
        .filter(|&(index, p)| skip != Some(index) && p.bounds.intersect(visible).area() > 0.)
    {
        draw_ink(
            painter,
            &path.points,
            path.widths.as_deref(),
            path.width,
            path.color,
            transform,
        );
    }
}

pub fn draw_ink(
    painter: &mut Painter<'_, Scene>,
    points: &[Point],
    widths: Option<&[f32]>,
    width: u32,
    ink: [u8; 4],
    transform: Affine,
) {
    use crate::document::ink_outline;
    use xilem::kurbo::{Cap, Circle, Join, Stroke};
    let Some((&first, rest)) = points.split_first() else {
        return;
    };
    let [r, g, b, a] = ink;
    let color = Color::from_rgba8(r, g, b, a);
    if rest.is_empty() {
        let radius = widths
            .and_then(|ws| ws.first().copied())
            .map_or(width as f64 * 0.5, |w| f64::from(w) * 0.5);
        painter
            .fill(Circle::new(first, radius), color)
            .transform(transform)
            .draw();
        return;
    }
    let outline = ink_outline(points, widths, width);
    if widths.is_some() {
        painter.fill(&outline, color).transform(transform).draw();
    } else {
        let style = Stroke::new(width as f64)
            .with_caps(Cap::Round)
            .with_join(Join::Round);
        painter
            .stroke(&outline, &style, color)
            .transform(transform)
            .draw();
    }
}
