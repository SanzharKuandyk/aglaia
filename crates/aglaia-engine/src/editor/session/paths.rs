//! Path edits retain just one old path, including when moving or splitting a stroke.
use std::sync::Arc;

use xilem::kurbo::{Point, Vec2};

use crate::document::{InkPath, Layer, LayerContent, MAX_PATHS, MAX_POINTS};

use super::{Change, Session};

#[derive(Clone)]
pub(super) enum PathEdit {
    Insert(usize, Arc<InkPath>),
    Remove(usize),
    Replace(usize, Arc<InkPath>),
    /// Atomic range swap used by the intersection eraser (0, 1, or 2 pieces).
    Splice {
        index: usize,
        remove_len: usize,
        insert: Vec<Arc<InkPath>>,
    },
}

impl PathEdit {
    pub fn exchange(&mut self, layer: &mut Layer) {
        let LayerContent::Vector(paths) = &mut layer.content else {
            unreachable!("path history targets vector data")
        };
        match self {
            Self::Insert(i, path) => {
                paths.insert(*i, path.clone());
                *self = Self::Remove(*i)
            }
            Self::Remove(i) => *self = Self::Insert(*i, paths.remove(*i)),
            Self::Replace(i, path) => std::mem::swap(&mut paths[*i], path),
            Self::Splice {
                index,
                remove_len,
                insert,
            } => {
                let removed: Vec<Arc<InkPath>> = paths
                    .splice(*index..*index + *remove_len, insert.clone())
                    .collect();
                *remove_len = insert.len();
                *insert = removed;
            }
        }
    }

    pub fn bytes(&self) -> usize {
        let cost = |p: &InkPath| p.points.len() * (16 + if p.widths.is_some() { 4 } else { 0 });
        match self {
            Self::Insert(_, p) | Self::Replace(_, p) => cost(p),
            Self::Remove(_) => 0,
            Self::Splice { insert, .. } => insert.iter().map(|p| cost(p)).sum(),
        }
    }
}

impl Session {
    pub fn vector_color(&self) -> [u8; 4] {
        let mut ink = self.brush.ink;
        ink[3] = ((self.brush.opacity as u16 * 255 + 50) / 100) as u8;
        ink
    }

