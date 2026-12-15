//! Brushes are named recipes. Ink belongs to the artist's current palette.
use std::{array, collections::BTreeMap};

use crate::config::{Desktop, Profile, TOOL_DIAMETER};

use super::{Brush, Category, catalog};

mod working;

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
        if !TOOL_DIAMETER.contains(&brush.diameter)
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

    /// Plain-English use-case description for hover tooltips.
    pub fn description(&self) -> String {
        if let Some(note) = catalog::description(&self.name) {
            return note.to_owned();
        }
        use super::Tip::*;
        let kind = match self.brush.tip {
            Blender => "Custom smudge blender — softens & pulls existing paint",
            Bristle if self.brush.wet > 0 => {
                "Custom wet bristle paint — blends with textured strokes"
            }
            Bristle => "Custom dry bristle brush — textured painterly strokes",
            Flat if self.brush.wet > 0 => "Custom wet chisel flat — painterly planes & blending",
            Flat => "Custom direction-following flat brush",
            Nib => "Custom tapered ink nib for expressive linework",
            Pencil => "Custom textured pencil for sketching and shading",
            Wash if self.brush.wet > 0 => "Custom wet watercolor — melts & mixes colors on canvas",
            Wash => "Custom translucent wash brush for smooth glazing",
            Air => "Custom soft airbrush for smooth tonal transitions",
            Pastel => "Custom dry textured pastel brush",
            Rake | Lock | Silk | Shine => "Custom multi-strand ribbon brush for hair & fibers",
            OutlineLock => "Custom two-color outlined lock ribbon using primary & secondary ink",
            ShadeRibbon => "Custom two-color shaded ribbon grading from primary to secondary ink",
            Wedge => "Custom asymmetric wedge brush — crisp one side, feathered on the other",
            Flick => "Custom dual-tapered flick brush for sharp accents",
            Round if self.brush.wet > 0 => "Custom wet round brush — paints and mixes color",
            Round => "Custom round brush",
        };
        kind.to_owned()
    }
}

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

#[cfg(test)]
mod tests {
    use crate::brush::Quality;

    use super::*;

    #[test]
    fn browsing_does_not_select_a_brush_or_lose_it_on_resize() {
        let mut shelf = Shelf::default();
        shelf.browse(Some(Category::Hair));
        shelf.next_dock_page(3);
        let (page, _, brushes) = shelf.dock_page(3);
        assert_eq!(page, 1);
        assert_eq!(shelf.active, 0);
        let mut brush = Brush::default();
        shelf.choose(*brushes.last().unwrap(), &mut brush);
        assert!(shelf.dock_page(2).2.contains(&shelf.active));
        assert_eq!(shelf.active().category, Category::Hair);
    }

    #[test]
    fn previous_brush_toggles_and_restores_working_size() {
        let mut shelf = Shelf::default();
        let mut brush = shelf.active().brush;
        assert_eq!(shelf.previous_brush(), None);
        brush.diameter = 31;
        shelf.choose(1, &mut brush);
        brush.diameter = 17;
        shelf.choose(1, &mut brush);
        let previous = shelf.previous_brush().unwrap();
        assert_eq!(previous, 0);
        shelf.choose(previous, &mut brush);
        assert_eq!(brush.diameter, 31);
        let previous = shelf.previous_brush().unwrap();
        assert_eq!(previous, 1);
        shelf.choose(previous, &mut brush);
        assert_eq!(brush.diameter, 17);
    }

    #[test]
    fn compiled_slots_fit_the_catalog_and_retain_the_active_brush() {
        let mut shelf = Shelf::default();
        assert_eq!(shelf.quick_slots.len(), Desktop::QUICK_BRUSH_SLOTS);
        assert!(shelf.quick_slots.len() <= shelf.entries.len());
        let mut brush = shelf.active().brush;
        shelf.choose(shelf.entries.len() - 1, &mut brush);
        assert!(shelf.quick_slots.contains(&shelf.active));
    }

    #[test]
    fn quick_slots_stay_put_and_replace_the_least_recent_brush() {
        let mut shelf = Shelf::default();
        let mut brush = shelf.active().brush;
        shelf.browse(None);
        let count = Desktop::QUICK_BRUSH_SLOTS;
        let mut expected: Vec<_> = (0..count).collect();
        assert_eq!(shelf.dock_page(count).2, expected);

        for index in 0..count {
            shelf.choose(index, &mut brush);
        }
        shelf.choose(0, &mut brush);
        assert_eq!(shelf.dock_page(count).2, expected);

        // Brush 1 is now the least recent. Only its slot should change.
        let outside = count;
        shelf.choose(outside, &mut brush);
        expected[1] = outside;
        assert_eq!(shelf.dock_page(count).2, expected);
        shelf.choose(2, &mut brush);
        assert_eq!(shelf.dock_page(count).2, expected);
    }

    #[test]
    fn starter_names_do_not_block_older_personal_recipes() {
        let mut shelf = Shelf::default();
        let recipe = Recipe::new("Hair lock", Brush::default()).unwrap();
        let index = shelf.add(recipe.clone()).unwrap();
        let mut loaded = Shelf::decode(&shelf.encode()).unwrap();
        assert_eq!(loaded.entries()[index], recipe);
        assert!(loaded.add(recipe).is_err());
    }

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
        assert_eq!(
            copy.pages(),
            copy.entries()
                .iter()
                .filter(|r| r.category == Category::Custom)
                .count()
                .div_ceil(Shelf::PAGE_SIZE)
        );
        assert!(Shelf::decode(&encoded.replace("Petal\tRound\t37", "Petal\tRound\t999")).is_none());
    }
}
