//! Only the build script and unit tests need the code generator.
use super::settings::{EditorValues, Settings};

pub fn desktop(text: &str) -> Result<String, String> {
    let mut settings = Settings::parse(text)?;
    let capacity: usize = settings.number("motion_capacity", 4..=1024, None)?;
    let interval_us: u64 = settings.number("motion_interval_us", 100..=16_000, None)?;
    let slots: usize = settings.number("quick_brush_slots", 3..=24, None)?;
    let EditorValues {
        eraser_diameter_px,
        dock_width_px,
        history_steps,
        history_mib,
        timelapse_mib,
        opacity_merge_ms,
        ellipse_error_px,
    } = settings.editor(None)?;
    settings.finish()?;

    // Only validated numbers enter the generated source. Debug formatting
    // for f64 preserves the precision of the parsed tolerance.
    Ok(format!(
        r#"impl Profile for Desktop {{
    const MOTION_CAPACITY: usize = {capacity};
    const MOTION_INTERVAL_US: u64 = {interval_us};
    const QUICK_BRUSH_SLOTS: usize = {slots};
    const EDITOR: EditorValues = EditorValues {{
        eraser_diameter_px: {eraser_diameter_px},
        dock_width_px: {dock_width_px},
        history_steps: {history_steps},
        history_mib: {history_mib},
        timelapse_mib: {timelapse_mib},
        opacity_merge_ms: {opacity_merge_ms},
        ellipse_error_px: {ellipse_error_px:?},
    }};
}}
"#
    ))
}

#[cfg(test)]
mod tests {
    use super::desktop;

    const INPUT: &str = include_str!("../../config/desktop.txt");

    #[test]
    fn every_key_is_required_and_build_limits_are_checked() {
        desktop(INPUT).unwrap();
        for line in INPUT
            .lines()
            .filter(|line| !line.trim_start().starts_with('#'))
        {
            let Some((key, _)) = line.split_once('=') else {
                continue;
            };
            let missing = INPUT.replacen(line, "", 1);
            assert!(desktop(&missing).unwrap_err().contains(key.trim()));
            let invalid = INPUT.replacen(line, &format!("{key}= -1"), 1);
            assert!(desktop(&invalid).unwrap_err().contains(key.trim()));
        }
    }

    #[test]
    fn rejects_typos_duplicates_and_source_fragments() {
        for bad in [
            "unknown = 1",
            "motion_capacity = 3",
            "history_steps = 1",
            "invalid",
        ] {
            assert!(desktop(&format!("{INPUT}\n{bad}")).is_err());
        }
        for (key, bad) in [
            ("motion_capacity", "3"),
            ("motion_interval_us", "16001"),
            ("quick_brush_slots", "25"),
            ("motion_capacity", "4; panic!()"),
        ] {
            let original = INPUT
                .lines()
                .find(|line| line.trim_start().starts_with(key))
                .unwrap();
            let invalid = INPUT.replacen(original, &format!("{key} = {bad}"), 1);
            assert!(desktop(&invalid).unwrap_err().contains(key));
        }
    }
}
