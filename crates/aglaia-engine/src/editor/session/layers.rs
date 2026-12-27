use crate::document::{
    Blend, ColorSet, ColorSetId, Layer, LayerContent, LayerId, MAX_COLOR_SETS, MAX_LAYERS,
    MAX_NAME, MAX_POINTS, MAX_SET_SWATCHES, MAX_TILES,
};

use super::{Change, Session};

impl Session {
    pub fn current_layer(&self) -> &Layer {
        &self.document.layers[self.index()]
    }

    pub fn add_layer(&mut self) -> Result<(), &'static str> {
        self.create_layer(false, Blend::Normal)
    }

    pub fn set_blend(&mut self, blend: Blend) {
        if self.current_layer().blend != blend {
            self.apply("Blend mode", Change::Blend(self.active, blend))
        }
    }

    pub fn create_layer(&mut self, vector: bool, blend: Blend) -> Result<(), &'static str> {
        if self.document.layers.len() >= MAX_LAYERS {
            return Err("Maximum layer limit reached");
        }
        let id = LayerId(self.next_id);
        self.next_id += 1;
        let mut layer = Layer::new(id);
        layer.blend = blend;
        if vector {
            layer.content = LayerContent::Vector(vec![]);
            layer.name = format!("Inks {}", id.0);
        }
        match blend {
            Blend::Multiply => {
                layer.name = "Shadows".into();
                layer.opacity = 55;
            }
            Blend::Screen => {
                layer.name = "Lights".into();
                layer.opacity = 65;
            }
            _ => {}
        }
        let current = self.current_layer();
        let (index, parent) = if current.is_folder() {
            // Insert right beneath the folder header so the new layer lives at the top of the folder.
            (self.index(), Some(current.id))
        } else {
            (self.index() + 1, current.parent)
        };
        layer.parent = parent;
        if let Some(folder_id) = parent
            && let Some(folder) = self.document.layers.iter_mut().find(|l| l.id == folder_id)
            && let LayerContent::Folder { collapsed } = &mut folder.content
        {
            *collapsed = false;
        }
        self.apply(
            "New layer",
            Change::Layer {
                index,
                detached: Some(layer),
                previous: id,
            },
        );
        Ok(())
    }

    pub fn create_folder(&mut self) -> Result<(), &'static str> {
        if self.document.layers.len() >= MAX_LAYERS {
            return Err("Maximum layer limit reached");
        }
        let id = LayerId(self.next_id);
        self.next_id += 1;
        let folder = Layer::folder(id);
        // Place a new folder cleanly at top-level above the active layer or active folder block.
        let index = match self.current_layer().parent {
            Some(parent_id) => self
                .document
                .layers
                .iter()
                .position(|l| l.id == parent_id)
                .map_or(self.index() + 1, |pos| pos + 1),
            None => self.index() + 1,
        };
        self.apply(
            "New folder",
            Change::Layer {
                index,
                detached: Some(folder),
                previous: id,
            },
        );
        Ok(())
    }

    pub fn toggle_folder_collapsed(&mut self, id: LayerId) {
        if let Some(layer) = self.document.layers.iter_mut().find(|l| l.id == id)
            && let LayerContent::Folder { collapsed } = &mut layer.content
        {
            *collapsed = !*collapsed;
        }
    }

    pub(super) fn require_editable(&self) -> Result<(), &'static str> {
        let layer = self.current_layer();
        if layer.is_folder() {
            Err("Select a layer inside the folder to edit")
        } else if self.document.is_layer_locked(layer) {
            Err("Unlock the layer first")
        } else {
            Ok(())
        }
    }

    pub fn toggle_alpha_lock(&mut self) -> Result<(), &'static str> {
        self.require_editable()?;
        if !self.current_layer().is_raster() {
            return Err("Choose a raster layer to lock transparency");
        }
        self.apply("Lock transparency", Change::AlphaLock(self.active));
        Ok(())
    }

    pub fn toggle_lock(&mut self) {
        self.apply(
            if self.current_layer().locked {
                "Unlock layer"
            } else {
                "Lock layer"
            },
            Change::Lock(self.active),
        );
    }

    pub fn toggle_fill_reference(&mut self) {
        let label = if self.current_layer().fill_reference {
            "Unmark fill reference"
        } else {
            "Mark fill reference"
        };
        self.apply(label, Change::FillReference(self.active));
    }

    pub fn toggle_clip(&mut self) -> Result<(), &'static str> {
        let layer = self.current_layer();
        if layer.is_folder() {
            return Err("Folders cannot be clipped");
        }
        if !layer.clipped
            && (self.index() == 0
                || self.document.layers[self.index() - 1].is_folder()
                || self.document.layers[self.index() - 1].parent != layer.parent)
        {
            return Err("Place a base layer underneath to clip to");
        }
        let label = if layer.clipped {
            "Release clipping"
        } else {
            "Clip to layer below"
        };
        self.apply(label, Change::Clip(self.active));
        Ok(())
    }

    pub fn delete_layer(&mut self) -> Result<(), &'static str> {
        if self.has_draft() {
            self.cancel_drafts();
        }
        let index = self.index();
        let layer = &self.document.layers[index];
        if layer.is_folder() {
            if layer.locked {
                return Err("Unlock the folder first");
            }
            let folder_id = layer.id;
            let children = self
                .document
                .layers
                .iter()
                .filter(|l| l.parent == Some(folder_id))
                .map(|l| l.id)
                .collect::<Vec<_>>();
            let previous = children
                .last()
                .copied()
                .unwrap_or_else(|| self.document.layers[if index == 0 { 1 } else { index - 1 }].id);
            self.apply(
                "Delete folder",
                Change::RemoveFolder {
                    index,
                    detached: None,
                    children,
                    previous,
                },
            );
            return Ok(());
        }
        self.require_editable()?;
        let drawable_count = self
            .document
            .layers
            .iter()
            .filter(|l| !l.is_folder())
            .count();
        if drawable_count <= 1 {
            return Err("Keep at least one layer");
        }
        let previous = self
            .document
            .layers
            .iter()
            .enumerate()
            .filter(|&(i, _)| i != index)
            .min_by_key(|&(i, _)| i.abs_diff(index))
            .expect("another layer exists")
            .1
            .id;
        self.apply(
            "Delete layer",
            Change::Layer {
                index,
                detached: None,
                previous,
            },
        );
        Ok(())
    }

    pub fn move_layer(&mut self, delta: isize) {
        if delta == 0 {
            return;
        }
        let from = self.index();
        let len = self.document.layers.len();
        if self.document.layers[from].is_folder() {
            let block = self.document.folder_block(from);
            let block_len = block.len();
            if block_len == len {
                return;
            }
            let max_start = len - block_len;
            let target_start = if delta > 0 {
                // Step over whole top-level units (standalone layers or complete folder blocks)
                // above this folder so we never split an adjacent folder or skip two units.
                let mut cursor = block.end;
                for _ in 0..delta {
                    if cursor >= len {
                        break;
                    }
                    cursor = if let Some(parent_id) = self.document.layers[cursor].parent {
                        self.document
                            .layers
                            .iter()
                            .position(|l| l.id == parent_id)
                            .map_or(cursor + 1, |pos| pos + 1)
                    } else {
                        cursor + 1
                    };
                }
                cursor.saturating_sub(block_len).min(max_start)
            } else {
                let mut cursor = block.start;
                for _ in 0..(-delta) {
                    if cursor == 0 {
                        break;
                    }
                    let below = cursor - 1;
                    cursor = if self.document.layers[below].is_folder() {
                        self.document.folder_block(below).start
                    } else if let Some(parent_id) = self.document.layers[below].parent {
                        self.document
                            .layers
                            .iter()
                            .position(|l| l.id == parent_id)
                            .map_or(below, |pos| self.document.folder_block(pos).start)
                    } else {
                        below
                    };
                }
                cursor.min(max_start)
            };
            if target_start != block.start {
                self.apply(
                    "Move folder",
                    Change::MoveBlock {
                        from: block.start,
                        len: block_len,
                        to: target_start,
                    },
                );
            }
            return;
        }
        let Some(to) = from.checked_add_signed(delta) else {
            return;
        };
        if to >= len {
            return;
        }
        let moved_id = self.document.layers[from].id;
        let old_parent = self.document.layers[from].parent;
        // Infer folder membership from the layer that will sit immediately above
        // the moved layer at `to` after removal from `from` and insertion at `to`.
        let above_after = if to < from {
            self.document.layers.get(to)
        } else {
            self.document.layers.get(to + 1)
        };
        let new_parent = above_after.and_then(|above| {
            let folder_id = if above.is_folder() {
                above.id
            } else {
                above.parent?
            };
            // Never swallow a layer into a collapsed folder during drag-reorder.
            let collapsed = self
                .document
                .layer(folder_id)
                .is_some_and(Layer::folder_collapsed);
            (!collapsed).then_some(folder_id)
        });
        if new_parent != old_parent {
            self.apply(
                "Move layer",
                Change::MoveAndReparent {
                    from,
                    to,
                    id: moved_id,
                    parent: new_parent,
                },
            );
        } else {
            self.apply("Move layer", Change::Move(from, to));
        }
    }

    pub fn layer_opacity(&mut self, opacity: u8) {
        if opacity <= 100 && self.document.layers[self.index()].opacity != opacity {
            self.apply("Layer opacity", Change::Opacity(self.active, opacity))
        }
    }

    pub fn toggle(&mut self, id: LayerId) {
        if self.document.layer(id).is_some() {
            self.apply("Visibility", Change::Visibility(id))
        }
    }

    pub fn duplicate(&mut self) -> Result<(), &'static str> {
        let source = &self.document.layers[self.index()];
        if source.is_folder() {
            return Err("Select a layer to duplicate");
        }
        if self.document.layers.len() >= MAX_LAYERS
            || self.document.point_count() + source.point_count() > MAX_POINTS
            || self.document.tile_count() + source.tile_count() > MAX_TILES
        {
            return Err("Document limit reached");
        }
        let id = LayerId(self.next_id);
        self.next_id += 1;
        let mut layer = source.clone();
        layer.id = id;
        layer.locked = false;
        layer.fill_reference = false;
        while layer.name.len() + " copy".len() > MAX_NAME {
            layer.name.pop();
        }
        layer.name.push_str(" copy");
        self.apply(
            "Duplicate layer",
            Change::Layer {
                index: self.index() + 1,
                detached: Some(layer),
                previous: id,
            },
        );
        Ok(())
    }

    pub fn rename(&mut self, name: &str) -> Result<(), &'static str> {
        let name = name.trim();
        if name.is_empty() || name.len() > MAX_NAME || name.chars().any(char::is_control) {
            return Err("Use a name of 1–96 bytes.");
        }
        if self.document.layers[self.index()].name != name {
            self.apply("Rename layer", Change::Rename(self.active, name.to_owned()))
        }
        Ok(())
    }

    pub fn add_color_set(
        &mut self,
        name: &str,
        colors: Vec<[u8; 3]>,
    ) -> Result<ColorSetId, &'static str> {
        if self.document.color_sets.len() >= MAX_COLOR_SETS {
            return Err("Project color set limit reached (32).");
        }
        let name = name.trim();
        let id = self.document.next_color_set_id();
        let set = ColorSet::new(id, name.to_owned(), colors)?;
        let mut next = self.document.color_sets.clone();
        next.push(set);
        self.apply("Add color set", Change::ColorSets(next, Vec::new()));
        Ok(id)
    }

    pub fn delete_color_set(&mut self, id: ColorSetId) {
        if self.document.color_set(id).is_none() {
            return;
        }
        let next: Vec<ColorSet> = self
            .document
            .color_sets
            .iter()
            .filter(|set| set.id != id)
            .cloned()
            .collect();
        let unlinked: Vec<(LayerId, Option<ColorSetId>)> = self
            .document
            .layers
            .iter()
            .filter(|layer| layer.color_set == Some(id))
            .map(|layer| (layer.id, None))
            .collect();
        self.apply("Delete color set", Change::ColorSets(next, unlinked));
    }

    pub fn add_color_to_set(&mut self, id: ColorSetId, rgb: [u8; 3]) -> Result<(), &'static str> {
        let Some(pos) = self.document.color_sets.iter().position(|set| set.id == id) else {
            return Err("Color set not found.");
        };
        if self.document.color_sets[pos].colors.contains(&rgb) {
            return Ok(());
        }
        if self.document.color_sets[pos].colors.len() >= MAX_SET_SWATCHES {
            return Err("Color set can hold at most 16 colors.");
        }
        let mut next = self.document.color_sets.clone();
        next[pos].colors.push(rgb);
        self.apply("Add swatch", Change::ColorSets(next, Vec::new()));
        Ok(())
    }

    pub fn remove_color_from_set(&mut self, id: ColorSetId, index: usize) {
        let Some(pos) = self.document.color_sets.iter().position(|set| set.id == id) else {
            return;
        };
        if index >= self.document.color_sets[pos].colors.len() {
            return;
        }
        let mut next = self.document.color_sets.clone();
        next[pos].colors.remove(index);
        self.apply("Remove swatch", Change::ColorSets(next, Vec::new()));
    }

    pub fn bind_layer_color_set(&mut self, layer_id: LayerId, set: Option<ColorSetId>) {
        if set.is_some_and(|id| self.document.color_set(id).is_none()) {
            return;
        }
        let Some(layer) = self.document.layer(layer_id) else {
            return;
        };
        if layer.color_set == set {
            return;
        }
        self.apply("Bind color set", Change::LayerColorSet(layer_id, set));
    }
}

