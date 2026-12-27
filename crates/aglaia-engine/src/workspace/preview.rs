//! Small, bounded thumbnails made on the document worker from known snapshots.
use std::sync::Arc;

use xilem::peniko::{Blob, ImageAlphaType, ImageData, ImageFormat};

use crate::document::Document;

use super::Location;

const PREVIEW_SIDE: u32 = 48;
const PREVIEW_LAYER_LIMIT: usize = 64;
const PREVIEW_VECTOR_POINT_LIMIT: usize = 1024;

#[derive(Debug)]
pub struct ProjectPreview {
    pub size: (u32, u32),
    pub image: Option<ImageData>,
}

impl ProjectPreview {
    pub(super) fn capture(doc: &Document, location: &Location) -> Option<Self> {
        if location.private() || location.template() || matches!(location, Location::Disk(_)) {
            return None;
        }
        let size = (doc.width, doc.height);
        // Sampling complex vector documents point by point can delay saving.
        // Keep dimensions available even when a preview would be too expensive.
        if doc.layers.len() > PREVIEW_LAYER_LIMIT || doc.point_count() > PREVIEW_VECTOR_POINT_LIMIT
        {
            return Some(Self { size, image: None });
        }
        let scale = f64::from(PREVIEW_SIDE) / f64::from(doc.width.max(doc.height));
        let width = (f64::from(doc.width) * scale).round().max(1.) as u32;
        let height = (f64::from(doc.height) * scale).round().max(1.) as u32;
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let sample_x = doc.frame.x
                    + ((f64::from(x) + 0.5) * f64::from(doc.width) / f64::from(width)) as i32;
                let sample_y = doc.frame.y
                    + ((f64::from(y) + 0.5) * f64::from(doc.height) / f64::from(height)) as i32;
                pixels.extend_from_slice(&doc.sample(sample_x, sample_y));
            }
        }
        Some(Self {
            size,
            image: Some(ImageData {
                data: Blob::new(Arc::new(pixels)),
                width,
                height,
                format: ImageFormat::Rgba8,
                alpha_type: ImageAlphaType::Alpha,
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_preserves_aspect_and_excludes_private_projects() {
        let doc = Document::new("Study".into(), 200, 100).unwrap();
        let preview = ProjectPreview::capture(&doc, &Location::Quick).unwrap();
        assert_eq!(preview.size, (200, 100));
        let image = preview.image.unwrap();
        assert_eq!((image.width, image.height), (48, 24));
        let private = Location::named("Studies", "Test", true, false).unwrap();
        assert!(ProjectPreview::capture(&doc, &private).is_none());
    }
}
