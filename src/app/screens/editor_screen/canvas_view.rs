use std::f64::consts::PI;
use std::f64::consts::TAU;

use understory_view2d::Viewport2D;
use xilem::masonry::core::CursorIcon;
use xilem::{
    Color, WidgetView,
    core::memoize,
    kurbo::{Affine, Point, Rect, Size, Stroke, Vec2},
    masonry::imaging::{Composite, GroupRef, Painter, record::Scene},
    peniko::{Fill, Gradient, ImageBrush, ImageQuality, Mix},
    view::{canvas, resize_observer, zstack},
};

use crate::App;
use crate::app::TouchMode;
use crate::app::preferences::{CursorStyle, Preferences};
use crate::app::widgets::{PointerAreaView, PointerCursor, TipOutline, handles::Handles};
use crate::document::{Blend, Document};
use crate::editor::{LassoFillMode, Tool, TransformMode};
use crate::render::{Images, draw_ink};

use super::{
    EditorScreen, Gesture,
    transform::{draw_handle_set, draw_handles},
};

pub struct CanvasView {
    pub(crate) page: Rect,
    pub angle: f64,
    pub mirrored: bool,
    pub viewport: Viewport2D,
    images: Images,
    pub(crate) scene_builds: u64,
    pub(super) auto_fit: bool,
}

