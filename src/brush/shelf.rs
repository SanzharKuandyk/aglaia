//! Brushes are named recipes. Ink belongs to the artist's current palette.
use super::{Brush, Category, catalog};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    pub category: Category,
    pub name: String,
    pub brush: Brush,
}

impl Recipe {
    pub fn new(name: &str, brush: Brush) -> Result<Self, &'static str> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 24 || name.chars().any(char::is_control) {
            return Err("Enter a brush name of 1–24 characters.");
        }
        if !(1..=128).contains(&brush.diameter)
            || !(1..=100).contains(&brush.opacity)
            || brush.smoothing > 100
            || brush.grain > 100
            || brush.sensitivity > 100
            || brush.hardness > 100
        {
            return Err("Invalid brush settings.");
        }
        Ok(Self {
            category: Category::Custom,
            name: name.into(),
            brush: Brush {
                ink: Brush::default().ink,
                ..brush
            },
        })
    }
}

pub struct Shelf {
    entries: Vec<Recipe>,
    // Per-tool sizes belong to the session and never modify a stored recipe.
    sizes: std::collections::BTreeMap<usize, u32>,
    pub active: usize,
    pub page: usize,
    pub category: Option<Category>,
    pub loaded: bool,
}

impl Default for Shelf {
    fn default() -> Self {
        Self {
            entries: catalog::starters(),
            category: None,
            active: 0,
            sizes: Default::default(),
            page: 0,
            loaded: false,
        }
    }
}

impl Shelf {
    pub const PAGE_SIZE: usize = 9;
    pub fn entries(&self) -> &[Recipe] {
        &self.entries
    }
    pub fn active(&self) -> &Recipe {
        &self.entries[self.active]
    }
    pub fn filtered(&self) -> impl Iterator<Item = (usize, &Recipe)> {
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, r)| self.category.is_none_or(|c| c == r.category))
    }
    pub fn filter(&mut self, category: Option<Category>) {
        self.category = category;
        self.page = 0;
    }
    pub fn open(&mut self) {
        if self.category.is_some_and(|c| c != self.active().category) {
            self.category = None
        }
        let index = self
            .filtered()
            .position(|(i, _)| i == self.active)
            .unwrap_or(0);
        self.page = index / Self::PAGE_SIZE;
    }
    pub fn pages(&self) -> usize {
        self.filtered().count().div_ceil(Self::PAGE_SIZE).max(1)
    }
    pub fn saved_size(&self, index: usize) -> u32 {
        self.sizes
            .get(&index)
            .copied()
            .unwrap_or(self.entries[index].brush.diameter)
    }

    pub fn choose(&mut self, index: usize, working: &mut Brush) {
        if let Some(tool) = self.entries.get(index) {
            self.sizes.insert(self.active, working.diameter);
            self.active = index;
            *working = Brush {
                diameter: self.saved_size(index),
                ink: working.ink,
                ..tool.brush
            };
            self.open();
        }
    }

    pub fn add(&mut self, recipe: Recipe) -> Result<usize, &'static str> {
        if self.entries.len() >= 256 {
            return Err("Brush library is full.");
        }
        if self
            .entries
            .iter()
            .any(|r| r.name.eq_ignore_ascii_case(&recipe.name))
        {
            return Err("Choose a unique name for the new brush.");
        }
        self.entries.push(recipe);
        Ok(self.entries.len() - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brush::Quality;
    #[test]
    fn custom_brush_round_trip_preserves_live_ink() {
        let mut shelf = Shelf::default();
        let brush = Brush {
            diameter: 37,
            grain: 31,
            ink: [220, 20, 80, 255],
            quality: Quality::Fine,
            ..Brush::default()
        };
        let index = shelf.add(Recipe::new("Petal", brush).unwrap()).unwrap();
        let encoded = shelf.encode();
        let mut copy = Shelf::decode(&encoded).unwrap();
        assert_eq!(copy.entries(), shelf.entries());
        let mut working = Brush {
            ink: [100, 26, 41, 255],
            ..Brush::default()
        };
        copy.choose(index, &mut working);
        assert_eq!(
            working,
            Brush {
                ink: [100, 26, 41, 255],
                ..brush
            }
        );
        assert_eq!(copy.pages(), 3);
        assert!(Shelf::decode(&encoded.replace("Petal\tRound\t37", "Petal\tRound\t999")).is_none());
    }
}
