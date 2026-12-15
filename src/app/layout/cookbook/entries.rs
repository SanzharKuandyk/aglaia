//! Declarative Cookbook entries for tools, layers, workflows and per-brush tips.
//! Hotkeys are stored as `Command` values so displayed keycaps track user rebindings.

use crate::config::Command::{
    self, AlphaLock, Brush, ClipLayer, CycleBlend, Export, Fill, FillSource, Finish, Focus,
    HoldPan, HoldPick, HoldRotate, HoldZoom, Larger, Lasso, Layouts, Line, Liquify, MarkReference,
    Mirror, NewFolder, Object, PasteLayer, QuickActions, QuickKeys, Select, Smaller, Stabilize,
    ToggleReference, Transform, ValueCheck, VectorLayer,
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
        title: "Smart Fill & Reference Layers",
        summary: "Flat-color beneath imperfect lineart without leaking or leaving white halos.",
        tip: "Flag ink layers with the Reference flag, switch Fill to Enclose, and set Gap 2 px + Expand 1 px.",
        diagram: Illustration::SmartFill,
        keys: &[Fill, FillSource, MarkReference],
        action: Some(("Use Fill", Fill)),
    },
    GuideEntry {
        section: CookbookSection::Tools,
        title: "Selection & Free Transform",
        summary: "Isolate any area with Box or Lasso, then move, stretch, rotate or mirror live.",
        tip: "Drag inside a selection to lift immediately. Use H / V to flip, Arrows to nudge (+Shift 10 px), A to apply.",
        diagram: Illustration::Transform,
        keys: &[Lasso, Select, Transform],
        action: Some(("Use Lasso", Lasso)),
    },
    GuideEntry {
        section: CookbookSection::Tools,
        title: "Multi-Layer Liquify",
        summary: "Push, pinch, expand, twirl or reconstruct proportions across one layer, a clipped stack or all visible layers.",
        tip: "Press 1–5 to switch warp mode, L to cycle Active / Clipped / Visible scope, and A to commit in one undo step.",
        diagram: Illustration::Liquify,
        keys: &[Liquify, Smaller, Larger],
        action: Some(("Open Liquify", Liquify)),
    },
    GuideEntry {
        section: CookbookSection::Tools,
        title: "Finish & Color Grading",
        summary: "Non-destructive live preview for Hue/Sat, Tone Curve, Gaussian Blur and Gradient Maps.",
        tip: "Press 1–4 inside Finish to switch tabs. Try Gradient Map to unify shadow & highlight harmony in seconds.",
        diagram: Illustration::Finish,
        keys: &[Finish],
        action: Some(("Open Finish", Finish)),
    },
    GuideEntry {
        section: CookbookSection::Tools,
        title: "Shapes & Vector Ink",
        summary: "Draw crisp straight lines, rectangles, ovals or editable vector strokes that stay sharp at any zoom.",
        tip: "On a Vector layer, switch to Object to move or restyle paths with your active brush size and color.",
        diagram: Illustration::VectorInk,
        keys: &[Line, VectorLayer, Object],
        action: Some(("New Vector", VectorLayer)),
    },
    GuideEntry {
        section: CookbookSection::Tools,
        title: "Placed Images & Reference",
        summary: "Paste images as scalable layers or pin a floating reference card beside your artwork.",
        tip: "References never export into PNG/PSD and can be color-picked directly without leaving the canvas.",
        diagram: Illustration::Reference,
        keys: &[PasteLayer, ToggleReference],
        action: Some(("Reference", ToggleReference)),
    },
    // Layers & Export
    GuideEntry {
        section: CookbookSection::Layers,
        title: "Layer Folders",
        summary: "Group related layers (Head, Hair, Outfit, Lighting) with one shared visibility switch and collapse chevron.",
        tip: "Adding a layer while a folder is selected places it inside. Deleting a folder safely promotes its children.",
        diagram: Illustration::Folders,
        keys: &[NewFolder],
        action: Some(("New Folder", NewFolder)),
    },
    GuideEntry {
        section: CookbookSection::Layers,
        title: "Clipping Groups",
        summary: "Paint shadows, rim lights and textures strictly inside the silhouette of the base layer below.",
        tip: "Stack multiple clipped layers (Multiply shadow + Add glow) above one flat base; Liquify Clipped warps them together.",
        diagram: Illustration::Clipping,
        keys: &[ClipLayer],
        action: Some(("Toggle Clip", ClipLayer)),
    },
    GuideEntry {
        section: CookbookSection::Layers,
        title: "Alpha Lock & Live Blends",
        summary: "Lock transparent pixels to recolor lineart or flats safely, and hover any blend mode to preview live.",
        tip: "Pair Alpha Lock with Soft Airbrush or Fold Wedge to tint lineart warmly near skin and light sources.",
        diagram: Illustration::AlphaLock,
        keys: &[AlphaLock, CycleBlend],
        action: Some(("Alpha Lock", AlphaLock)),
    },
    GuideEntry {
        section: CookbookSection::Layers,
        title: "Value Check & Layered PSD",
        summary: "Inspect grayscale luminance at any time without altering colors, then export flattened PNG or layered PSD.",
        tip: "PSD export preserves folders, clipping masks, all 15 blend modes, opacity, visibility and alpha lock.",
        diagram: Illustration::ValueExport,
        keys: &[ValueCheck, Export],
        action: Some(("Export…", Export)),
    },
    // Workflow & Keys
    GuideEntry {
        section: CookbookSection::Workflow,
        title: "Quick Actions at Cursor",
        summary: "Pop a compact translucent menu right beside your pen with frequent toggles and your 7 quick swatches.",
        tip: "Tap once to flip view, toggle Alpha Lock, Value Check, Liquify or pick a swatch without looking away.",
        diagram: Illustration::QuickMenu,
        keys: &[QuickActions],
        action: Some(("Open Quick", QuickActions)),
    },
    GuideEntry {
        section: CookbookSection::Workflow,
        title: "Hold-to-Navigate & Sample",
        summary: "Hold a key to pan, drag-zoom, rotate or sample color, then release to snap straight back to your brush.",
        tip: "While holding Space to pan, tap Ctrl to upgrade smoothly into drag-zoom anchored under your pointer.",
        diagram: Illustration::HoldNav,
        keys: &[HoldPan, HoldZoom, HoldRotate, HoldPick],
        action: None,
    },
    GuideEntry {
        section: CookbookSection::Workflow,
        title: "Size, Smoothing & Mirror Check",
        summary: "Keep hand speed high by stepping brush size, cycling stabilization and flipping the canvas constantly.",
        tip: "Flip view frequently to catch symmetry drift early — it mirrors the camera only and never edits artwork.",
        diagram: Illustration::StrokeSpeed,
        keys: &[Smaller, Larger, Stabilize, Mirror],
        action: Some(("Flip View", Mirror)),
    },
    GuideEntry {
        section: CookbookSection::Workflow,
        title: "Quick Keys, Macros & Layouts",
        summary: "Rebind any command, chain multi-step macros, customize dock layouts or toggle distraction-free Focus mode.",
        tip: "Build a macro for repeat steps like 'New Multiply layer + Clip to below' and bind it to one chord.",
        diagram: Illustration::Macros,
        keys: &[QuickKeys, Focus, Layouts, Brush],
        action: Some(("Quick Keys", QuickKeys)),
    },
];

