use std::{
    collections::{BTreeMap, VecDeque},
    mem::{size_of, swap},
    time::{Duration, Instant},
};

use xilem::kurbo::Point;

use crate::{
    config::HistoryPolicy,
    document::{
        Blend, ColorSet, ColorSetId, Document, Frame, Layer, LayerContent, LayerId, Placement,
        Resolution, TILE_BYTES, Tile, TileKey,
    },
    editor::Selection,
};

use super::paths::PathEdit;

mod recording;

use recording::Recorder;
pub use recording::RecordingState;

pub(super) type Patch = BTreeMap<TileKey, Option<Tile>>;

#[derive(Clone)]
pub(super) enum Change {
    Placement(LayerId, Placement),
    Content(LayerId, LayerContent),
    Pixels(LayerId, Patch),
    MultiPixels(Vec<(LayerId, Patch)>),
    Visibility(LayerId),
    Lock(LayerId),
    AlphaLock(LayerId),
    FillReference(LayerId),
    Clip(LayerId),
    Blend(LayerId, Blend),
    Path(LayerId, PathEdit),
    Frame(Frame, u32, u32, Resolution),
    Opacity(LayerId, u8),
    Rename(LayerId, String),
    Layer {
        index: usize,
        detached: Option<Layer>,
        previous: LayerId,
    },
    RemoveFolder {
        index: usize,
        detached: Option<Layer>,
        children: Vec<LayerId>,
        previous: LayerId,
    },
    Move(usize, usize),
    MoveAndReparent {
        from: usize,
        to: usize,
        id: LayerId,
        parent: Option<LayerId>,
    },
    MoveBlock {
        from: usize,
        len: usize,
        to: usize,
    },
    ColorSets(Vec<ColorSet>, Vec<(LayerId, Option<ColorSetId>)>),
    LayerColorSet(LayerId, Option<ColorSetId>),
    Selection(Option<Selection>),
}

impl Change {
    // Every exchange leaves the inverse in self. Undo and redo share this path.
    pub fn exchange(&mut self, doc: &mut Document, active: &mut LayerId) {
        if let Self::Placement(id, _)
        | Self::Content(id, _)
        | Self::Pixels(id, _)
        | Self::Path(id, _) = self
        {
            doc.layer_mut(*id).content_epoch += 1;
        }
        if let Self::MultiPixels(layers) = self {
            for (id, _) in layers.iter() {
                doc.layer_mut(*id).content_epoch += 1;
            }
        }
        match self {
            Self::Placement(id, placement) => {
                let LayerContent::Image(image) = &mut doc.layer_mut(*id).content else {
                    unreachable!("placement requires an image layer")
                };
                swap(placement, &mut image.placement);
                *active = *id;
            }
            Self::Content(id, content) => {
                swap(content, &mut doc.layer_mut(*id).content);
                *active = *id;
            }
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
            Self::MultiPixels(layers) => {
                for (id, patch) in layers.iter_mut() {
                    let layer = doc.layer_mut(*id);
                    for (key, tile) in patch {
                        *tile = match tile.take() {
                            Some(t) => layer.raster_mut().insert(*key, t),
                            None => layer.raster_mut().remove(key),
                        };
                    }
                }
                if let Some((first, _)) = layers.first() {
                    *active = *first;
                }
            }
            Self::Blend(id, blend) => swap(blend, &mut doc.layer_mut(*id).blend),
            Self::Path(id, edit) => {
                edit.exchange(doc.layer_mut(*id));
                *active = *id
            }
            Self::Frame(frame, w, h, resolution) => {
                swap(frame, &mut doc.frame);
                swap(w, &mut doc.width);
                swap(h, &mut doc.height);
                swap(resolution, &mut doc.resolution);
            }
            Self::Opacity(id, opacity) => swap(opacity, &mut doc.layer_mut(*id).opacity),
            Self::Rename(id, name) => swap(name, &mut doc.layer_mut(*id).name),
            Self::Lock(id) => {
                let layer = doc.layer_mut(*id);
                layer.locked = !layer.locked;
            }
            Self::AlphaLock(id) => {
                let layer = doc.layer_mut(*id);
                layer.alpha_locked = !layer.alpha_locked;
            }
            Self::FillReference(id) => {
                let layer = doc.layer_mut(*id);
                layer.fill_reference = !layer.fill_reference;
            }
            Self::Clip(id) => {
                let layer = doc.layer_mut(*id);
                layer.clipped = !layer.clipped;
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
                swap(active, previous);
            }
            Self::RemoveFolder {
                index,
                detached,
                children,
                previous,
            } => {
                if let Some(folder) = detached.take() {
                    let folder_id = folder.id;
                    doc.layers.insert(*index, folder);
                    for &child_id in children.iter() {
                        if let Some(child) = doc.layers.iter_mut().find(|l| l.id == child_id) {
                            child.parent = Some(folder_id);
                        }
                    }
                } else {
                    for &child_id in children.iter() {
                        if let Some(child) = doc.layers.iter_mut().find(|l| l.id == child_id) {
                            child.parent = None;
                        }
                    }
                    *detached = Some(doc.layers.remove(*index));
                }
                swap(active, previous);
            }
            Self::Move(from, to) => {
                // A drop inserts between neighbors. Leave intervening layers in order.
                let layer = doc.layers.remove(*from);
                doc.layers.insert(*to, layer);
                swap(from, to);
            }
            Self::MoveAndReparent {
                from,
                to,
                id,
                parent,
            } => {
                let layer = doc.layers.remove(*from);
                doc.layers.insert(*to, layer);
                swap(from, to);
                swap(parent, &mut doc.layer_mut(*id).parent);
            }
            Self::MoveBlock { from, len, to } => {
                let block: Vec<Layer> = doc.layers.drain(*from..(*from + *len)).collect();
                doc.layers.splice(*to..*to, block);
                swap(from, to);
            }
            Self::ColorSets(sets, bindings) => {
                swap(sets, &mut doc.color_sets);
                for (layer_id, binding) in bindings.iter_mut() {
                    if let Some(layer) = doc.layers.iter_mut().find(|l| l.id == *layer_id) {
                        swap(binding, &mut layer.color_set);
                    }
                }
            }
            Self::LayerColorSet(id, binding) => swap(binding, &mut doc.layer_mut(*id).color_set),
            // Selection lives on Session rather than Document; handled in History::exchange.
            Self::Selection(_) => {}
        }
    }

