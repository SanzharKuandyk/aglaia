//! Persist adjustments separately from recipes. Category and name survive
//! catalog reordering, including custom brushes named after a starter.
use std::{collections::BTreeMap, fmt::Write};

use crate::config::TOOL_DIAMETER;

use super::{Brush, Shelf, WorkingSettings};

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
        text
    }

    pub(crate) fn restore_tools(
        &mut self,
        text: &str,
        active: &mut Brush,
        eraser: &mut Option<u32>,
    ) -> Option<()> {
        let (mut saved, saved_eraser) = self.parse_tools(text)?;
        // Never replace settings changed while the worker was loading.
        let active_changed =
            WorkingSettings::from(*active) != WorkingSettings::from(self.active().brush);
        if !active_changed
            && !self.working.contains_key(&self.active)
            && let Some(settings) = saved.get(&self.active)
        {
            active.diameter = settings.diameter;
            active.opacity = settings.opacity;
            active.smoothing = settings.smoothing;
        }
        saved.append(&mut self.working);
        self.working = saved;
        *eraser = eraser.or(saved_eraser);
        Some(())
    }

    fn parse_tools(&self, text: &str) -> Option<(BTreeMap<usize, WorkingSettings>, Option<u32>)> {
        let mut eraser = None;
        let mut settings = BTreeMap::new();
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
            let name = fields.next()?;
            let index = self.entries.iter().position(|recipe| {
                recipe.name == name && format!("{:?}", recipe.category) == category
            })?;
            let adjustment = WorkingSettings {
                diameter: fields.next()?.parse().ok()?,
                opacity: fields.next()?.parse().ok()?,
                smoothing: fields.next()?.parse().ok()?,
            };
            if fields.next().is_some()
                || !TOOL_DIAMETER.contains(&adjustment.diameter)
                || !(1..=100).contains(&adjustment.opacity)
                || adjustment.smoothing > 100
                || settings.insert(index, adjustment).is_some()
            {
                return None;
            }
        }
        Some((settings, eraser))
    }
}
