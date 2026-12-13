use crate::document::{
    Blend, Layer, LayerContent, LayerId, MAX_LAYERS, MAX_NAME, MAX_POINTS, MAX_TILES,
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
            return Err("Maximum of 32 layers reached");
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
        self.apply(
            "New layer",
            Change::Layer {
                index: self.index() + 1,
                detached: Some(layer),
                previous: id,
            },
        );
        Ok(())
    }

    pub(super) fn require_editable(&self) -> Result<(), &'static str> {
        if self.current_layer().locked {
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
        if !layer.clipped && self.index() == 0 {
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
        self.require_editable()?;
        if self.document.layers.len() == 1 {
            return Err("Keep at least one layer");
        }
        let index = self.index();
        let previous = self.document.layers[if index == 0 { 1 } else { index - 1 }].id;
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
        let from = self.index();
        if delta != 0
            && let Some(to) = from.checked_add_signed(delta)
            && to < self.document.layers.len()
        {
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
}
