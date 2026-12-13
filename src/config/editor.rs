//! Compile-time defaults and optional per-installation editor.txt overrides.
use std::time::Duration;

const MIB: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EditorConfig {
    pub(crate) history: HistoryPolicy,
    pub(crate) dock_width_px: u16,
    pub(crate) ellipse_error_px: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HistoryPolicy {
    pub steps: usize,
    pub bytes: usize,
    pub opacity_merge: Duration,
}

pub(crate) trait Profile {
    const EDITOR: EditorConfig;
    const MOTION_INTERVAL: Duration;
    const MOTION_CAPACITY: usize;
}

pub(crate) struct Desktop;

impl Profile for Desktop {
    const EDITOR: EditorConfig = EditorConfig {
        dock_width_px: 176,
        history: HistoryPolicy {
            steps: 256,
            bytes: 128 * MIB,
            opacity_merge: Duration::from_millis(400),
        },
        ellipse_error_px: 0.25,
    };

    // Bound latency during sustained input and memory during driver bursts.
    const MOTION_INTERVAL: Duration = Duration::from_millis(2);
    const MOTION_CAPACITY: usize = 256;
}

impl Default for HistoryPolicy {
    fn default() -> Self {
        EditorConfig::default().history
    }
}

impl Default for EditorConfig {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl EditorConfig {
    const DEFAULT: Self = {
        let config = Desktop::EDITOR;
        assert!(config.valid());
        config
    };

    // Bounds keep allocations predictable, even on 32-bit builds. The
    // smallest accepted ellipse has a half-pixel radius.
    const fn valid(self) -> bool {
        // Six 24 px layer actions, gaps and side insets must fit on one row.
        self.dock_width_px >= 176
            && self.dock_width_px <= 240
            && self.history.steps > 0
            && self.history.steps <= 4096
            && self.history.bytes >= MIB
            && self.history.bytes <= 1024 * MIB
            && self.history.opacity_merge.as_millis() <= 5000
            && self.ellipse_error_px >= 0.01
            && self.ellipse_error_px <= 0.5
    }

    pub fn parse(text: &str) -> Option<Self> {
        let mut config = Self::default();
        for line in text.lines() {
            let line = line.split('#').next()?.trim();
            if line.is_empty() {
                continue;
            }
            let (key, value) = line.split_once('=')?;
            let value = value.trim();
            match key.trim() {
                "dock_width_px" => config.dock_width_px = value.parse().ok()?,
                "history_steps" => config.history.steps = value.parse().ok()?,
                "history_mib" => {
                    config.history.bytes = value.parse::<usize>().ok()?.checked_mul(MIB)?
                }
                "opacity_merge_ms" => {
                    config.history.opacity_merge = Duration::from_millis(value.parse().ok()?)
                }
                "ellipse_error_px" => config.ellipse_error_px = value.parse().ok()?,
                _ => return None,
            }
        }
        config.valid().then_some(config)
    }
}

#[test]
fn partial_settings_inherit_defaults_and_invalid_files_are_rejected() {
    let settings = EditorConfig::parse("# in MiB\nhistory_mib = 24\nellipse_error_px=0.1").unwrap();
    assert_eq!(settings.history.bytes, 24 * MIB);
    assert_eq!(settings.history.steps, Desktop::EDITOR.history.steps);
    assert_eq!(settings.ellipse_error_px, 0.1);
    for invalid in [
        "dock_width_px=175",
        "dock_width_px=241",
        "history_steps=0",
        "history_mib=18446744073709551615",
        "ellipse_error_px=NaN",
        "opacity_merge_ms=5001",
        "history_steps=1\ntypo=3",
    ] {
        assert!(EditorConfig::parse(invalid).is_none());
    }
}