#[cfg(test)]
mod tests {
    use xilem::kurbo::Point;

    use crate::document::Document;

    use super::Session;

    #[test]
    fn folders_control_child_visibility_move_as_a_block_and_delete_safely() {
        let mut s = Session::new(Document::new("Folders".into(), 128, 128).unwrap());
        let base_id = s.active();
        s.create_folder().unwrap();
        let folder_id = s.active();
        assert!(s.current_layer().is_folder());

        // Adding a layer while a folder is selected places it inside that folder.
        s.add_layer().unwrap();
        let child_id = s.active();
        assert_eq!(s.current_layer().parent, Some(folder_id));
        s.brush.ink = [220, 40, 40, 255];
        s.begin(Point::new(64., 64.)).unwrap();
        s.finish();
        assert_eq!(s.document.sample(64, 64), [220, 40, 40, 255]);

        // Toggling folder visibility hides its children while preserving child's own flag.
        s.toggle(folder_id);
        assert!(s.document.layer(child_id).unwrap().visible);
        assert!(
            !s.document
                .is_layer_visible(s.document.layer(child_id).unwrap())
        );
        assert_eq!(s.document.sample(64, 64), [255, 255, 255, 255]);

        // Re-showing folder restores child artwork immediately.
        s.toggle(folder_id);
        assert_eq!(s.document.sample(64, 64), [220, 40, 40, 255]);

        // Moving folder down moves the folder + its child below base_id as one block.
        s.select(folder_id);
        s.move_layer(-1);
        let ids: Vec<_> = s.document.layers.iter().map(|l| l.id).collect();
        assert_eq!(ids, vec![child_id, folder_id, base_id]);

        // Deleting a folder keeps its child layer safe and Undo restores folder + parentage.
        s.select(folder_id);
        s.delete_layer().unwrap();
        assert!(s.document.layer(folder_id).is_none());
        assert_eq!(s.document.layer(child_id).unwrap().parent, None);
        assert_eq!(s.document.sample(64, 64), [220, 40, 40, 255]);

        s.undo();
        assert!(s.document.layer(folder_id).is_some());
        assert_eq!(s.document.layer(child_id).unwrap().parent, Some(folder_id));
    }

