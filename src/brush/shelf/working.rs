//! Persist adjustments separately from recipes. Category and name survive
//! catalog reordering, including custom brushes named after a starter.
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

use crate::config::TOOL_DIAMETER;

use super::{Brush, Category, Shelf, WorkingSettings};

struct SavedTools {
    adjustments: BTreeMap<usize, WorkingSettings>,
    eraser: Option<u32>,
    unavailable: Vec<String>,
    starred: BTreeMap<Category, BTreeSet<String>>,
    unavailable_stars: Vec<String>,
}

impl From<Brush> for WorkingSettings {
    fn from(brush: Brush) -> Self {
        Self {
            diameter: brush.diameter,
            opacity: brush.opacity,
            smoothing: brush.smoothing,
        }
    }
}

impl Shelf {
    // Startup only appends custom slots. Keep any early edits and navigation.
    pub(crate) fn install_library(&mut self, library: Self) {
        self.entries = library.entries;
        self.loaded = true;
    }

    pub(crate) fn encode_tools(&self, active: Brush, eraser: Option<u32>) -> String {
        let mut text = String::new();
        if let Some(size) = eraser {
            writeln!(text, "eraser\t{size}").expect("write to String");
        }
        for (index, recipe) in self.entries.iter().enumerate() {
            let brush = if index == self.active {
                active
            } else {
                self.saved_brush(index)
            };
            if WorkingSettings::from(brush) != WorkingSettings::from(recipe.brush) {
                writeln!(
                    text,
                    "{:?}\t{}\t{}\t{}\t{}",
                    recipe.category, recipe.name, brush.diameter, brush.opacity, brush.smoothing
                )
                .expect("write to String");
            }
        }
        for line in &self.unavailable_adjustments {
            writeln!(text, "{line}").expect("write to String");
        }
        for (category, names) in &self.starred {
            for name in names {
                writeln!(text, "star\t{category:?}\t{name}").expect("write to String");
            }
        }
        for line in &self.unavailable_stars {
            writeln!(text, "{line}").expect("write to String");
        }
        text
    }

    pub(crate) fn restore_tools(
        &mut self,
        text: &str,
        active: &mut Brush,
        eraser: &mut Option<u32>,
    ) -> Option<()> {
        let mut saved = self.parse_tools(text)?;
        // Never replace settings changed while the worker was loading.
        let active_changed =
            WorkingSettings::from(*active) != WorkingSettings::from(self.active().brush);
        if !active_changed
            && !self.working.contains_key(&self.active)
            && let Some(settings) = saved.adjustments.get(&self.active)
        {
            active.diameter = settings.diameter;
            active.opacity = settings.opacity;
            active.smoothing = settings.smoothing;
        }
        saved.adjustments.append(&mut self.working);
        self.working = saved.adjustments;
        self.unavailable_adjustments = saved.unavailable;
        for (category, names) in saved.starred {
            self.starred.entry(category).or_default().extend(names);
        }
        self.unavailable_stars = saved.unavailable_stars;
        *eraser = eraser.or(saved.eraser);
        Some(())
    }

    fn parse_tools(&self, text: &str) -> Option<SavedTools> {
        let mut eraser = None;
        let mut settings = BTreeMap::new();
        let mut unavailable = Vec::new();
        let mut starred: BTreeMap<Category, BTreeSet<String>> = BTreeMap::new();
        let mut unavailable_stars = Vec::new();
        for line in text.lines() {
            let mut fields = line.split('\t');
            let category = fields.next()?;
            if category == "eraser" {
                let size = fields.next()?.parse().ok()?;
                if !TOOL_DIAMETER.contains(&size)
                    || eraser.replace(size).is_some()
                    || fields.next().is_some()
                {
                    return None;
                }
                continue;
            }
            if category == "star" {
                let brush_cat = fields.next()?;
                let name = fields.next()?;
                if brush_cat.is_empty() || name.is_empty() || fields.next().is_some() {
                    return None;
                }
                if let Some(recipe) = self.entries.iter().find(|recipe| {
                    recipe.name == name && format!("{:?}", recipe.category) == brush_cat
                }) {
                    starred
                        .entry(recipe.category)
                        .or_default()
                        .insert(recipe.name.clone());
                } else {
                    unavailable_stars.push(line.to_owned());
                }
                continue;
            }
            let name = fields.next()?;
            let adjustment = WorkingSettings {
                diameter: fields.next()?.parse().ok()?,
                opacity: fields.next()?.parse().ok()?,
                smoothing: fields.next()?.parse().ok()?,
            };
            if name.is_empty()
                || category.is_empty()
                || fields.next().is_some()
                || !TOOL_DIAMETER.contains(&adjustment.diameter)
                || !(1..=100).contains(&adjustment.opacity)
                || adjustment.smoothing > 100
            {
                return None;
            }
            // A preset can disappear during a catalog update. Retain its valid
            // record without preventing the remaining tools from loading.
            let index = self.entries.iter().position(|recipe| {
                recipe.name == name && format!("{:?}", recipe.category) == category
            });
            if let Some(index) = index {
                if settings.insert(index, adjustment).is_some() {
                    return None;
                }
            } else {
                unavailable.push(line.to_owned());
            }
        }
        Some(SavedTools {
            adjustments: settings,
            eraser,
            unavailable,
            starred,
            unavailable_stars,
        })
    }
}
