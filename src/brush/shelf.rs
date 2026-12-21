//! Brushes are named recipes. Ink belongs to the artist's current palette.
use std::{array, collections::BTreeMap};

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
    dock_anchor: usize,
    entries: Vec<Recipe>,
    // Working adjustments never modify a stored recipe.
    working: BTreeMap<usize, WorkingSettings>,
    // Keep adjustments for retired presets so library upgrades are reversible.
    unavailable_adjustments: Vec<String>,
    quick_slots: QuickSlots,
    recent: Vec<usize>,
    pub active: usize,
    pub page: usize,
    pub category: Option<Category>,
    pub loaded: bool,
}

impl Default for Shelf {
    fn default() -> Self {
        let entries = catalog::starters();
        Self {
            quick_slots: array::from_fn(|index| index),
            dock_category: Some(entries[0].category),
            dock_anchor: 0,
            entries,
            recent: Vec::new(),
            category: Some(Category::Pencils),
            active: 0,
            working: Default::default(),
            unavailable_adjustments: Vec::new(),
            page: 0,
            loaded: false,
        }
    }
}

impl Shelf {
    const MAX_CUSTOM_BRUSHES: usize = 256;
    pub const COLUMNS: usize = 3;
    pub const PAGE_SIZE: usize = Self::COLUMNS * 3;

    pub fn dock_category(&self) -> Option<Category> {
        self.dock_category
    }

    pub fn browse(&mut self, category: Option<Category>) {
        self.dock_category = category;
        self.dock_anchor = self.active;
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

    // Keep the same brush in view when the window changes height.
    pub fn dock_page(&self, rows: usize) -> (usize, usize, Vec<usize>) {
        let rows = rows.max(1);
        let indices = self.dock_indices();
        let page = indices
            .iter()
            .position(|&i| i == self.dock_anchor)
            .unwrap_or(0)
            / rows;
        let pages = indices.len().div_ceil(rows).max(1);
        (
            page,
            pages,
            indices.into_iter().skip(page * rows).take(rows).collect(),
        )
    }

    pub fn next_dock_page(&mut self, rows: usize) {
        let (page, pages, _) = self.dock_page(rows);
        let first = ((page + 1) % pages) * rows;
        self.dock_anchor = self
            .dock_indices()
            .get(first)
            .copied()
            .unwrap_or(self.active);
    }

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
            self.category = Some(self.active().category)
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