    #[test]
    fn dynamic_layer_stack_grows_past_sixty_four_layers() {
        let mut s = Session::new(Document::new("Large".into(), 64, 64).unwrap());
        for _ in 0..80 {
            s.add_layer().unwrap();
        }
        assert_eq!(s.document.layers.len(), 81);
    }

    #[test]
    fn layer_delete_cancels_active_drafts_and_folder_moves_stay_atomic_and_contiguous() {
        use std::sync::Arc;

        use xilem::peniko::{Blob, ImageAlphaType, ImageData, ImageFormat};

        let mut s = Session::new(Document::new("Invariants".into(), 64, 64).unwrap());
        s.add_layer().unwrap();
        s.begin(Point::new(16., 16.)).unwrap();
        s.finish();
        s.begin_transform().unwrap();
        s.delete_layer().unwrap();
        assert!(!s.has_draft());

        // Build [FolderA, ChildB, FolderB] and move FolderA up over FolderB without splitting FolderB.
        let mut s = Session::new(Document::new("MoveFolders".into(), 64, 64).unwrap());
        s.create_folder().unwrap();
        let folder_a = s.active();
        s.create_folder().unwrap();
        let folder_b = s.active();
        s.add_layer().unwrap();
        let child_b = s.active();
        // Pasting an image while a folder child is active inherits folder parentage.
        let img = ImageData {
            data: Blob::new(Arc::new(vec![255u8; 16])),
            width: 2,
            height: 2,
            format: ImageFormat::Rgba8,
            alpha_type: ImageAlphaType::Alpha,
        };
        s.paste_image(img).unwrap();
        let pasted = s.active();
        assert_eq!(s.document.layer(pasted).unwrap().parent, Some(folder_b));
        // Undo paste so FolderB has 1 child again, then move FolderA above FolderB.
        s.undo();
        assert_eq!(s.active(), child_b);
        // Bottom-most child inside FolderB cannot clip to a layer outside FolderB.
        assert!(s.toggle_clip().is_err());

        s.select(folder_a);
        s.move_layer(1);
        let ids: Vec<_> = s.document.layers.iter().map(|l| l.id).collect();
        let b_pos = ids.iter().position(|&id| id == folder_b).unwrap();
        let child_pos = ids.iter().position(|&id| id == child_b).unwrap();
        let a_pos = ids.iter().position(|&id| id == folder_a).unwrap();
        assert_eq!(child_pos + 1, b_pos);
        assert!(a_pos > b_pos);

        // Moving a layer across folder boundaries and undoing once must restore both index and parent atomically.
        s.select(child_b);
        let before_ids: Vec<_> = s.document.layers.iter().map(|l| (l.id, l.parent)).collect();
        s.move_layer(1);
        assert_eq!(s.document.layer(child_b).unwrap().parent, Some(folder_a));
        s.undo();
        let after_undo: Vec<_> = s.document.layers.iter().map(|l| (l.id, l.parent)).collect();
        assert_eq!(after_undo, before_ids);
    }
}
