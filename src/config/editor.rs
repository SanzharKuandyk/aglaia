//! Cargo specializes Desktop from config/desktop.txt. Personal overrides stay local.
use std::time::Duration;

use super::settings::{EditorValues, Settings};

const MIB: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EditorConfig {
    pub(crate) eraser_diameter_px: u32,
    pub(crate) history: HistoryPolicy,
    pub(crate) dock_width_px: u16,
    pub(crate) ellipse_error_px: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HistoryPolicy {
    pub steps: usize,
    pub bytes: usize,
    pub timelapse_bytes: usize,
    pub opacity_merge: Duration,
}

pub(crate) trait Profile {
    const EDITOR: EditorValues;
    const MOTION_INTERVAL_US: u64;
    const MOTION_CAPACITY: usize;
    const QUICK_BRUSH_SLOTS: usize;
}

pub(crate) struct Desktop;

include!(concat!(env!("OUT_DIR"), "/desktop.rs"));

impl Default for HistoryPolicy {
    fn default() -> Self {
        EditorConfig::default().history
    }
}

impl Default for EditorConfig {
    fn default() -> Self {
        Self::COMPILED
    }
}

impl EditorConfig {
    const COMPILED: Self = Self::from_values(Desktop::EDITOR);

    const fn from_values(values: EditorValues) -> Self {
        Self {
            eraser_diameter_px: values.eraser_diameter_px,
            dock_width_px: values.dock_width_px,
            history: HistoryPolicy {
                steps: values.history_steps,
                bytes: values.history_mib * MIB,
                timelapse_bytes: values.timelapse_mib * MIB,
                opacity_merge: Duration::from_millis(values.opacity_merge_ms),
            },
            ellipse_error_px: values.ellipse_error_px,
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        let mut settings = Settings::parse(text).ok()?;
        let values = settings.editor(Some(Desktop::EDITOR)).ok()?;
        settings.finish().ok()?;
        Some(Self::from_values(values))
    }
}

#[test]
fn partial_settings_inherit_defaults_and_invalid_files_are_rejected() {
    let settings = EditorConfig::parse("# in MiB\nhistory_mib = 24\nellipse_error_px=0.1").unwrap();
    assert_eq!(settings.history.bytes, 24 * MIB);
    assert_eq!(settings.history.steps, Desktop::EDITOR.history_steps);
    assert_eq!(settings.ellipse_error_px, 0.1);
    for invalid in [
        "motion_interval_us=1000",
        "quick_brush_slots=6",
        "history_steps=2\nhistory_steps=3",
        "dock_width_px=175",
        "dock_width_px=241",
        "eraser_diameter_px=0",
        "eraser_diameter_px=513",
        "history_steps=0",
        "timelapse_mib=0",
        "timelapse_mib=2049",
        "history_mib=18446744073709551615",
        "ellipse_error_px=NaN",
        "opacity_merge_ms=5001",
        "history_steps=1\ntypo=3",
    ] {
        assert!(EditorConfig::parse(invalid).is_none());
    }
}
