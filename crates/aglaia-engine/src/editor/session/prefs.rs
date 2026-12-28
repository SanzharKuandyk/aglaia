//! Persistent per-tool preferences carried across documents, Training sheets,
//! and application restarts via `tools.v1`.

use std::fmt::Write;

use crate::brush::Shelf;

use super::{
    FillMode, FillOptions, FinishMode, GradientPreset, LIQUIFY_DIAMETER_MAX, LIQUIFY_DIAMETER_MIN,
    LIQUIFY_STRENGTH_MAX, LIQUIFY_STRENGTH_MIN, LassoFillMode, LiquifyMode, LiquifyScope, Sampling,
    Session,
};

pub const LIQUIFY_DEFAULT_DIAMETER: u32 = 120;
pub const LIQUIFY_DEFAULT_STRENGTH: u8 = 55;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiquifyPrefs {
    pub mode: LiquifyMode,
    pub scope: LiquifyScope,
    pub diameter: u32,
    pub strength: u8,
    pub reverse: bool,
}

impl Default for LiquifyPrefs {
    fn default() -> Self {
        Self {
            mode: LiquifyMode::Push,
            scope: LiquifyScope::Active,
            diameter: LIQUIFY_DEFAULT_DIAMETER,
            strength: LIQUIFY_DEFAULT_STRENGTH,
            reverse: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FinishPrefs {
    pub mode: FinishMode,
    pub gradient_preset: GradientPreset,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ToolPrefs {
    pub liquify: LiquifyPrefs,
    pub finish: FinishPrefs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SavedToolPrefs {
    liquify: Option<LiquifyPrefs>,
    fill: Option<(Sampling, FillOptions)>,
    finish: Option<FinishPrefs>,
}

/// Encode brush shelf state, eraser size, and editor tool preferences into the
/// line-oriented `tools.v1` format. Only non-default entries are written.
pub fn encode_tools_file(shelf: &Shelf, session: &Session) -> String {
    let mut text = shelf.encode_tools(session.brush, session.eraser_override_px);
    let mut liquify = session.tool_prefs.liquify;
    let mut finish = session.tool_prefs.finish;
    if let Some(draft) = session.liquify_draft() {
        liquify = LiquifyPrefs {
            mode: draft.mode,
            scope: draft.scope,
            diameter: draft.diameter,
            strength: draft.strength,
            reverse: draft.reverse,
        };
    }
    if let Some(draft) = session.finish_draft() {
        finish = FinishPrefs {
            mode: draft.mode,
            gradient_preset: draft.gradient.preset,
        };
    }
    if liquify != LiquifyPrefs::default() {
        writeln!(
            text,
            "liquify\t{:?}\t{:?}\t{}\t{}\t{}",
            liquify.mode,
            liquify.scope,
            liquify.diameter,
            liquify.strength,
            u8::from(liquify.reverse),
        )
        .expect("write to String");
    }
    if session.fill_sampling != Sampling::Current || session.fill_options != FillOptions::default()
    {
        let opts = session.fill_options;
        writeln!(
            text,
            "fill\t{:?}\t{:?}\t{:?}\t{}\t{}\t{}",
            opts.mode,
            session.fill_sampling,
            opts.lasso_mode,
            opts.tolerance,
            opts.gap,
            opts.expand,
        )
        .expect("write to String");
    }
    if finish != FinishPrefs::default() {
        writeln!(
            text,
            "finish\t{:?}\t{:?}",
            finish.mode, finish.gradient_preset
        )
        .expect("write to String");
    }
    text
}

/// Restore brush overrides, active preset, eraser size, and tool preferences
/// atomically. Returns `None` if any line fails validation so a corrupt file is
/// never overwritten.
pub fn restore_tools_file(text: &str, shelf: &mut Shelf, session: &mut Session) -> Option<()> {
    let mut shelf_lines = String::new();
    let mut saved = SavedToolPrefs {
        liquify: None,
        fill: None,
        finish: None,
    };
    for line in text.lines() {
        let mut fields = line.split('\t');
        match fields.next()? {
            "liquify" => {
                if saved.liquify.is_some() {
                    return None;
                }
                saved.liquify = Some(parse_liquify(fields)?);
            }
            "fill" => {
                if saved.fill.is_some() {
                    return None;
                }
                saved.fill = Some(parse_fill(fields)?);
            }
            "finish" => {
                if saved.finish.is_some() {
                    return None;
                }
                saved.finish = Some(parse_finish(fields)?);
            }
            _ => {
                shelf_lines.push_str(line);
                shelf_lines.push('\n');
            }
        }
    }
    shelf.restore_tools(
        &shelf_lines,
        &mut session.brush,
        &mut session.eraser_override_px,
    )?;
    if let Some(liquify) = saved.liquify
        && session.tool_prefs.liquify == LiquifyPrefs::default()
    {
        session.tool_prefs.liquify = liquify;
    }
    if let Some((sampling, options)) = saved.fill
        && session.fill_sampling == Sampling::Current
        && session.fill_options == FillOptions::default()
    {
        session.fill_sampling = sampling;
        session.fill_options = options;
    }
    if let Some(finish) = saved.finish
        && session.tool_prefs.finish == FinishPrefs::default()
    {
        session.tool_prefs.finish = finish;
    }
    Some(())
}

fn parse_liquify<'a>(mut fields: impl Iterator<Item = &'a str>) -> Option<LiquifyPrefs> {
    let mode = match fields.next()? {
        "Push" => LiquifyMode::Push,
        "Pinch" => LiquifyMode::Pinch,
        "Expand" => LiquifyMode::Expand,
        "Twirl" => LiquifyMode::Twirl,
        "Reconstruct" => LiquifyMode::Reconstruct,
        _ => return None,
    };
    let scope = match fields.next()? {
        "Active" => LiquifyScope::Active,
        "Clipped" => LiquifyScope::Clipped,
        "Visible" => LiquifyScope::Visible,
        _ => return None,
    };
    let diameter: u32 = fields.next()?.parse().ok()?;
    let strength: u8 = fields.next()?.parse().ok()?;
    let reverse = match fields.next()? {
        "0" => false,
        "1" => true,
        _ => return None,
    };
    if fields.next().is_some()
        || !(LIQUIFY_DIAMETER_MIN..=LIQUIFY_DIAMETER_MAX).contains(&diameter)
        || !(LIQUIFY_STRENGTH_MIN..=LIQUIFY_STRENGTH_MAX).contains(&strength)
    {
        return None;
    }
    Some(LiquifyPrefs {
        mode,
        scope,
        diameter,
        strength,
        reverse,
    })
}

fn parse_fill<'a>(mut fields: impl Iterator<Item = &'a str>) -> Option<(Sampling, FillOptions)> {
    let mode = match fields.next()? {
        "Bucket" => FillMode::Bucket,
        "Enclose" => FillMode::Enclose,
        "Lasso" => FillMode::Lasso,
        _ => return None,
    };
    let sampling = match fields.next()? {
        "Current" => Sampling::Current,
        "Visible" => Sampling::Visible,
        "References" => Sampling::References,
        _ => return None,
    };
    let lasso_mode = match fields.next()? {
        "Paint" => LassoFillMode::Paint,
        "Gradient" => LassoFillMode::Gradient,
        "Cut" => LassoFillMode::Cut,
        _ => return None,
    };
    let tolerance: u8 = fields.next()?.parse().ok()?;
    let gap: u8 = fields.next()?.parse().ok()?;
    let expand: u8 = fields.next()?.parse().ok()?;
    if fields.next().is_some() || tolerance > 60 || gap > 6 || expand > 3 {
        return None;
    }
    Some((
        sampling,
        FillOptions {
            mode,
            tolerance,
            gap,
            expand,
            lasso_mode,
        },
    ))
}

fn parse_finish<'a>(mut fields: impl Iterator<Item = &'a str>) -> Option<FinishPrefs> {
    let mode = match fields.next()? {
        "Color" => FinishMode::Color,
        "Curve" => FinishMode::Curve,
        "Blur" => FinishMode::Blur,
        "Gradient" => FinishMode::Gradient,
        _ => return None,
    };
    let gradient_preset = match fields.next()? {
        "Skin" => GradientPreset::Skin,
        "Sunset" => GradientPreset::Sunset,
        "Moonlight" => GradientPreset::Moonlight,
        "Sakura" => GradientPreset::Sakura,
        "Sepia" => GradientPreset::Sepia,
        "FromInk" => GradientPreset::FromInk,
        _ => return None,
    };
    if fields.next().is_some() {
        return None;
    }
    Some(FinishPrefs {
        mode,
        gradient_preset,
    })
}

#[cfg(test)]
mod tests {
    use crate::{
        brush::Shelf,
        document::Document,
        editor::{
            FillMode, FinishMode, GradientPreset, LassoFillMode, LiquifyMode, LiquifyScope,
            Sampling, Session,
        },
    };

    use super::{encode_tools_file, restore_tools_file};

    #[test]
    fn tools_file_round_trips_active_brush_liquify_fill_and_finish_prefs() {
        let mut shelf = Shelf::default();
        let mut session = Session::new(Document::new("Prefs".into(), 64, 64).unwrap());
        session.brush = shelf.active().brush;
        shelf.choose(2, &mut session.brush);
        session.brush.diameter = 34;
        session.eraser_override_px = Some(48);
        session.tool_prefs.liquify.mode = LiquifyMode::Twirl;
        session.tool_prefs.liquify.scope = LiquifyScope::Visible;
        session.tool_prefs.liquify.diameter = 192;
        session.tool_prefs.liquify.strength = 80;
        session.tool_prefs.liquify.reverse = true;
        session.fill_sampling = Sampling::References;
        session.fill_options.mode = FillMode::Lasso;
        session.fill_options.lasso_mode = LassoFillMode::Gradient;
        session.fill_options.tolerance = 24;
        session.fill_options.gap = 4;
        session.fill_options.expand = 2;
        session.tool_prefs.finish.mode = FinishMode::Blur;
        session.tool_prefs.finish.gradient_preset = GradientPreset::Moonlight;

        let encoded = encode_tools_file(&shelf, &session);

        let mut restored_shelf = Shelf::default();
        let mut restored_session = Session::new(Document::new("Fresh".into(), 64, 64).unwrap());
        restored_session.brush = restored_shelf.active().brush;
        restore_tools_file(&encoded, &mut restored_shelf, &mut restored_session).unwrap();

        assert_eq!(restored_shelf.active, 2);
        assert_eq!(restored_session.brush.diameter, 34);
        assert_eq!(restored_session.eraser_override_px, Some(48));
        assert_eq!(restored_session.tool_prefs, session.tool_prefs);
        assert_eq!(restored_session.fill_sampling, Sampling::References);
        assert_eq!(restored_session.fill_options, session.fill_options);

        // Corrupt lines reject atomically without mutating state.
        let mut guard_shelf = Shelf::default();
        let mut guard_session = Session::new(Document::new("Guard".into(), 64, 64).unwrap());
        assert!(
            restore_tools_file(
                &format!("{encoded}liquify\tPush\tActive\t999\t55\t0\n"),
                &mut guard_shelf,
                &mut guard_session
            )
            .is_none()
        );
        assert_eq!(guard_shelf.active, 0);
        assert_eq!(guard_session.tool_prefs, Default::default());
    }
}