    fn bytes(&self) -> usize {
        match self {
            Self::Content(_, LayerContent::Image(image)) => image.data.data.len(),
            Self::Content(_, LayerContent::Raster(tiles)) => tiles.len() * TILE_BYTES,
            Self::Path(_, edit) => edit.bytes(),
            Self::Pixels(_, patch) => patch.len() * TILE_BYTES,
            Self::MultiPixels(layers) => layers
                .iter()
                .map(|(_, patch)| patch.len() * TILE_BYTES)
                .sum(),
            Self::Layer {
                detached: Some(l), ..
            } => l.tile_count() * TILE_BYTES + l.point_count() * size_of::<Point>(),
            _ => 0,
        }
    }
}

/// A view of the retained edits. Each exchange is its own inverse, so
/// scrubbing needs one working document and no per-frame pixel copies.
pub struct Replay {
    pub document: Document,
    active: LayerId,
    edits: Vec<(&'static str, Change)>,
    position: usize,
}

impl Replay {
    pub fn len(&self) -> usize {
        self.edits.len()
    }

    pub fn is_empty(&self) -> bool {
        self.edits.is_empty()
    }

    pub fn label(&self) -> &'static str {
        if self.position == 0 {
            "Start"
        } else {
            self.edits[self.position - 1].0
        }
    }

    pub fn seek(&mut self, frame: usize) {
        let target = frame.min(self.len());
        while self.position > target {
            self.position -= 1;
            self.edits[self.position]
                .1
                .exchange(&mut self.document, &mut self.active);
        }
        while self.position < target {
            self.edits[self.position]
                .1
                .exchange(&mut self.document, &mut self.active);
            self.position += 1;
        }
    }
}

