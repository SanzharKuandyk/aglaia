//! Hit testing and drawing share the same handle locations. Work in document
//! space so a mirrored or rotated camera changes neither the pivot nor angle.

use xilem::{
    Color,
    kurbo::{Affine, Circle, Line, Point, RoundedRect, Stroke},
    masonry::imaging::{Painter, record::Scene},
};

use crate::app::widgets::handles::{Drag, Handles, MIN_SIDE_HANDLE_PX};
use crate::document::{
    PlacedImage, Placement,
    image::{MAX_SCALE, MIN_SCALE},
};
use crate::editor::FloatingSelection;

pub(super) struct ImageDrag {
    start: Point,
    original: Placement,
    orig_scale_x: f64,
    orig_scale_y: f64,
    pub mode: Drag,
    pub preview: Placement,
    pub scale_x: f64,
    pub scale_y: f64,
}

impl ImageDrag {
    pub fn begin(image: &PlacedImage, at: Point, zoom: f64, focused: bool) -> Option<Self> {
        let handles = Handles::new(image, zoom);
        let original = image.placement;
        let mode = if focused {
            handles.hit(at, zoom)?
        } else {
            handles.contains(at, zoom).then_some(Drag::Move)?
        };
        Some(Self {
            start: at,
            original,
            orig_scale_x: original.scale,
            orig_scale_y: original.scale,
            mode,
            preview: original,
            scale_x: original.scale,
            scale_y: original.scale,
        })
    }

    pub fn begin_floating(floating: &FloatingSelection, at: Point, zoom: f64) -> Option<Self> {
        let handles = Handles::with_edges(
            floating.image.rect(),
            floating.image.placement.center,
            floating.box_transform(),
            zoom,
        );
        let mode = handles.hit(at, zoom)?;
        let original = floating.image.placement;
        Some(Self {
            start: at,
            original,
            orig_scale_x: floating.scale_x,
            orig_scale_y: floating.scale_y,
            mode,
            preview: original,
            scale_x: floating.scale_x,
            scale_y: floating.scale_y,
        })
    }

    /// Start moving a newly lifted floating selection immediately from `at`.
    pub fn begin_floating_move(floating: &FloatingSelection, at: Point) -> Self {
        let original = floating.image.placement;
        Self {
            start: at,
            original,
            orig_scale_x: floating.scale_x,
            orig_scale_y: floating.scale_y,
            mode: Drag::Move,
            preview: original,
            scale_x: floating.scale_x,
            scale_y: floating.scale_y,
        }
    }

    pub fn update(&mut self, at: Point) {
        let mut p = self.original;
        let mut sx = self.orig_scale_x;
        let mut sy = self.orig_scale_y;
        match self.mode {
            Drag::Move => {
                let mut delta = at - self.start;
                if p.angle.abs() < 1e-6 && (sx - 1.).abs() < 1e-6 && (sy - 1.).abs() < 1e-6 {
                    delta = delta.round();
                }
                p.center += delta;
            }
            Drag::Rotate => p.angle += (at - p.center).atan2() - (self.start - p.center).atan2(),
            Drag::Scale { pivot } => {
                // Project the drag onto the diagonal. The opposite corner stays
                // still, and a sideways wobble preserves aspect ratio.
                let diagonal = (p.center - pivot) * 2.;
                let denom = diagonal.hypot2();
                if denom > 1e-6 {
                    let ratio = 1. + (at - self.start).dot(diagonal) / denom;
                    let clamped_x = (self.orig_scale_x * ratio).clamp(MIN_SCALE, MAX_SCALE);
                    let applied = clamped_x / self.orig_scale_x;
                    let clamped_y = (self.orig_scale_y * applied).clamp(MIN_SCALE, MAX_SCALE);
                    let final_ratio = clamped_y / self.orig_scale_y;
                    sx = (self.orig_scale_x * final_ratio).clamp(MIN_SCALE, MAX_SCALE);
                    sy = (self.orig_scale_y * final_ratio).clamp(MIN_SCALE, MAX_SCALE);
                    p.scale = sx;
                    p.center = pivot + (p.center - pivot) * final_ratio;
                }
            }
            Drag::Stretch { pivot, horizontal } => {
                // Project the drag along the edge normal so the opposite edge stays anchored.
                let span = (p.center - pivot) * 2.;
                let denom = span.hypot2();
                if denom > 1e-6 {
                    let ratio = 1. + (at - self.start).dot(span) / denom;
                    let applied = if horizontal {
                        let next = (self.orig_scale_x * ratio).clamp(MIN_SCALE, MAX_SCALE);
                        let factor = next / self.orig_scale_x;
                        sx = next;
                        factor
                    } else {
                        let next = (self.orig_scale_y * ratio).clamp(MIN_SCALE, MAX_SCALE);
                        let factor = next / self.orig_scale_y;
                        sy = next;
                        factor
                    };
                    p.center = pivot + (p.center - pivot) * applied;
                }
            }
        }
        self.preview = p;
        self.scale_x = sx;
        self.scale_y = sy;
    }
}

