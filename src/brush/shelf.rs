//! Brushes are named recipes. Ink belongs to the artist's current palette.
use std::{
    array,
    collections::{BTreeMap, BTreeSet},
};

use crate::config::{Desktop, Profile};

use super::{Brush, Category, Recipe, catalog};

#[cfg(test)]
mod tests;
mod working;

#[derive(Clone, Copy, PartialEq, Eq)]
struct WorkingSettings {
    diameter: u32,
    opacity: u8,
    smoothing: u8,
}

type QuickSlots = [usize; Desktop::QUICK_BRUSH_SLOTS];

pub struct Shelf {
    dock_category: Option<Category>,
    dock_starred: bool,
    entries: Vec<Recipe>,
    // Working adjustments never modify a stored recipe.
    working: BTreeMap<usize, WorkingSettings>,
    // Keep adjustments for retired presets so library upgrades are reversible.
    unavailable_adjustments: Vec<String>,
    starred: BTreeMap<Category, BTreeSet<String>>,
    unavailable_stars: Vec<String>,
    quick_slots: QuickSlots,
    recent: Vec<usize>,
    pub active: usize,
    pub category: Option<Category>,
    pub starred_only: bool,
    pub loaded: bool,
}

impl Default for Shelf {
    fn default() -> Self {
        let entries = catalog::starters();
        Self {
            quick_slots: array::from_fn(|index| index),
            dock_category: Some(entries[0].category),
            dock_starred: false,
            entries,
            recent: Vec::new(),
            category: Some(Category::Pencils),
            starred_only: false,
            active: 0,
            working: Default::default(),
            unavailable_adjustments: Vec::new(),
            starred: BTreeMap::new(),
            unavailable_stars: Vec::new(),
            loaded: false,
        }
    }
}

impl Shelf {
    const MAX_CUSTOM_BRUSHES: usize = 256;

    pub fn dock_category(&self) -> Option<Category> {
        self.dock_category
    }

    pub fn dock_starred(&self) -> bool {
        self.dock_starred
    }

    pub fn browse(&mut self, category: Option<Category>) {
        self.dock_starred = false;
        self.dock_category = category;
    }

    pub fn toggle_dock_starred(&mut self) {
        self.dock_starred = !self.dock_starred;
    }

    pub fn is_starred(&self, index: usize) -> bool {
        self.entries.get(index).is_some_and(|r| {
            self.starred
                .get(&r.category)
                .is_some_and(|names| names.contains(r.name.as_str()))
        })
    }

    pub fn toggle_star(&mut self, index: usize) -> bool {
        let Some(recipe) = self.entries.get(index) else {
            return false;
        };
        let names = self.starred.entry(recipe.category).or_default();
        if names.remove(recipe.name.as_str()) {
            if names.is_empty() {
                self.starred.remove(&recipe.category);
            }
            false
        } else {
            names.insert(recipe.name.clone());
            true
        }
    }

    pub fn starred_count(&self) -> usize {
        self.entries
            .iter()
            .enumerate()
            .filter(|(i, _)| self.is_starred(*i))
            .count()
    }

    pub fn dock_entries(&self) -> Vec<usize> {
        if self.dock_starred {
            self.entries
                .iter()
                .enumerate()
                .filter(|(index, _)| self.is_starred(*index))
                .map(|(index, _)| index)
                .collect()
        } else {
            self.dock_indices()
        }
    }

    fn dock_indices(&self) -> Vec<usize> {
        if let Some(category) = self.dock_category {
            self.entries
                .iter()
                .enumerate()
                .filter(|(_, recipe)| recipe.category == category)
                .map(|(index, _)| index)
                .collect()
        } else {
            self.quick_slots.to_vec()
        }
    }

    pub fn entries(&self) -> &[Recipe] {
        &self.entries
    }

    pub fn active(&self) -> &Recipe {
        &self.entries[self.active]
    }

    pub fn filtered(&self) -> impl Iterator<Item = (usize, &Recipe)> {
        self.entries.iter().enumerate().filter(|(index, r)| {
            if self.starred_only {
                self.is_starred(*index)
            } else {
                self.category.is_none_or(|c| c == r.category)
            }
        })
    }

    pub fn filter(&mut self, category: Option<Category>) {
        self.starred_only = false;
        self.category = category;
    }

    pub fn filter_starred(&mut self) {
        self.starred_only = true;
    }

    pub fn open(&mut self) {
        if self.starred_only {
            if !self.is_starred(self.active) {
                self.starred_only = false;
                self.category = Some(self.active().category);
            }
        } else if self.category.is_some_and(|c| c != self.active().category) {
            self.category = Some(self.active().category);
        }
    }

    pub fn saved_brush(&self, index: usize) -> Brush {
        let mut brush = self.entries[index].brush;
        if let Some(settings) = self.working.get(&index) {
            brush.diameter = settings.diameter;
            brush.opacity = settings.opacity;
            brush.smoothing = settings.smoothing;
        }
        brush
    }

    pub fn previous_brush(&self) -> Option<usize> {
        self.recent
            .iter()
            .rev()
            .copied()
            .find(|&index| index != self.active)
    }

    fn place_in_slots(slots: &mut [usize], selected: usize, recent: &[usize]) {
        if slots.contains(&selected) {
            return;
        }
        if let Some((slot, _)) = slots
            .iter()
            .enumerate()
            .rev()
            .min_by_key(|(_, index)| recent.iter().position(|item| item == *index))
        {
            slots[slot] = selected;
        }
    }

    pub fn choose(&mut self, index: usize, working: &mut Brush) {
        if index < self.entries.len() {
            self.working
                .insert(self.active, WorkingSettings::from(*working));
            if index != self.active {
                self.recent
                    .retain(|&item| item != self.active && item != index);
                self.recent.extend([self.active, index]);
            }
            Self::place_in_slots(&mut self.quick_slots, index, &self.recent);
            self.active = index;
            self.browse(self.dock_category.map(|_| self.active().category));
            *working = Brush {
                ink: working.ink,
                ..self.saved_brush(index)
            };
            self.open();
        }
    }

    pub fn add(&mut self, recipe: Recipe) -> Result<usize, &'static str> {
        // A new bundled name must never prevent loading an older user library.
        let mut personal = self
            .entries
            .iter()
            .filter(|r| r.category == Category::Custom);
        if personal.clone().count() >= Self::MAX_CUSTOM_BRUSHES {
            return Err("Brush library is full.");
        }
        if personal.any(|r| r.name.eq_ignore_ascii_case(&recipe.name)) {
            return Err("Choose a unique name for the new brush.");
        }
        self.entries.push(recipe);
        Ok(self.entries.len() - 1)
    }
}