    pub fn add_path(&mut self, points: Vec<Point>) -> Result<(), &'static str> {
        self.add_path_with_widths(points, None)
    }

    pub fn add_path_with_widths(
        &mut self,
        points: Vec<Point>,
        widths: Option<Vec<f32>>,
    ) -> Result<(), &'static str> {
        self.require_editable()?;
        if !self.document.is_layer_visible(self.current_layer()) {
            return Err("Show the selected layer first");
        }
        let layer = self.current_layer();
        if !layer.is_vector() {
            return Err("Select a visible vector layer");
        }
        if self.document.point_count() + points.len() > MAX_POINTS
            || layer.paths().len() >= MAX_PATHS
        {
            return Err("Path budget reached");
        }
        let index = layer.paths().len();
        let path = match widths {
            Some(ws) => InkPath::with_widths(points, ws, self.vector_color())?,
            None => InkPath::new(points, self.brush.diameter, self.vector_color())?,
        };
        self.apply(
            "Ink path",
            Change::Path(self.active, PathEdit::Insert(index, Arc::new(path))),
        );
        self.selected_path = Some(index);
        Ok(())
    }

    pub fn select_path(&mut self, p: Point, tolerance: f64) -> bool {
        let layer = self.current_layer();
        self.selected_path = if self.document.is_layer_visible(layer) {
            layer
                .paths()
                .iter()
                .rposition(|path| path.hit(p, tolerance))
        } else {
            None
        };
        self.selected_path.is_some()
    }

    pub fn selected_path(&self) -> Option<&InkPath> {
        self.current_layer()
            .paths()
            .get(self.selected_path?)
            .map(Arc::as_ref)
    }

    pub fn selected_path_index(&self) -> Option<usize> {
        let index = self.selected_path?;
        (index < self.current_layer().paths().len()).then_some(index)
    }

    /// Erase only the overshoot span between crossings at `at` (or delete the
    /// whole path when it has no crossings), keeping one atomic undo step.
    pub fn erase_path_segment(&mut self, at: Point, tolerance: f64) -> Result<bool, &'static str> {
        self.require_editable()?;
        if !self.document.is_layer_visible(self.current_layer()) {
            return Err("Show the selected layer first");
        }
        let Some(index) = self
            .current_layer()
            .paths()
            .iter()
            .rposition(|path| path.hit(at, tolerance))
        else {
            return Ok(false);
        };
        let siblings = self.current_layer().paths();
        let target = &siblings[index];
        let replacements = target
            .erase_segment_between_crossings(at, index, siblings)?
            .into_iter()
            .map(Arc::new)
            .collect::<Vec<_>>();
        let next_paths = siblings.len() - 1 + replacements.len();
        let added_points: usize = replacements.iter().map(|p| p.points.len()).sum();
        let next_points = self.document.point_count() - target.points.len() + added_points;
        if next_paths > MAX_PATHS || next_points > MAX_POINTS {
            return Err("Path budget reached");
        }
        self.selected_path = None;
        let label = if replacements.is_empty() {
            "Delete path"
        } else {
            "Trim path"
        };
        let edit = if replacements.is_empty() {
            PathEdit::Remove(index)
        } else {
            PathEdit::Splice {
                index,
                remove_len: 1,
                insert: replacements,
            }
        };
        self.apply(label, Change::Path(self.active, edit));
        Ok(true)
    }

    pub fn adjust_path(&mut self, delta: Option<Vec2>) -> Result<(), &'static str> {
        self.require_editable()?;
        if !self.document.is_layer_visible(self.current_layer()) {
            return Err("Show the selected layer first");
        }
        let path = self.selected_path().ok_or("Pick a vector path first")?;
        let (name, updated) = match delta {
            Some(by) if by.hypot() < 0.01 => return Ok(()),
            Some(by) => ("Move path", path.moved(by)?),
            None => (
                "Restyle path",
                path.restyled(self.brush.diameter, self.vector_color())?,
            ),
        };
        self.replace_selected_path(name, updated)
    }

    pub fn smooth_selected_path(&mut self) -> Result<(), &'static str> {
        self.require_editable()?;
        if !self.document.is_layer_visible(self.current_layer()) {
            return Err("Show the selected layer first");
        }
        let path = self.selected_path().ok_or("Pick a vector path first")?;
        let smoothed = path.smoothed()?;
        self.replace_selected_path("Smooth path", smoothed)
    }

    pub fn scale_selected_path_width(&mut self, factor: f64) -> Result<(), &'static str> {
        self.require_editable()?;
        if !self.document.is_layer_visible(self.current_layer()) {
            return Err("Show the selected layer first");
        }
        let path = self.selected_path().ok_or("Pick a vector path first")?;
        let scaled = path.scaled_width(factor)?;
        if scaled.width == path.width && scaled.widths == path.widths {
            return Ok(());
        }
        self.replace_selected_path("Scale path width", scaled)
    }

    pub fn pinch_selected_path(
        &mut self,
        grab: Point,
        delta: Vec2,
        radius: f64,
    ) -> Result<(), &'static str> {
        self.require_editable()?;
        if !self.document.is_layer_visible(self.current_layer()) {
            return Err("Show the selected layer first");
        }
        if delta.hypot() < 0.01 {
            return Ok(());
        }
        let path = self.selected_path().ok_or("Pick a vector path first")?;
        let bent = path.pinched(grab, delta, radius)?;
        self.replace_selected_path("Pinch path", bent)
    }

    fn replace_selected_path(
        &mut self,
        label: &'static str,
        updated: InkPath,
    ) -> Result<(), &'static str> {
        let index = self.selected_path.ok_or("Pick a vector path first")?;
        self.apply(
            label,
            Change::Path(self.active, PathEdit::Replace(index, Arc::new(updated))),
        );
        self.selected_path = Some(index);
        Ok(())
    }

    pub fn remove_path(&mut self) -> Result<(), &'static str> {
        self.require_editable()?;
        if !self.document.is_layer_visible(self.current_layer()) {
            return Err("Show the selected layer first");
        }
        let index = self
            .selected_path
            .take()
            .ok_or("Pick a vector path first")?;
        self.apply(
            "Delete path",
            Change::Path(self.active, PathEdit::Remove(index)),
        );
        Ok(())
    }
}
