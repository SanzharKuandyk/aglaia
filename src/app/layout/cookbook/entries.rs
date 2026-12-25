//! Declarative Cookbook entries for tools, layers, workflows and per-brush tips.
//! Hotkeys are stored as `Command` values so displayed keycaps track user rebindings.

use crate::{
    config::Command::{
        self, AlphaLock, Brush, ClipLayer, CycleBlend, Export, Fill, FillSource, Finish, Focus,
        HoldPan, HoldPick, HoldRotate, HoldZoom, Larger, Lasso, Layouts, Line, Liquify,
        MarkReference, Mirror, NewFolder, Object, PasteLayer, QuickActions, QuickKeys, Select,
        Smaller, Stabilize, ToggleReference, Transform, ValueCheck, VectorLayer,
    },
    text::{brush_diff as diff, brush_tip as tips, brush_use as uses, cookbook as copy},
};

use super::CookbookSection;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Illustration {
    SmartFill,
    Transform,
    Liquify,
    Finish,
    VectorInk,
    Reference,
    Folders,
    Clipping,
    AlphaLock,
    ValueExport,
    QuickMenu,
    HoldNav,
    StrokeSpeed,
    Macros,
}

pub(super) struct GuideEntry {
    pub section: CookbookSection,
    pub title: &'static str,
    pub summary: &'static str,
    pub tip: &'static str,
    pub diagram: Illustration,
    pub keys: &'static [Command],
    pub action: Option<(&'static str, Command)>,
}

pub(super) const ENTRIES: &[GuideEntry] = &[
    // Tools & Modes
    GuideEntry {
        section: CookbookSection::Tools,
        title: copy::SMART_FILL_TITLE,
        summary: copy::SMART_FILL_SUMMARY,
        tip: copy::SMART_FILL_TIP,
        diagram: Illustration::SmartFill,
        keys: &[Fill, FillSource, MarkReference],
        action: Some((copy::SMART_FILL_ACTION, Fill)),
    },
    GuideEntry {
        section: CookbookSection::Tools,
        title: copy::TRANSFORM_TITLE,
        summary: copy::TRANSFORM_SUMMARY,
        tip: copy::TRANSFORM_TIP,
        diagram: Illustration::Transform,
        keys: &[Lasso, Select, Transform],
        action: Some((copy::TRANSFORM_ACTION, Lasso)),
    },
    GuideEntry {
        section: CookbookSection::Tools,
        title: copy::LIQUIFY_TITLE,
        summary: copy::LIQUIFY_SUMMARY,
        tip: copy::LIQUIFY_TIP,
        diagram: Illustration::Liquify,
        keys: &[Liquify, Smaller, Larger],
        action: Some((copy::LIQUIFY_ACTION, Liquify)),
    },
    GuideEntry {
        section: CookbookSection::Tools,
        title: copy::FINISH_TITLE,
        summary: copy::FINISH_SUMMARY,
        tip: copy::FINISH_TIP,
        diagram: Illustration::Finish,
        keys: &[Finish],
        action: Some((copy::FINISH_ACTION, Finish)),
    },
    GuideEntry {
        section: CookbookSection::Tools,
        title: copy::VECTOR_INK_TITLE,
        summary: copy::VECTOR_INK_SUMMARY,
        tip: copy::VECTOR_INK_TIP,
        diagram: Illustration::VectorInk,
        keys: &[Line, VectorLayer, Object],
        action: Some((copy::VECTOR_INK_ACTION, VectorLayer)),
    },
    GuideEntry {
        section: CookbookSection::Tools,
        title: copy::REFERENCE_TITLE,
        summary: copy::REFERENCE_SUMMARY,
        tip: copy::REFERENCE_TIP,
        diagram: Illustration::Reference,
        keys: &[PasteLayer, ToggleReference],
        action: Some((copy::REFERENCE_ACTION, ToggleReference)),
    },
    // Layers & Export
    GuideEntry {
        section: CookbookSection::Layers,
        title: copy::FOLDERS_TITLE,
        summary: copy::FOLDERS_SUMMARY,
        tip: copy::FOLDERS_TIP,
        diagram: Illustration::Folders,
        keys: &[NewFolder],
        action: Some((copy::FOLDERS_ACTION, NewFolder)),
    },
    GuideEntry {
        section: CookbookSection::Layers,
        title: copy::CLIPPING_TITLE,
        summary: copy::CLIPPING_SUMMARY,
        tip: copy::CLIPPING_TIP,
        diagram: Illustration::Clipping,
        keys: &[ClipLayer],
        action: Some((copy::CLIPPING_ACTION, ClipLayer)),
    },
    GuideEntry {
        section: CookbookSection::Layers,
        title: copy::ALPHA_LOCK_TITLE,
        summary: copy::ALPHA_LOCK_SUMMARY,
        tip: copy::ALPHA_LOCK_TIP,
        diagram: Illustration::AlphaLock,
        keys: &[AlphaLock, CycleBlend],
        action: Some((copy::ALPHA_LOCK_ACTION, AlphaLock)),
    },
    GuideEntry {
        section: CookbookSection::Layers,
        title: copy::VALUE_EXPORT_TITLE,
        summary: copy::VALUE_EXPORT_SUMMARY,
        tip: copy::VALUE_EXPORT_TIP,
        diagram: Illustration::ValueExport,
        keys: &[ValueCheck, Export],
        action: Some((copy::VALUE_EXPORT_ACTION, Export)),
    },
    // Workflow & Keys
    GuideEntry {
        section: CookbookSection::Workflow,
        title: copy::QUICK_MENU_TITLE,
        summary: copy::QUICK_MENU_SUMMARY,
        tip: copy::QUICK_MENU_TIP,
        diagram: Illustration::QuickMenu,
        keys: &[QuickActions],
        action: Some((copy::QUICK_MENU_ACTION, QuickActions)),
    },
    GuideEntry {
        section: CookbookSection::Workflow,
        title: copy::HOLD_NAV_TITLE,
        summary: copy::HOLD_NAV_SUMMARY,
        tip: copy::HOLD_NAV_TIP,
        diagram: Illustration::HoldNav,
        keys: &[HoldPan, HoldZoom, HoldRotate, HoldPick],
        action: None,
    },
    GuideEntry {
        section: CookbookSection::Workflow,
        title: copy::STROKE_SPEED_TITLE,
        summary: copy::STROKE_SPEED_SUMMARY,
        tip: copy::STROKE_SPEED_TIP,
        diagram: Illustration::StrokeSpeed,
        keys: &[Smaller, Larger, Stabilize, Mirror],
        action: Some((copy::STROKE_SPEED_ACTION, Mirror)),
    },
    GuideEntry {
        section: CookbookSection::Workflow,
        title: copy::MACROS_TITLE,
        summary: copy::MACROS_SUMMARY,
        tip: copy::MACROS_TIP,
        diagram: Illustration::Macros,
        keys: &[QuickKeys, Focus, Layouts, Brush],
        action: Some((copy::MACROS_ACTION, QuickKeys)),
    },
];

pub(super) struct BrushDoc {
    pub tip: &'static str,
    pub use_cases: &'static str,
    pub difference: &'static str,
    pub compare: &'static [&'static str],
}

