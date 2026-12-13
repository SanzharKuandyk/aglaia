//! Hit testing and drawing share the same handle locations. Work in document
//! space so a mirrored or rotated camera changes neither the pivot nor angle.

use xilem::{
    Color,
    kurbo::{Affine, Circle, Line, Point, Stroke},
    masonry::imaging::{Painter, record::Scene},
};

use crate::app::widgets::handles::{Drag, Handles};
use crate::document::{
    PlacedImage, Placement,
    image::{MAX_SCALE, MIN_SCALE},
};

pub(super) struct ImageDrag {
    start: Point,
    original: Placement,
    pub mode: Drag,
    pub preview: Placement,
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
    dragging: bool,
) {
    let handles = Handles::new(image, zoom);
    let corners = handles.corners.map(|point| camera * point);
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
    for center in corners.into_iter().chain([rotation]) {
        painter.fill(Circle::new(center, 4.25), edge).draw();
        painter
            .fill(
                Circle::new(center, 3.0),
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
}
