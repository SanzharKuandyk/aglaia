use crate::document::{Document, Layer, LayerId, TILE_BYTES, Tile, TileKey};
use std::collections::{BTreeMap, VecDeque};

pub(super) type Patch = BTreeMap<TileKey, Option<Tile>>;

pub(super) enum Change {
    Pixels(LayerId, Patch),
    Visibility(LayerId),
    Lock(LayerId),
    AlphaLock(LayerId),
    Blend(LayerId, crate::document::Blend),
    Path(LayerId, super::paths::PathEdit),
    Frame(crate::document::Frame, u32, u32),
    Opacity(LayerId, u8),
    Rename(LayerId, String),
    Layer {
        index: usize,
        detached: Option<Layer>,
        previous: LayerId,
    },
    Move(usize, usize),
}

impl Change {
    // Every exchange leaves the inverse in self. Undo and redo share this path.
    pub fn exchange(&mut self, doc: &mut Document, active: &mut LayerId) {
        match self {
            Self::Pixels(id, patch) => {
                let layer = doc.layer_mut(*id);
                for (key, tile) in patch {
                    *tile = match tile.take() {
                        Some(t) => layer.raster_mut().insert(*key, t),
                        None => layer.raster_mut().remove(key),
                    };
                }
                *active = *id;
            }
            Self::Blend(id, blend) => std::mem::swap(blend, &mut doc.layer_mut(*id).blend),
            Self::Path(id, edit) => {
                edit.exchange(doc.layer_mut(*id));
                *active = *id
            }
            Self::Frame(frame, w, h) => {
                std::mem::swap(frame, &mut doc.frame);
                std::mem::swap(w, &mut doc.width);
                std::mem::swap(h, &mut doc.height);
            }
            Self::Opacity(id, opacity) => std::mem::swap(opacity, &mut doc.layer_mut(*id).opacity),
            Self::Rename(id, name) => std::mem::swap(name, &mut doc.layer_mut(*id).name),
            Self::Lock(id) => {
                let layer = doc.layer_mut(*id);
                layer.locked = !layer.locked;
            }
            Self::AlphaLock(id) => {
                let layer = doc.layer_mut(*id);
                layer.alpha_locked = !layer.alpha_locked;
            }
            Self::Visibility(id) => {
                let l = doc.layer_mut(*id);
                l.visible = !l.visible;
            }
            Self::Layer {
                index,
                detached,
                previous,
            } => {
                if let Some(layer) = detached.take() {
                    doc.layers.insert(*index, layer);
                } else {
                    *detached = Some(doc.layers.remove(*index));
                }
                std::mem::swap(active, previous);
            }
            Self::Move(a, b) => doc.layers.swap(*a, *b),
        }
    }

    fn bytes(&self) -> usize {
        match self {
            Self::Path(_, edit) => edit.bytes(),
            Self::Pixels(_, patch) => patch.len() * TILE_BYTES,
            Self::Layer {
                detached: Some(l), ..
            } => l.tile_count() * TILE_BYTES + l.point_count() * 16,
            _ => 0,
        }
    }
}

struct Entry {
    label: &'static str,
    change: Change,
    before: u64,
    after: u64,
}

#[derive(Default)]
pub(super) struct History {
    undo: VecDeque<Entry>,
    redo: VecDeque<Entry>,
    current: u64,
    next: u64,
    opacity_drag: Option<std::time::Instant>,
}

impl History {
    pub fn revision(&self) -> u64 {
        self.current
    }

    pub fn record(&mut self, label: &'static str, change: Change) {
        self.redo.clear();
        self.next += 1;
        // Slider changes close in time share one inverse. A snapshot or history
        // traversal always seals that entry so a saved revision cannot be lost.
        if let Change::Opacity(id, _) = &change {
            let last = self.opacity_drag.replace(std::time::Instant::now());
            if last.is_some_and(|at| at.elapsed() < std::time::Duration::from_millis(400))
                && let Some(entry) = self.undo.back_mut()
                && matches!(entry.change, Change::Opacity(previous,_) if previous==*id)
            {
                entry.after = self.next;
                self.current = self.next;
                return;
            }
        } else {
            self.seal();
        }
        self.undo.push_back(Entry {
            label,
            change,
            before: self.current,
            after: self.next,
        });
        self.current = self.next;
        self.trim();
    }

    pub fn seal(&mut self) {
        self.opacity_drag = None;
    }

    fn trim(&mut self) {
        const LIMIT: usize = 128 * 1024 * 1024;
        let mut bytes = self
            .undo
            .iter()
            .chain(&self.redo)
            .map(|entry| entry.change.bytes())
            .sum::<usize>();
        // Drop the farthest edits, preserving at least the most recent exchange.
        while self.undo.len() + self.redo.len() > 256
            || (bytes > LIMIT && self.undo.len() + self.redo.len() > 1)
        {
            let queue = if self.undo.len() > self.redo.len() {
                &mut self.undo
            } else {
                &mut self.redo
            };
            if let Some(old) = queue.pop_front() {
                bytes -= old.change.bytes()
            }
        }
    }

    pub fn past(&self) -> impl ExactSizeIterator<Item = &'static str> + '_ {
        self.undo.iter().rev().map(|e| e.label)
    }
    pub fn future(&self) -> impl ExactSizeIterator<Item = &'static str> + '_ {
        self.redo.iter().rev().map(|e| e.label)
    }

    pub fn undo(&mut self, doc: &mut Document, active: &mut LayerId) {
        self.seal();
        if let Some(mut entry) = self.undo.pop_back() {
            entry.change.exchange(doc, active);
            self.current = entry.before;
            self.redo.push_back(entry);
            self.trim();
        }
    }
    pub fn redo(&mut self, doc: &mut Document, active: &mut LayerId) {
        self.seal();
        if let Some(mut entry) = self.redo.pop_back() {
            entry.change.exchange(doc, active);
            self.current = entry.after;
            self.undo.push_back(entry);
            self.trim();
        }
    }
}