/// Practical painting notes, use cases, differences vs sibling brushes, and
/// quick-jump comparison links for each curated starter brush.
pub(super) fn brush_doc(name: &str) -> BrushDoc {
    match name {
        "Pencil" => BrushDoc {
            tip: tips::PENCIL,
            use_cases: uses::PENCIL,
            difference: diff::PENCIL,
            compare: &["Soft lead", "Charcoal", "Smooth liner"],
        },
        "Round" => BrushDoc {
            tip: tips::ROUND,
            use_cases: uses::ROUND,
            difference: diff::ROUND,
            compare: &["Cel shadow", "Opaque paint", "Gouache flat"],
        },
        "Soft lead" => BrushDoc {
            tip: tips::SOFT_LEAD,
            use_cases: uses::SOFT_LEAD,
            difference: diff::SOFT_LEAD,
            compare: &["Pencil", "Charcoal", "Pastel"],
        },
        "G-Pen" => BrushDoc {
            tip: tips::G_PEN,
            use_cases: uses::G_PEN,
            difference: diff::G_PEN,
            compare: &["Maru Pen", "Smooth liner", "Fine liner", "Brush pen"],
        },
        "Maru Pen" => BrushDoc {
            tip: tips::MARU_PEN,
            use_cases: uses::MARU_PEN,
            difference: diff::MARU_PEN,
            compare: &["G-Pen", "Fine liner", "Lash flick"],
        },
        "Smooth liner" => BrushDoc {
            tip: tips::SMOOTH_LINER,
            use_cases: uses::SMOOTH_LINER,
            difference: diff::SMOOTH_LINER,
            compare: &["G-Pen", "Fine liner", "Brush pen"],
        },
        "Fine liner" => BrushDoc {
            tip: tips::FINE_LINER,
            use_cases: uses::FINE_LINER,
            difference: diff::FINE_LINER,
            compare: &["G-Pen", "Maru Pen", "Smooth liner"],
        },
        "Brush pen" => BrushDoc {
            tip: tips::BRUSH_PEN,
            use_cases: uses::BRUSH_PEN,
            difference: diff::BRUSH_PEN,
            compare: &["G-Pen", "Lash flick", "Dry brush"],
        },
        "Lash flick" => BrushDoc {
            tip: tips::LASH_FLICK,
            use_cases: uses::LASH_FLICK,
            difference: diff::LASH_FLICK,
            compare: &["Maru Pen", "G-Pen", "Cut light"],
        },
        "Water blend" => BrushDoc {
            tip: tips::WATER_BLEND,
            use_cases: uses::WATER_BLEND,
            difference: diff::WATER_BLEND,
            compare: &["Wet watercolor", "Watercolor edge", "Soft blender"],
        },
        "Wet watercolor" => BrushDoc {
            tip: tips::WET_WATERCOLOR,
            use_cases: uses::WET_WATERCOLOR,
            difference: diff::WET_WATERCOLOR,
            compare: &["Water blend", "Watercolor edge", "Soft airbrush"],
        },
        "Watercolor edge" => BrushDoc {
            tip: tips::WATERCOLOR_EDGE,
            use_cases: uses::WATERCOLOR_EDGE,
            difference: diff::WATERCOLOR_EDGE,
            compare: &["Wet watercolor", "Water blend", "Round"],
        },
        "Shade ribbon" => BrushDoc {
            tip: tips::SHADE_RIBBON,
            use_cases: uses::SHADE_RIBBON,
            difference: diff::SHADE_RIBBON,
            compare: &["Outlined lock", "Hair lock", "Fold wedge"],
        },
        "Opaque paint" => BrushDoc {
            tip: tips::OPAQUE_PAINT,
            use_cases: uses::OPAQUE_PAINT,
            difference: diff::OPAQUE_PAINT,
            compare: &["Oil impasto", "Gouache flat", "Round"],
        },
        "Oil impasto" => BrushDoc {
            tip: tips::OIL_IMPASTO,
            use_cases: uses::OIL_IMPASTO,
            difference: diff::OIL_IMPASTO,
            compare: &["Opaque paint", "Gouache flat", "Dry brush"],
        },
        "Gouache flat" => BrushDoc {
            tip: tips::GOUACHE_FLAT,
            use_cases: uses::GOUACHE_FLAT,
            difference: diff::GOUACHE_FLAT,
            compare: &["Opaque paint", "Oil impasto", "Fold wedge"],
        },
        "Soft blender" => BrushDoc {
            tip: tips::SOFT_BLENDER,
            use_cases: uses::SOFT_BLENDER,
            difference: diff::SOFT_BLENDER,
            compare: &["Water blend", "Soft airbrush"],
        },
        "Soft airbrush" => BrushDoc {
            tip: tips::SOFT_AIRBRUSH,
            use_cases: uses::SOFT_AIRBRUSH,
            difference: diff::SOFT_AIRBRUSH,
            compare: &["Cel shadow", "Fold wedge", "Wet watercolor"],
        },
        "Cel shadow" => BrushDoc {
            tip: tips::CEL_SHADOW,
            use_cases: uses::CEL_SHADOW,
            difference: diff::CEL_SHADOW,
            compare: &["Round", "Soft airbrush", "Fold wedge"],
        },
        "Cut light" => BrushDoc {
            tip: tips::CUT_LIGHT,
            use_cases: uses::CUT_LIGHT,
            difference: diff::CUT_LIGHT,
            compare: &["Broken shine", "Lash flick", "Cel shadow"],
        },
        "Fold wedge" => BrushDoc {
            tip: tips::FOLD_WEDGE,
            use_cases: uses::FOLD_WEDGE,
            difference: diff::FOLD_WEDGE,
            compare: &["Soft airbrush", "Cel shadow", "Gouache flat"],
        },
        "Charcoal" => BrushDoc {
            tip: tips::CHARCOAL,
            use_cases: uses::CHARCOAL,
            difference: diff::CHARCOAL,
            compare: &["Soft lead", "Pastel", "Dry brush"],
        },
        "Pastel" => BrushDoc {
            tip: tips::PASTEL,
            use_cases: uses::PASTEL,
            difference: diff::PASTEL,
            compare: &["Charcoal", "Dry brush", "Soft lead"],
        },
        "Dry brush" => BrushDoc {
            tip: tips::DRY_BRUSH,
            use_cases: uses::DRY_BRUSH,
            difference: diff::DRY_BRUSH,
            compare: &["Charcoal", "Pastel", "Oil impasto"],
        },
        "Hair lock" => BrushDoc {
            tip: tips::HAIR_LOCK,
            use_cases: uses::HAIR_LOCK,
            difference: diff::HAIR_LOCK,
            compare: &["Outlined lock", "Hair strands", "Silk threads"],
        },
        "Outlined lock" => BrushDoc {
            tip: tips::OUTLINED_LOCK,
            use_cases: uses::OUTLINED_LOCK,
            difference: diff::OUTLINED_LOCK,
            compare: &["Hair lock", "Shade ribbon", "Hair strands"],
        },
        "Hair strands" => BrushDoc {
            tip: tips::HAIR_STRANDS,
            use_cases: uses::HAIR_STRANDS,
            difference: diff::HAIR_STRANDS,
            compare: &["Hair lock", "Silk threads", "Outlined lock"],
        },
        "Silk threads" => BrushDoc {
            tip: tips::SILK_THREADS,
            use_cases: uses::SILK_THREADS,
            difference: diff::SILK_THREADS,
            compare: &["Hair strands", "Hair lock", "Broken shine"],
        },
        "Broken shine" => BrushDoc {
            tip: tips::BROKEN_SHINE,
            use_cases: uses::BROKEN_SHINE,
            difference: diff::BROKEN_SHINE,
            compare: &["Cut light", "Silk threads", "Hair lock"],
        },
        _ => BrushDoc {
            tip: tips::CUSTOM,
            use_cases: uses::CUSTOM,
            difference: diff::CUSTOM,
            compare: &[],
        },
    }
}