impl super::Session {
    pub fn replay(&self) -> Replay {
        if let Some(replay) = self.history.recorder.replay(&self.document, self.active) {
            return replay;
        }
        let edits = &self.history.undo;
        Replay {
            document: self.document.clone(),
            active: self.active,
            position: edits.len(),
            edits: edits
                .iter()
                .map(|entry| (entry.label, entry.change.clone()))
                .collect(),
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
    policy: HistoryPolicy,
    recorder: Recorder,
    undo: VecDeque<Entry>,
    redo: VecDeque<Entry>,
    // The payload can change sides on undo. Count both queues together.
    retained_bytes: usize,
    current: u64,
    next: u64,
    opacity_drag: Option<Instant>,
}

impl History {
    pub fn configure(&mut self, policy: HistoryPolicy) {
        self.seal();
        self.policy = policy;
        self.trim();
    }

    pub fn revision(&self) -> u64 {
        self.current
    }

    pub fn merge_window(&self) -> Duration {
        self.policy.opacity_merge
    }

    pub fn record(&mut self, label: &'static str, change: Change, doc: &Document) {
        for entry in self.redo.drain(..) {
            self.retained_bytes -= entry.change.bytes();
        }
        // Selection changes are undoable without advancing the document revision,
        // so creating or clearing a marquee never marks an unmodified file dirty
        // or appends blank frames to timelapse recordings.
        if matches!(change, Change::Selection(_)) {
            self.seal();
            self.undo.push_back(Entry {
                label,
                change,
                before: self.current,
                after: self.current,
            });
            self.trim();
            return;
        }
        self.next += 1;
        // Slider changes close in time share one inverse. A snapshot or history
        // traversal always seals that entry so a saved revision cannot be lost.
        if let Change::Opacity(id, _) = &change {
            let now = Instant::now();
            let last = self.opacity_drag.replace(now);
            if last.is_some_and(|at| now.duration_since(at) < self.policy.opacity_merge)
                && let Some(entry) = self.undo.back_mut()
                && matches!(entry.change, Change::Opacity(previous, _) if previous == *id)
            {
                entry.after = self.next;
                self.current = self.next;
                return;
            }
        } else {
            self.seal();
        }
        self.recorder
            .capture(label, &change, doc, self.policy.timelapse_bytes);
        self.retained_bytes += change.bytes();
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

    fn exchange(
        &mut self,
        entry: &mut Entry,
        doc: &mut Document,
        active: &mut LayerId,
        selection: &mut Option<Selection>,
    ) {
        if let Change::Selection(prev) = &mut entry.change {
            swap(prev, selection);
            return;
        }
        // For example, undoing a layer insertion detaches its entire image.
        // Only this entry needs to be remeasured, even in a long session.
        self.retained_bytes -= entry.change.bytes();
        entry.change.exchange(doc, active);
        self.retained_bytes += entry.change.bytes();
    }

    fn trim(&mut self) {
        // Drop the farthest edits, preserving at least the most recent exchange.
        let mut count = self.undo.len() + self.redo.len();
        while count > 1 && (count > self.policy.steps || self.retained_bytes > self.policy.bytes) {
            let queue = if self.undo.len() > self.redo.len() {
                &mut self.undo
            } else {
                &mut self.redo
            };
            if let Some(old) = queue.pop_front() {
                count -= 1;
                self.retained_bytes -= old.change.bytes()
            }
        }
    }

    pub fn past(&self) -> impl ExactSizeIterator<Item = &'static str> + '_ {
        self.undo.iter().rev().map(|e| e.label)
    }

    pub fn future(&self) -> impl ExactSizeIterator<Item = &'static str> + '_ {
        self.redo.iter().rev().map(|e| e.label)
    }

    pub fn undo(
        &mut self,
        doc: &mut Document,
        active: &mut LayerId,
        selection: &mut Option<Selection>,
    ) {
        self.seal();
        if let Some(mut entry) = self.undo.pop_back() {
            self.exchange(&mut entry, doc, active, selection);
            if !matches!(entry.change, Change::Selection(_)) {
                // After exchange the patch points back to the pre-undo artwork.
                self.recorder
                    .capture("Undo", &entry.change, doc, self.policy.timelapse_bytes);
            }
            self.current = entry.before;
            self.redo.push_back(entry);
            self.trim();
        }
    }

    pub fn redo(
        &mut self,
        doc: &mut Document,
        active: &mut LayerId,
        selection: &mut Option<Selection>,
    ) {
        self.seal();
        if let Some(mut entry) = self.redo.pop_back() {
            self.exchange(&mut entry, doc, active, selection);
            if !matches!(entry.change, Change::Selection(_)) {
                self.recorder
                    .capture("Redo", &entry.change, doc, self.policy.timelapse_bytes);
            }
            self.current = entry.after;
            self.undo.push_back(entry);
            self.trim();
        }
    }
}

#[test]
fn history_respects_step_and_merge_preferences() {
    use crate::config::EditorConfig;

    let mut history = History::default();
    let layer = LayerId(1);
    let doc = Document::new("Merge".into(), 16, 16).unwrap();
    let policy = EditorConfig::parse("history_steps=2\nopacity_merge_ms=0")
        .unwrap()
        .history;
    history.configure(policy);
    for opacity in [100, 80, 60] {
        history.record("Opacity", Change::Opacity(layer, opacity), &doc);
    }
    assert_eq!(history.past().len(), 2);
    assert!(matches!(history.undo[0].change, Change::Opacity(_, 80)));
}

#[test]
fn retained_bytes_follow_detached_layers_branching_and_eviction() {
    use crate::editor::Session;

    let mut session = Session::new(Document::new("Test".into(), 32, 32).unwrap());
    let check = |h: &History| {
        let total: usize = h
            .undo
            .iter()
            .chain(&h.redo)
            .map(|entry| entry.change.bytes())
            .sum();
        assert_eq!(total, h.retained_bytes);
    };
    session.add_layer().unwrap();
    session.begin(Point::new(10., 10.)).unwrap();
    session.finish();
    session.delete_layer().unwrap();
    check(&session.history);
    let detached = session.history.retained_bytes;
    session.undo();
    check(&session.history);
    assert!(session.history.retained_bytes < detached);
    session.redo();
    check(&session.history);
    session.undo();
    session.layer_opacity(80);
    assert!(session.history.redo.is_empty());
    check(&session.history);
    session.history.policy.steps = 1;
    session.history.trim();
    check(&session.history);
    assert_eq!(session.history.retained_bytes, 0);
}

#[test]
fn selection_history_undoes_and_redoes_without_dirtying_revision_or_recording() {
    use crate::editor::Session;
    use xilem::kurbo::Rect;

    let mut session = Session::new(Document::new("Sel".into(), 64, 64).unwrap());
    session.start_recording();
    let initial_rev = session.revision();
    let rect_a = Rect::new(4., 4., 24., 24.);
    let rect_b = Rect::new(10., 10., 40., 40.);

    // Deselecting with no active selection is a no-op.
    session.set_selection("Deselect", None);
    assert_eq!(session.past().len(), 0);
    assert_eq!(session.revision(), initial_rev);

    // Selecting pushes a non-dirty entry skipped by timelapse recording.
    session.set_selection("Select", Some(rect_a.into()));
    assert_eq!(session.revision(), initial_rev);
    assert_eq!(session.past().next(), Some("Select"));
    assert_eq!(session.history.retained_bytes, 0);
    assert!(session.replay().is_empty());

    // Replacing selection, then drawing a stroke inside it.
    session.set_selection("Select", Some(rect_b.into()));
    assert_eq!(session.revision(), initial_rev);
    session.begin(Point::new(16., 16.)).unwrap();
    session.finish();
    let stroke_rev = session.revision();
    assert_ne!(stroke_rev, initial_rev);

    // First undo reverts only the stroke, keeping the active selection.
    session.undo();
    assert_eq!(session.revision(), initial_rev);
    assert_eq!(session.selection.as_ref().map(|s| s.bounds), Some(rect_b));

    // Next undos walk back through the selection changes without changing revision.
    session.undo();
    assert_eq!(session.revision(), initial_rev);
    assert_eq!(session.selection.as_ref().map(|s| s.bounds), Some(rect_a));
    session.undo();
    assert_eq!(session.revision(), initial_rev);
    assert!(session.selection.is_none());

    // Redo brings selection back without changing revision.
    session.redo();
    assert_eq!(session.revision(), initial_rev);
    assert_eq!(session.selection.as_ref().map(|s| s.bounds), Some(rect_a));
}
