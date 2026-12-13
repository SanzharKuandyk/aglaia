//! Share pressure strokes and their image handles across dock and grid mounts.
use std::thread::Builder;
use std::{
    collections::VecDeque,
    sync::{Arc, OnceLock},
};

use crate::{
    brush::{Category, Shelf},
    render::Images,
};

use super::{Brush, Document, preview_brush, sample};

// Each 324 × 108 preview uses up to three 128px tiles. 9 MiB of source pixels.
const LIMIT: usize = 48;

#[derive(Default)]
pub(in crate::app) struct PreviewCache {
    entries: VecDeque<Preview>,
    started: bool,
}

struct Preview {
    brush: Brush,
    document: Arc<OnceLock<Document>>,
    images: Images,
}

impl PreviewCache {
    fn entry(&mut self, brush: Brush) -> &mut Preview {
        let entry = if let Some(i) = self.entries.iter().position(|p| p.brush == brush) {
            self.entries.remove(i).unwrap()
        } else {
            if self.entries.len() == LIMIT {
                self.entries.pop_back();
            }
            Preview {
                brush,
                document: Default::default(),
                images: Default::default(),
            }
        };
        self.entries.push_front(entry);
        self.entries.front_mut().unwrap()
    }

    pub(super) fn get(&mut self, brush: Brush) -> (&Document, &mut Images) {
        let entry = self.entry(brush);
        (
            entry.document.get_or_init(|| sample(brush)),
            &mut entry.images,
        )
    }

    // Warm the shelf after saved tool settings arrive. The worker cannot retain evicted entries or
    // access renderer handles. A missing preview is always usable on demand.
    pub(in crate::app) fn prepare(&mut self, shelf: &Shelf) {
        if self.started {
            return;
        }
        self.started = true;
        let mut jobs = Vec::new();
        for (index, recipe) in shelf.entries().iter().take(LIMIT).enumerate() {
            if recipe.category == Category::Custom {
                continue;
            }
            let brush = preview_brush(shelf.saved_brush(index));
            let slot = &self.entry(brush).document;
            if slot.get().is_none() {
                jobs.push((brush, Arc::downgrade(slot)));
            }
        }
        if !jobs.is_empty() {
            let _ = Builder::new().name("brush previews".into()).spawn(move || {
                for (brush, slot) in jobs {
                    if let Some(doc) = slot.upgrade() {
                        // Never hold the initialization lock while rendering in the
                        // background. A visible card can win this race without waiting.
                        if doc.get().is_none() {
                            let _ = doc.set(sample(brush));
                        }
                    }
                }
            });
        }
    }
}

#[test]
fn preview_cache_reuses_settings_and_evicts_oldest() {
    let mut cache = PreviewCache::default();
    let key = |diameter| {
        preview_brush(Brush {
            diameter,
            ..Brush::default()
        })
    };
    let first = Arc::downgrade(&cache.entry(key(1)).document);
    for i in 2..=LIMIT as u32 {
        cache.entry(key(i));
    }
    cache.get(key(1));
    cache.entry(key(100));
    assert!(first.upgrade().unwrap().get().is_some());
    assert_eq!(cache.entries.len(), LIMIT);
    assert!(!cache.entries.iter().any(|p| p.brush == key(2)));
}