/// Practical painting tip tailored to each curated starter brush.
pub(super) fn brush_tip(name: &str) -> &'static str {
    match name {
        "Pencil" => "Tilt the pen to widen into soft graphite side-shading.",
        "Round" => "Reliable workhorse for crisp flats, clean masking and blocking silhouettes.",
        "Soft lead" => "Low pressure skims paper tooth; press firmly for rich 6B core darks.",
        "G-Pen" => "Quick flicks taper naturally at the end; pair with Smoothing 35–65%.",
        "Maru Pen" => "Use zoomed in for crisp eyelashes, eyes and micro-folds.",
        "Smooth liner" => "Light pressure softens opacity slightly for organic anime line weight.",
        "Fine liner" => "Minimal size pressure keeps architectural and mechanical lines uniform.",
        "Brush pen" => "Press into curves for dramatic calligraphic swells, lift fast to taper.",
        "Lash flick" => "Draws a single curve tapered to sharp points at both ends.",
        "Water blend" => "Press firmly to lay fresh color; skim lightly to melt edges together.",
        "Wet watercolor" => {
            "Includes a 45% pigment border by default; layer glazes with light pressure."
        }
        "Watercolor edge" => {
            "Keep overlapping strokes continuous — darkened rim forms along the outer edge."
        }
        "Shade ribbon" => {
            "Grades from primary to secondary swatch across width; press X to flip sides."
        }
        "Opaque paint" => {
            "Multi-bristle stroke blends subtly while keeping crisp painterly planes."
        }
        "Oil impasto" => {
            "Heavy wet pickup + warm/cool jitter builds lively, traditional brushwork."
        }
        "Gouache flat" => {
            "Follows stroke direction like a chisel — great for armor planes and folds."
        }
        "Soft blender" => {
            "Pure smudge with zero ink deposit; softens transitions without muddying hues."
        }
        "Soft airbrush" => {
            "Use large sizes with low opacity for blush, ambient bounce light and glow."
        }
        "Cel shadow" => {
            "Translucent hard round — paint one clean anime shadow pass without double-stacking."
        }
        "Cut light" => "Flick sharply along silhouettes on an Add or Screen layer for rim light.",
        "Fold wedge" => "Drag left-to-right for a crisp crease on top and a creamy fade below.",
        "Charcoal" => {
            "Drag quickly for broken dry-tooth texture across silhouettes and backgrounds."
        }
        "Pastel" => "Scattered grain adds tactile tooth to fabrics, foliage and skies.",
        "Dry brush" => {
            "Fast strokes break bristles apart organically for worn metal and hair grit."
        }
        "Hair lock" => "Sweeps a primary clump with fine companion strands tapered at both ends.",
        "Outlined lock" => {
            "Primary inks both outer edges, secondary fills center; press X to swap."
        }
        "Hair strands" => "Follow hair flow curves to lay parallel highlights and shadow grooves.",
        "Silk threads" => "Fine dual-tapered strands for glossy anime hair texture and flyaways.",
        "Broken shine" => {
            "Sweep across hair crown on a clipped Add (Glow) layer for anime hair rings."
        }
        _ => "Custom Brush Studio preset — open Studio to tweak dynamics or Edge pool.",
    }
}