impl CanvasView {
    pub fn new(doc: &Document) -> Self {
        let mut viewport = Viewport2D::new(Rect::ZERO);
        viewport.set_zoom_limits(0.02, 32.);
        Self {
            mirrored: false,
            angle: 0.,
            page: doc.frame_rect(),
            viewport,
            images: Images::default(),
            scene_builds: 0,
            auto_fit: true,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn content(
        editor: &EditorScreen,
        touch: TouchMode,
        prefs: Preferences,
        document_generation: Option<u64>,
        blend_preview: Option<Blend>,
        value_check: bool,
        size_preview: bool,
        overlay_epoch: u64,
    ) -> impl WidgetView<App> + use<> {
        let radius =
            f64::from(editor.session.tool_diameter()) * editor.canvas.viewport.zoom() * 0.5;
        let cursor = match editor.tool() {
            _ if matches!(editor.gesture, Gesture::Pan(_)) => {
                PointerCursor::Icon(CursorIcon::Grabbing)
            }
            tool if !matches!(tool, Tool::Zoom | Tool::Hand | Tool::Rotate)
                && editor.session.liquify_draft().is_some() =>
            {
                let liquify = editor.session.liquify_draft().expect("checked");
                PointerCursor::Eraser {
                    radius: f64::from(liquify.diameter) * editor.canvas.viewport.zoom() * 0.5,
                    accent: prefs.scheme.palette().accent,
                    show_dot: true,
                    preview_center: size_preview,
                }
            }
            tool if !matches!(tool, Tool::Zoom | Tool::Hand | Tool::Rotate)
                && editor.session.floating().is_some() =>
            {
                let floating = editor.session.floating().expect("checked");
                let camera = editor.canvas.transform();
                if let Gesture::Float(drag) = &editor.gesture {
                    PointerCursor::Icon(drag.mode.cursor(drag.preview.center, camera))
                } else if floating.mode == TransformMode::Move {
                    if let Some(selection) = floating.original_selection() {
                        let mask_xf = camera
                            * floating.mask_transform(
                                floating.image.placement,
                                floating.scale_x,
                                floating.scale_y,
                            );
                        PointerCursor::Selection {
                            selection: selection.clone(),
                            inverse: mask_xf.inverse(),
                            outside: CursorIcon::Default,
                        }
                    } else {
                        PointerCursor::Icon(CursorIcon::Move)
                    }
                } else {
                    PointerCursor::Transform(
                        Handles::with_edges(
                            floating.image.rect(),
                            floating.image.placement.center,
                            floating.box_transform(),
                            editor.canvas.viewport.zoom(),
                        )
                        .projected(camera),
                    )
                }
            }
            Tool::Brush | Tool::Eraser | Tool::Line | Tool::Rectangle | Tool::Ellipse
                if !prefs.show_ring =>
            {
                PointerCursor::Icon(CursorIcon::Crosshair)
            }
            Tool::Brush | Tool::Line | Tool::Rectangle | Tool::Ellipse => PointerCursor::Brush {
                outline: TipOutline::from_brush(
                    editor.session.brush,
                    radius,
                    editor.canvas.angle,
                    prefs.cursor_style == CursorStyle::Shape,
                    prefs.cursor_dot,
                ),
                preview_center: size_preview,
            },
            Tool::Eraser if editor.session.current_layer().is_vector() => {
                PointerCursor::Icon(CursorIcon::Crosshair)
            }
            Tool::Eraser => PointerCursor::Eraser {
                radius,
                accent: prefs.scheme.palette().accent,
                show_dot: prefs.cursor_dot,
                preview_center: size_preview,
            },
            Tool::Zoom => PointerCursor::Icon(CursorIcon::ZoomIn),
            Tool::Hand => PointerCursor::Icon(CursorIcon::Grab),
            Tool::Rotate => PointerCursor::Icon(CursorIcon::AllScroll),
            Tool::Object => {
                let layer = editor.session.current_layer();
                let camera = editor.canvas.transform();
                if let Gesture::Image(drag) = &editor.gesture {
                    PointerCursor::Icon(drag.mode.cursor(drag.preview.center, camera))
                } else if let Some(image) = layer.image() {
                    if layer.visible && !layer.locked {
                        if editor.image_focused() {
                            PointerCursor::Transform(
                                Handles::new(image, editor.canvas.viewport.zoom())
                                    .projected(camera),
                            )
                        } else {
                            PointerCursor::Icon(CursorIcon::Default)
                        }
                    } else {
                        PointerCursor::Icon(CursorIcon::NotAllowed)
                    }
                } else {
                    PointerCursor::Icon(CursorIcon::Move)
                }
            }
            Tool::Picker => PointerCursor::Icon(CursorIcon::Cell),
            Tool::Select | Tool::Lasso
                if editor.session.selection.is_some()
                    && !matches!(editor.gesture, Gesture::Select(..) | Gesture::Lasso(_))
                    && editor.session.current_layer().is_raster() =>
            {
                let selection = editor.session.selection.as_ref().expect("checked").clone();
                PointerCursor::Selection {
                    selection,
                    inverse: editor.canvas.transform().inverse(),
                    outside: CursorIcon::Crosshair,
                }
            }
            Tool::Fill | Tool::Select | Tool::Lasso => PointerCursor::Icon(CursorIcon::Crosshair),
        };
        // Xilem runs a canvas's draw closure on every rebuild. A cursor
        // change, toast or folder dialog doesn't change the artwork. Live
        // gestures and selection previews can change without a history edit,
        // so give those a fresh key after every scene we actually recorded.
        let live = editor.busy()
            || editor.session.selection.is_some()
            || editor.session.floating().is_some()
            || editor.session.finish_draft().is_some()
            || editor.session.liquify_draft().is_some()
            || document_generation.is_none();
        let object = (editor.tool() == Tool::Object).then(|| {
            (
                editor.session.active(),
                editor.image_focused(),
                editor.session.selected_path().map(|path| path.bounds),
            )
        });
        let key = (
            document_generation,
            editor.session.revision(),
            editor.canvas.transform(),
            editor.canvas.viewport.view_rect(),
            prefs,
            object,
            blend_preview,
            value_check,
            overlay_epoch,
            live.then_some(editor.canvas.scene_builds),
        );
        resize_observer(
            |a: &mut App, size| {
                a.mark_chrome_dirty();
                a.drawing_editor().canvas.resize(size);
            },
            zstack((
                memoize(key, |_| {
                    canvas(|app: &mut App, ctx, scene, size| {
                        let prefs = app.display.current;
                        let blend_preview = app.layer_ui.blend_preview;
                        let value_check = match app.page {
                            crate::app::Page::Canvas => app.layer_ui.value_check,
                            crate::app::Page::Training => app
                                .training
                                .practice
                                .as_ref()
                                .is_some_and(|p| p.value_check),
                            _ => false,
                        };
                        let training_overlay = (app.page == crate::app::Page::Training)
                            .then(|| {
                                app.training
                                    .practice
                                    .as_ref()
                                    .and_then(|p| p.canvas_overlay())
                            })
                            .flatten();
                        let editor = app.drawing_editor();
                        // Swapping a drill or document while the canvas widget keeps the
                        // same bounds won't trigger ResizeObserver, so fit here on frame 1.
                        editor.canvas.resize(size);
                        editor.canvas.scene_builds += 1;
                        if let Gesture::Image(drag) = &editor.gesture {
                            editor.canvas.images.placement_preview =
                                Some((editor.session.active(), drag.preview));
                        }
                        if matches!(editor.gesture, Gesture::PinchPath { .. })
                            && let Some(index) = editor.session.selected_path_index()
                        {
                            editor.canvas.images.hidden_path =
                                Some((editor.session.active(), index));
                        }
                        if let Some(blend) = blend_preview {
                            editor.canvas.images.blend_preview =
                                Some((editor.session.active(), blend));
                        }
                        editor.canvas.render(
                            scene,
                            size,
                            &editor.session.document,
                            ctx.scale_factor(),
                            prefs.surround.color(),
                            value_check,
                        );
                        let mut painter = Painter::new(scene);
                        let transform = editor.canvas.transform();
                        let scale = editor.canvas.viewport.zoom();
                        painter.push_fill_clip(size.to_rect());
                        if let Some(overlay) = training_overlay {
                            overlay.paint(
                                &mut painter,
                                editor.session.document.frame_rect(),
                                transform,
                                scale,
                                prefs.scheme.palette(),
                            );
                        }
                        draw_lasso_fill_preview(
                            editor,
                            &mut painter,
                            transform,
                            scale,
                            prefs.light_selection,
                        );
                        if let Some(path) = editor.outline() {
                            let color = if prefs.light_selection {
                                Color::WHITE
                            } else {
                                Color::BLACK
                            };
                            // Keep the outline one logical pixel wide at every camera zoom.
                            painter
                                .stroke(path.as_ref(), &Stroke::new(1. / scale), color)
                                .transform(transform)
                                .draw();
                        }
                        if let Some(floating) = editor.session.floating() {
                            let (placement, scale_x, scale_y, dragging) =
                                if let Gesture::Float(drag) = &editor.gesture {
                                    (drag.preview, drag.scale_x, drag.scale_y, true)
                                } else {
                                    (
                                        floating.image.placement,
                                        floating.scale_x,
                                        floating.scale_y,
                                        false,
                                    )
                                };
                            let preview_xf =
                                transform * floating.preview_transform(placement, scale_x, scale_y);
                            let coeffs = preview_xf.as_coeffs();
                            let zoom = preview_xf.determinant().abs().sqrt() * ctx.scale_factor();
                            let rotated = coeffs[1].abs() > 1e-5 || coeffs[2].abs() > 1e-5;
                            let crisp = !rotated && (zoom >= 3. || (zoom - 1.).abs() < 1e-3);
                            let brush = ImageBrush::new(floating.image.data.clone()).with_quality(
                                if crisp {
                                    ImageQuality::Low
                                } else {
                                    ImageQuality::Medium
                                },
                            );
                            painter.draw_image(&brush, preview_xf);
                            if floating.mode == TransformMode::Move {
                                // Quick move displays only the selection's own silhouette
                                // (never a rectangular transform cage until Ctrl+T / T).
                                if let Some(selection) = floating.original_selection() {
                                    let mask_xf =
                                        floating.mask_transform(placement, scale_x, scale_y);
                                    let color = if prefs.light_selection {
                                        Color::WHITE
                                    } else {
                                        Color::BLACK
                                    };
                                    if let Some(outline) = selection.polygon() {
                                        let path = mask_xf * outline.clone();
                                        painter
                                            .stroke(&path, &Stroke::new(1. / scale), color)
                                            .transform(transform)
                                            .draw();
                                    } else {
                                        painter
                                            .stroke(
                                                selection.bounds,
                                                &Stroke::new(1. / scale),
                                                color,
                                            )
                                            .transform(transform * mask_xf)
                                            .draw();
                                    }
                                }
                            } else {
                                let handles = Handles::with_edges(
                                    floating.image.rect(),
                                    placement.center,
                                    floating.box_transform_for(placement, scale_x, scale_y),
                                    scale,
                                );
                                draw_handle_set(
                                    &mut painter,
                                    handles,
                                    transform,
                                    prefs.scheme.palette().accent,
                                    dragging,
                                );
                            }
                        }
                        let layer = editor.session.current_layer();
                        if editor.image_focused()
                            && let Some(image) = layer.image()
                        {
                            let mut image = image.clone();
                            let dragging = matches!(editor.gesture, Gesture::Image(_));
                            if let Gesture::Image(drag) = &editor.gesture {
                                image.placement = drag.preview;
                            }
                            draw_handles(
                                &mut painter,
                                &image,
                                transform,
                                scale,
                                prefs.scheme.palette().accent,
                                dragging,
                            );
                        }
                        editor.draw_path_preview(&mut painter, transform, scale);
                        if let Some(points) = editor.outline_preview() {
                            let clip =
                                editor.session.document.paint_bounds().intersect(
                                    transform.inverse().transform_rect_bbox(size.to_rect()),
                                );
                            painter.push_fill_clip_transformed(clip, transform);
                            draw_ink(
                                &mut painter,
                                &points,
                                None,
                                editor.session.brush.diameter,
                                editor.session.vector_color(),
                                transform,
                            );
                            painter.pop_clip();
                        }
                        painter.pop_clip();
                    })
                    .alt_text("Drawing surface")
                }),
                PointerAreaView::canvas(App::pointer, App::paint_motion, cursor, touch),
            )),
        )
    }

    fn orientation(&self) -> Affine {
        let origin = self.viewport.view_rect().center().to_vec2();
        Affine::translate(origin)
            * Affine::rotate(self.angle)
            * Affine::scale_non_uniform(if self.mirrored { -1. } else { 1. }, 1.)
            * Affine::translate(-origin)
    }

    pub(in crate::app) fn transform(&self) -> Affine {
        self.orientation()
            * Affine::translate(self.viewport.world_to_view_point(Point::ORIGIN).to_vec2())
            * Affine::scale(self.viewport.zoom())
    }

    pub fn document_point(&self, point: Point) -> Point {
        self.transform().inverse() * point
    }

    pub fn document_azimuth(&self, screen_azimuth: f64) -> f64 {
        let dir = Vec2::from_angle(screen_azimuth);
        let inv = self.transform().inverse();
        let origin = inv * Point::ORIGIN;
        let mapped = inv * Point::new(dir.x, dir.y) - origin;
        if mapped.hypot2() > 1e-12 {
            mapped.atan2()
        } else {
            screen_azimuth
        }
    }

    pub fn zoom(&mut self, anchor: Point, factor: f64) {
        self.auto_fit = false;
        self.viewport
            .zoom_about_view_point(self.orientation().inverse() * anchor, factor)
    }

    pub fn pan(&mut self, delta: Vec2) {
        self.auto_fit = false;
        let inverse = self.orientation().inverse();
        self.viewport
            .pan_by_view(inverse * delta.to_point() - inverse * Point::ORIGIN);
    }

    pub fn navigate(&mut self, anchor: Point, delta: Vec2, factor: f64, radians: f64) {
        if !anchor.is_finite() || !delta.is_finite() || !factor.is_finite() || !radians.is_finite()
        {
            return;
        }
        let fixed = self.document_point(anchor);
        self.zoom(anchor, factor.clamp(0.25, 4.));
        self.turn(radians);
        self.pan(anchor + delta - self.transform() * fixed);
    }

    pub fn turn(&mut self, delta: f64) {
        self.auto_fit = false;
        self.angle = (self.angle + delta + PI).rem_euclid(TAU) - PI;
    }

    pub fn fit(&mut self) {
        self.auto_fit = true;
        let size = self.viewport.view_rect().size();
        let page = Affine::rotate(self.angle).transform_rect_bbox(self.page);
        let zoom = ((size.width - 40.) / page.width()).min((size.height - 40.) / page.height());
        self.viewport.set_zoom(zoom.clamp(0.02, 1.));
        self.viewport.center_on(self.page.center());
    }

    pub(crate) fn resize(&mut self, size: Size) {
        let old = self.viewport.view_rect();
        if old.size() == size || size.width <= 0. || size.height <= 0. {
            return;
        }
        let center = self.viewport.view_to_world_point(old.center());
        self.viewport.set_view_rect(size.to_rect());
        if self.auto_fit || old.area() == 0. {
            self.fit()
        } else {
            self.viewport.center_on(center)
        }
    }

    fn render(
        &mut self,
        scene: &mut Scene,
        size: Size,
        document: &Document,
        device_scale: f64,
        surround: Color,
        value_check: bool,
    ) {
        let transform = self.transform();
        let zoom = self.viewport.zoom();
        let mut painter = Painter::new(scene);
        painter.fill_rect(size.to_rect(), surround);
        painter.push_fill_clip(size.to_rect());
        if document.frame.infinite {
            painter.fill_rect(size.to_rect(), Color::WHITE);
        } else {
            // Soft layered paper shadow lifts the canvas off the surround without visual noise.
            let spread = 1. / zoom;
            for (pad, dy, alpha) in [(10., 4., 0.08), (4., 2., 0.16)] {
                let shadow =
                    self.page.inflate(pad * spread, pad * spread) + Vec2::new(0., dy * spread);
                painter
                    .fill(shadow, Color::BLACK.with_alpha(alpha))
                    .transform(transform)
                    .draw();
            }
            painter.push_fill_clip_transformed(self.page, transform);
            painter
                .fill(self.page, Color::WHITE)
                .transform(transform)
                .draw();
        }
        self.images.draw(
            &mut painter,
            document,
            transform,
            size.to_rect(),
            device_scale,
        );
        if value_check {
            // Desaturate the composited preview using W3C luminance without changing document colors.
            painter.push_group(
                GroupRef::new().with_composite(Composite::new(Mix::Saturation.into(), 1.)),
            );
            painter.fill_rect(size.to_rect(), Color::from_rgb8(128, 128, 128));
            painter.pop_group();
        }
        if document.frame.infinite {
            painter
                .stroke(
                    self.page,
                    &Stroke::new(1. / zoom),
                    Color::from_rgba8(38, 80, 72, 155),
                )
                .transform(transform)
                .draw();
        } else {
            painter.pop_clip();
        }
        painter.pop_clip();
    }

    /// Project the whole document into the Home thumbnail without moving the camera.
    pub fn preview(&mut self, scene: &mut Scene, size: Size, doc: &Document, device_scale: f64) {
        let mut preview = Viewport2D::new(size.to_rect());
        preview.set_zoom_limits(0.001, 32.);
        preview.fit_rect(self.page);
        let paper = preview.world_to_view_rect(self.page);
        let mut painter = Painter::new(scene);
        painter.push_fill_clip(paper);
        painter.fill_rect(paper, Color::WHITE);
        let transform = Affine::translate(paper.origin().to_vec2())
            * Affine::scale(preview.zoom())
            * Affine::translate(-self.page.origin().to_vec2());
        self.images
            .draw(&mut painter, doc, transform, size.to_rect(), device_scale);
        painter.pop_clip();
    }
}

impl EditorScreen {
    fn draw_path_preview(&self, painter: &mut Painter<'_, Scene>, transform: Affine, scale: f64) {
        if let Gesture::Ink { points, widths, .. } = &self.gesture {
            draw_ink(
                painter,
                points,
                Some(widths.as_slice()),
                self.session.brush.diameter,
                self.session.vector_color(),
                transform,
            );
        }
        if self.tool() == Tool::Object
            && let Some(path) = self.session.selected_path()
        {
            let mut bounds = path.bounds;
            if let Gesture::PinchPath {
                grab,
                offset,
                radius,
            } = self.gesture
                && let Ok(preview) = path.pinched(grab, offset, radius)
            {
                bounds = preview.bounds;
                crate::render::draw_ink(
                    painter,
                    &preview.points,
                    preview.widths.as_deref(),
                    preview.width,
                    preview.color,
                    transform,
                );
            }
            let offset = match self.gesture {
                Gesture::MovePath { offset, .. } => offset,
                _ => Vec2::ZERO,
            };
            painter
                .stroke(
                    bounds + offset,
                    &Stroke::new(1.5 / scale),
                    Color::from_rgb8(43, 180, 138),
                )
                .transform(transform)
                .draw();
        }
    }
}

fn draw_lasso_fill_preview(
    editor: &EditorScreen,
    painter: &mut Painter<'_, Scene>,
    transform: Affine,
    scale: f64,
    light_selection: bool,
) {
    let Some((path, origin, farthest, mode)) = editor.lasso_fill_preview() else {
        return;
    };
    let mut closed = path.clone();
    closed.close_path();
    let clip = editor
        .session
        .selection
        .as_ref()
        .map_or_else(|| editor.session.document.paint_bounds(), |s| s.bounds)
        .intersect(editor.session.document.paint_bounds());
    painter.push_fill_clip_transformed(clip, transform);
    let sel_poly = editor.session.selection.as_ref().and_then(|s| s.polygon());
    if let Some(poly) = sel_poly {
        painter.push_fill_clip_transformed(poly, transform);
    }
    let alpha = (u32::from(editor.session.brush.opacity) * 255 / 100).clamp(24, 255) as u8;
    let rim = if mode == LassoFillMode::Cut {
        Color::from_rgba8(235, 102, 92, 220)
    } else if light_selection {
        Color::WHITE.with_alpha(0.7)
    } else {
        Color::BLACK.with_alpha(0.65)
    };
    match mode {
        LassoFillMode::Cut => {
            painter
                .fill(&closed, Color::from_rgba8(235, 102, 92, 68))
                .fill_rule(Fill::EvenOdd)
                .transform(transform)
                .draw();
        }
        LassoFillMode::Paint => {
            let [r, g, b, _] = editor.session.brush.ink;
            painter
                .fill(&closed, Color::from_rgba8(r, g, b, alpha))
                .fill_rule(Fill::EvenOdd)
                .transform(transform)
                .draw();
        }
        LassoFillMode::Gradient => {
            let [r0, g0, b0, _] = editor.session.brush.ink;
            let [r1, g1, b1, _] = editor.session.secondary_ink;
            let c0 = Color::from_rgba8(r0, g0, b0, alpha);
            let c1 = Color::from_rgba8(r1, g1, b1, alpha);
            if (farthest - origin).hypot2() > 1. {
                let grad = Gradient::new_linear(origin, farthest).with_stops([(0., c0), (1., c1)]);
                painter
                    .fill(&closed, &grad)
                    .fill_rule(Fill::EvenOdd)
                    .transform(transform)
                    .draw();
            } else {
                painter
                    .fill(&closed, c0)
                    .fill_rule(Fill::EvenOdd)
                    .transform(transform)
                    .draw();
            }
        }
    }
    painter
        .stroke(&closed, &Stroke::new(1. / scale), rim)
        .transform(transform)
        .draw();
    if sel_poly.is_some() {
        painter.pop_clip();
    }
    painter.pop_clip();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redraw_preserves_zoom_anchor_and_pan() {
        let doc = Document::new("Test".into(), 1600, 1000).unwrap();
        let mut canvas = CanvasView::new(&doc);
        let size = Size::new(820., 610.);
        canvas.resize(size);
        let anchor = Point::new(211., 205.);
        let world = canvas.viewport.view_to_world_point(anchor);
        canvas.viewport.zoom_about_view_point(anchor, 1.3);
        canvas.resize(size);
        assert!(canvas.viewport.world_to_view_point(world).distance(anchor) < 1e-6);
        let delta = Vec2::new(60., 15.);
        canvas.viewport.pan_by_view(delta);
        assert!(
            canvas
                .viewport
                .world_to_view_point(world)
                .distance(anchor + delta)
                < 1e-6
        );
    }

    #[test]
    fn rotated_mirrored_view_keeps_zoom_and_pan_under_pen() {
        let doc = Document::new("Test".into(), 1600, 2000).unwrap();
        let mut c = CanvasView::new(&doc);
        c.resize(Size::new(844., 618.));
        c.mirrored = true;
        c.turn(0.7);
        let p = Point::new(364., 232.);
        let world = c.document_point(p);
        c.zoom(p, 1.7);
        assert!((c.transform() * world).distance(p) < 1e-6);
        c.pan(Vec2::new(-93., 17.));
        assert!((c.transform() * world).distance(p + (-93., 17.)) < 1e-6);
        let pivot = Point::new(250., 196.);
        let fixed = c.document_point(pivot);
        let delta = Vec2::new(22., -17.);
        c.navigate(pivot, delta, 1.24, -0.43);
        assert!((c.transform() * fixed).distance(pivot + delta) < 1e-6);
        c.fit();
        let bounds = c.transform().transform_rect_bbox(c.page);
        assert!(bounds.x0 >= 19.999 && bounds.y0 >= 19.999);
    }
}
