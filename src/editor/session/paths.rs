//! Path edits retain just one old path, including when moving an entire stroke.
use std::sync::Arc;

use xilem::kurbo::{Point, Vec2};

use crate::document::{InkPath, Layer, LayerContent, MAX_PATHS, MAX_POINTS};

use super::{Change, Session};

#[derive(Clone)]
pub(super) enum PathEdit {
    Insert(usize, Arc<InkPath>),
    Remove(usize),
    Replace(usize, Arc<InkPath>),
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
        }
    }

    pub fn bytes(&self) -> usize {
        match self {
            Self::Insert(_, p) | Self::Replace(_, p) => p.points.len() * 16,
            Self::Remove(_) => 0,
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
        let path = InkPath::new(points, self.brush.diameter, self.vector_color())?;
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
                InkPath::new(
                    path.points.clone(),
                    self.brush.diameter,
                    self.vector_color(),
                )?,
            ),
        };
        let index = self.selected_path.expect("selected path");
        self.apply(
            name,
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