pub(super) fn draw_handles(
    painter: &mut Painter<'_, Scene>,
    image: &PlacedImage,
    camera: Affine,
    zoom: f64,
    accent: Color,
    dragging: bool,
) {
    let handles = Handles::new(image, zoom);
    draw_handle_set(painter, handles, camera, accent, dragging);
}

pub(super) fn draw_handle_set(
    painter: &mut Painter<'_, Scene>,
    handles: Handles,
    camera: Affine,
    accent: Color,
    dragging: bool,
) {
    let corners = handles.corners.map(|point| camera * point);
    let sides = handles.sides.map(|point| camera * point);
    let rotation = camera * handles.rotation;
    let edge = Color::from_rgba8(15, 21, 30, if dragging { 120 } else { 190 });
    let guide = if dragging {
        accent.with_alpha(0.65)
    } else {
        accent
    };
    for (width, color) in [(2.0, edge), (1.0, guide)] {
        let stroke = Stroke::new(width);
        for i in 0..4 {
            painter
                .stroke(Line::new(corners[i], corners[(i + 1) % 4]), &stroke, color)
                .draw();
        }
        if !dragging {
            painter
                .stroke(Line::new(camera * handles.top, rotation), &stroke, color)
                .draw();
        }
    }
    if dragging {
        return;
    }
    if handles.with_sides {
        for i in 0..4 {
            let dir = corners[(i + 1) % 4] - corners[i];
            if dir.hypot() < MIN_SIDE_HANDLE_PX {
                continue;
            }
            let angle = dir.atan2();
            let xf = Affine::translate(sides[i].to_vec2()) * Affine::rotate(angle);
            let outer = RoundedRect::new(-7.0, -3.2, 7.0, 3.2, 3.2);
            let inner = RoundedRect::new(-5.8, -2.1, 5.8, 2.1, 2.1);
            painter.fill(outer, edge).transform(xf).draw();
            painter.fill(inner, Color::WHITE).transform(xf).draw();
        }
    }
    let min_side = corners[1]
        .distance(corners[0])
        .min(corners[3].distance(corners[0]));
    let (outer_r, inner_r) = if min_side < MIN_SIDE_HANDLE_PX {
        (3.6, 2.5)
    } else {
        (4.5, 3.2)
    };
    for center in corners.into_iter().chain([rotation]) {
        let (r_out, r_in) = if center == rotation {
            (4.5, 3.2)
        } else {
            (outer_r, inner_r)
        };
        painter.fill(Circle::new(center, r_out), edge).draw();
        painter
            .fill(
                Circle::new(center, r_in),
                if center == rotation {
                    accent
                } else {
                    Color::WHITE
                },
            )
            .draw();
    }
}

#[cfg(test)]
mod tests {
    use std::{f64::consts::FRAC_PI_2, sync::Arc};

    use xilem::{
        kurbo::{Point, Rect, Size},
        masonry::core::CursorIcon,
        peniko::{Blob, ImageAlphaType, ImageData, ImageFormat},
    };

    use crate::{
        app::{
            screens::EditorScreen,
            widgets::PointerAreaAction::{Moved, Pressed, Released},
        },
        document::Document,
    };

    use super::Handles;

    #[test]
    fn side_handles_stretch_width_and_show_directional_resize_arrows() {
        let handles = Handles::with_edges(
            Rect::new(0., 0., 100., 60.),
            Point::new(50., 30.),
            xilem::kurbo::Affine::IDENTITY,
            1.,
        );
        // Right/left sides show horizontal resize; top/bottom show vertical resize.
        assert_eq!(handles.cursor(handles.sides[1]), CursorIcon::EwResize);
        assert_eq!(handles.cursor(handles.sides[3]), CursorIcon::EwResize);
        assert_eq!(handles.cursor(handles.sides[0]), CursorIcon::NsResize);
        assert_eq!(handles.cursor(handles.sides[2]), CursorIcon::NsResize);
        // Corners show diagonal resize arrows; interior shows Move.
        assert_eq!(handles.cursor(handles.corners[0]), CursorIcon::NwseResize);
        assert_eq!(handles.cursor(handles.corners[1]), CursorIcon::NeswResize);
        assert_eq!(handles.cursor(Point::new(50., 30.)), CursorIcon::Move);

        // Small selections keep the interior movable and suppress crowded side handles.
        let small = Handles::with_edges(
            Rect::new(0., 0., 28., 28.),
            Point::new(14., 14.),
            xilem::kurbo::Affine::IDENTITY,
            1.,
        );
        assert_eq!(small.cursor(Point::new(14., 14.)), CursorIcon::Move);
        assert_eq!(small.cursor(small.sides[1]), CursorIcon::Move);
        assert_eq!(small.cursor(small.corners[0]), CursorIcon::NwseResize);
    }

