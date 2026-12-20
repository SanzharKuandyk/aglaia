//! Shared by Cargo's build script and the runtime preference loader.
//! Consume known keys once, then reject anything left over.
use std::{collections::BTreeMap, fmt::Display, ops::RangeInclusive, str::FromStr};

pub const DOCK_WIDTH: RangeInclusive<u16> = 176..=240;
pub const TOOL_DIAMETER: RangeInclusive<u32> = 1..=512;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EditorValues {
    pub eraser_diameter_px: u32,
    pub dock_width_px: u16,
    pub history_steps: usize,
    pub history_mib: usize,
    pub timelapse_mib: usize,
    pub opacity_merge_ms: u64,
    pub ellipse_error_px: f64,
}

pub struct Settings<'a> {
    entries: BTreeMap<&'a str, (usize, &'a str)>,
}

impl<'a> Settings<'a> {
    pub fn take(&mut self, key: &str) -> Option<(usize, &'a str)> {
        self.entries.remove(key)
    }

    pub fn parse(text: &'a str) -> Result<Self, String> {
        let mut entries = BTreeMap::new();
        for (index, line) in text.lines().enumerate() {
            let number = index + 1;
            let line = line.split('#').next().unwrap_or_default().trim();
            if line.is_empty() {
                continue;
            }
            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| format!("line {number}: expected key = value"))?;
            let key = key.trim();
            if entries.insert(key, (number, value.trim())).is_some() {
                return Err(format!("line {number}: duplicate key '{key}'"));
            }
        }
        Ok(Self { entries })
    }

    pub fn number<T: FromStr + PartialOrd + Display>(
        &mut self,
        key: &str,
        range: RangeInclusive<T>,
        fallback: Option<T>,
    ) -> Result<T, String> {
        let Some((line, raw)) = self.take(key) else {
            return fallback.ok_or_else(|| format!("missing key '{key}'"));
        };
        // Range membership rejects non-finite floating point values too.
        raw.parse()
            .ok()
            .filter(|value| range.contains(value))
            .ok_or_else(|| {
                format!(
                    "line {line}: '{key}' must be a number in {}..={}",
                    range.start(),
                    range.end()
                )
            })
    }

    pub fn editor(&mut self, defaults: Option<EditorValues>) -> Result<EditorValues, String> {
        Ok(EditorValues {
            eraser_diameter_px: self.number(
                "eraser_diameter_px",
                TOOL_DIAMETER,
                defaults.map(|d| d.eraser_diameter_px),
            )?,
            // Leave room for the six layer actions, gaps and insets.
            dock_width_px: self.number(
                "dock_width_px",
                DOCK_WIDTH,
                defaults.map(|d| d.dock_width_px),
            )?,
            history_steps: self.number(
                "history_steps",
                1..=4096,
                defaults.map(|d| d.history_steps),
            )?,
            history_mib: self.number("history_mib", 1..=1024, defaults.map(|d| d.history_mib))?,
            timelapse_mib: self.number(
                "timelapse_mib",
                1..=2048,
                defaults.map(|d| d.timelapse_mib),
            )?,
            opacity_merge_ms: self.number(
                "opacity_merge_ms",
                0..=5000,
                defaults.map(|d| d.opacity_merge_ms),
            )?,
            // Half a pixel is the minimum supported ellipse radius.
            ellipse_error_px: self.number(
                "ellipse_error_px",
                0.01..=0.5,
                defaults.map(|d| d.ellipse_error_px),
            )?,
        })
    }

    pub fn finish(self) -> Result<(), String> {
        if let Some((key, (line, _))) = self.entries.first_key_value() {
            return Err(format!("line {line}: unknown key '{key}'"));
        }
        Ok(())
    }
}
