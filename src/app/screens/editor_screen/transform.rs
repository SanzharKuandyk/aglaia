//! Hit testing and drawing share the same handle locations. Work in document
//! space so a mirrored or rotated camera changes neither the pivot nor angle.

use xilem::{
    Color,
    kurbo::{Affine, Circle, Line, Point, Stroke},
    masonry::imaging::{Painter, record::Scene},
};

use crate::document::{
    PlacedImage, Placement,
    image::{MAX_SCALE, MIN_SCALE},
};

const HIT_RADIUS: f64 = 9.;
const STEM: f64 = 26.;

struct Handles {
    corners: [Point; 4],
    top: Point,
    rotation: Point,
}

impl Handles {
    fn new(image: &PlacedImage, zoom: f64) -> Self {
        let rect = image.rect();
        let transform = image.transform();
        let corners = [
            rect.origin(),
            Point::new(rect.x1, 0.),
            Point::new(rect.x1, rect.y1),
            Point::new(0., rect.y1),
        ]
        .map(|p| transform * p);
        let top = corners[0].midpoint(corners[1]);
        let rotation = top + (top - image.placement.center).normalize() * (STEM / zoom);
        Self {
            corners,
            top,
            rotation,
        }
    }
}

enum Drag {
    Move,
    Scale { pivot: Point },
    Rotate,
}

pub(super) struct ImageDrag {
    start: Point,
    original: Placement,
    mode: Drag,
    pub preview: Placement,
}

impl ImageDrag {
    pub fn begin(image: &PlacedImage, at: Point, zoom: f64) -> Option<Self> {
        let handles = Handles::new(image, zoom);
        let hit = |p: Point| p.distance(at) * zoom <= HIT_RADIUS;
        let original = image.placement;
        let mode = if hit(handles.rotation) {
            Drag::Rotate
        } else if let Some(i) = handles.corners.iter().position(|&p| hit(p))
            && at.distance(original.center) * zoom > HIT_RADIUS * 0.5
        {
            Drag::Scale {
                pivot: handles.corners[(i + 2) % 4],
            }
        } else if image.rect().contains(image.transform().inverse() * at) || hit(original.center) {
            Drag::Move
        } else {
            return None;
        };
        Some(Self {
            start: at,
            original,
            mode,
            preview: original,
        })
    }

    pub fn update(&mut self, at: Point) {
        let mut p = self.original;
        match self.mode {
            Drag::Move => p.center += at - self.start,
            Drag::Rotate => p.angle += (at - p.center).atan2() - (self.start - p.center).atan2(),
            Drag::Scale { pivot } => {
                // Project the drag onto the diagonal. The opposite corner stays
                // still, and a sideways wobble doesn't change the aspect ratio.
                let diagonal = (p.center - pivot) * 2.;
                let ratio = 1. + (at - self.start).dot(diagonal) / diagonal.hypot2();
                p.scale = (p.scale * ratio).clamp(MIN_SCALE, MAX_SCALE);
                p.center = pivot + (p.center - pivot) * (p.scale / self.original.scale);
            }
        }
        self.preview = p;
    }
}

pub(super) fn draw_handles(
    painter: &mut Painter<'_, Scene>,
    image: &PlacedImage,
    camera: Affine,
    zoom: f64,
    accent: Color,
) {
    let handles = Handles::new(image, zoom);
    let corners = handles.corners.map(|point| camera * point);
    let rotation = camera * handles.rotation;
    let edge = Color::from_rgba8(15, 21, 30, 210);
    for (width, color) in [(2.5, edge), (1., accent)] {
        let stroke = Stroke::new(width);
        for i in 0..4 {
            painter
                .stroke(Line::new(corners[i], corners[(i + 1) % 4]), &stroke, color)
                .draw();
        }
        painter
            .stroke(Line::new(camera * handles.top, rotation), &stroke, color)
            .draw();
    }
    for center in corners.into_iter().chain([rotation]) {
        painter.fill(Circle::new(center, 5.), edge).draw();
        painter
            .fill(
                Circle::new(center, 3.5),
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
        kurbo::{Point, Size},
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
        editor.handle(press(original.center)).unwrap();
        let center = original.center + (30., -20.);
        editor
            .handle(Moved {
                point: camera * center,
                pressure: 1.,
            })
            .unwrap();
        assert_eq!(placement(&editor), original);
        editor.cancel();
        assert_eq!(editor.session.revision(), revision);
        editor.handle(press(original.center)).unwrap();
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
        for _ in 0..3 {
            editor.session.undo();
        }
        assert_eq!(placement(&editor), original);
    }
}