    #[test]
    fn object_gestures_use_camera_and_commit_once_on_release() {
        let mut editor = EditorScreen::new(Document::new("Test".into(), 600, 400).unwrap());
        editor.canvas.resize(Size::new(800., 600.));
        editor.canvas.mirrored = true;
        editor.canvas.turn(0.3);
        editor.canvas.zoom(Point::new(400., 300.), 1.25);
        let camera = editor.canvas.transform();
        let zoom = editor.canvas.viewport.zoom();
        editor
            .session
            .paste_image(ImageData {
                width: 100,
                height: 100,
                data: Blob::new(Arc::new(vec![255_u8; 40000])),
                format: ImageFormat::Rgba8,
                alpha_type: ImageAlphaType::Alpha,
            })
            .unwrap();
        let placement = |e: &EditorScreen| e.session.current_layer().image().unwrap().placement;
        let original = placement(&editor);
        let revision = editor.session.revision();
        let press = |at| Pressed {
            point: camera * at,
            pressure: 1.,
        };
        let release = |at| Released {
            point: camera * at,
            pressure: 1.,
        };
        assert!(!editor.image_focused());
        // Clicking the hidden rotation handle while unfocused must not grab it.
        let initial_handles = Handles::new(editor.session.current_layer().image().unwrap(), zoom);
        editor.handle(press(initial_handles.rotation)).unwrap();
        assert!(!editor.image_focused());
        assert!(!editor.busy());
        editor.handle(press(original.center)).unwrap();
        assert!(editor.image_focused());
        let center = original.center + (30., -20.);
        editor
            .handle(Moved {
                point: camera * center,
                pressure: 1.,
            })
            .unwrap();
        assert_eq!(placement(&editor), original);
        editor.cancel();
        assert!(!editor.image_focused());
        assert_eq!(editor.session.revision(), revision);
        editor.handle(press(original.center)).unwrap();
        assert!(editor.image_focused());
        editor.handle(release(center)).unwrap();
        assert!(placement(&editor).center.distance(center) < 1e-6);
        let handles = Handles::new(editor.session.current_layer().image().unwrap(), zoom);
        editor.handle(press(handles.corners[2])).unwrap();
        editor
            .handle(release(handles.corners[2] + (100., 100.)))
            .unwrap();
        assert!((placement(&editor).scale - 2.).abs() < 1e-6);
        let bigger = Handles::new(editor.session.current_layer().image().unwrap(), zoom);
        assert!(bigger.corners[0].distance(handles.corners[0]) < 1e-6);
        editor.handle(press(bigger.rotation)).unwrap();
        editor
            .handle(release(placement(&editor).center + (100., 0.)))
            .unwrap();
        assert!((placement(&editor).angle - FRAC_PI_2).abs() < 1e-6);
        // Clicking outside the focused image clears focus.
        editor.handle(press(Point::new(-500., -500.))).unwrap();
        assert!(!editor.image_focused());
        for _ in 0..3 {
            editor.session.undo();
        }
        assert_eq!(placement(&editor), original);
    }

    #[test]
    fn fast_mid_drag_commit_flushes_floating_move_at_snapped_pixels() {
        let mut editor = EditorScreen::new(Document::new("FastMove".into(), 64, 64).unwrap());
        editor.canvas.resize(Size::new(640., 640.));
        let camera = editor.canvas.transform();
        editor.session.brush.diameter = 2;
        editor.session.brush.hardness = 100;
        editor.session.brush.opacity = 100;
        editor.session.brush.ink = [15, 20, 30, 255];
        editor.session.begin(Point::new(10., 12.)).unwrap();
        editor.session.extend(Point::new(20., 12.)).unwrap();
        editor.session.finish();

        let expected: Vec<_> = (8..24)
            .flat_map(|x| (10..15).map(move |y| (x, y)))
            .map(|(x, y)| {
                (
                    x,
                    y,
                    editor.session.current_layer().pixel(x, y).unwrap_or([0; 4]),
                )
            })
            .collect();
        assert!(expected.iter().any(|&(_, _, px)| px[3] == 255));

        editor.session.selection = Some(Rect::new(8., 10., 24., 15.).into());
        editor.session.begin_transform().unwrap();
        let start = Point::new(15., 12.5);
        editor
            .handle(Pressed {
                point: camera * start,
                pressure: 1.,
            })
            .unwrap();
        editor
            .handle(Moved {
                point: camera * (start + (14.43, -5.61)),
                pressure: 1.,
            })
            .unwrap();
        // Commit immediately before pointer release (e.g. fast drag + Enter/B).
        editor.commit_transform().unwrap();
        assert!(editor.session.floating().is_none());
        for (x, y, px) in expected {
            assert_eq!(
                editor
                    .session
                    .current_layer()
                    .pixel(x + 14, y - 6)
                    .unwrap_or([0; 4]),
                px
            );
        }
    }
}
