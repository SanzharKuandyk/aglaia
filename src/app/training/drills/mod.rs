//! Closed-enum registry and dispatch for all procedural training drills.
//! Each drill owns its settings, deterministic generator, reference painter
//! and solution painter while sharing session chrome and memory lifecycle.

use xilem::{
    Color,
    kurbo::Rect,
    masonry::imaging::{PaintSink, Painter},
};

use crate::text::training as copy;

use super::session::{CompareOptions, DrillMode, RefPlacement};

pub(crate) mod boxes;
pub(crate) mod brush_control;
pub(crate) mod contours;
pub(crate) mod ellipses;
pub(crate) mod gesture;
pub(crate) mod head_landmarks;
pub(crate) mod lines;
pub(crate) mod negative_space;
pub(crate) mod shadows;
pub(crate) mod values;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DrillCategory {
    Form,
    Character,
    Light,
    Control,
}

impl DrillCategory {
    pub(crate) const ALL: [Self; 4] = [Self::Form, Self::Character, Self::Light, Self::Control];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Form => copy::CAT_FORM,
            Self::Character => copy::CAT_CHARACTER,
            Self::Light => copy::CAT_LIGHT,
            Self::Control => copy::CAT_CONTROL,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum DrillKind {
    Boxes,
    HeadLandmarks,
    Ellipses,
    Shadows,
    Values,
    Lines,
    Contours,
    NegativeSpace,
    Gesture,
    BrushControl,
}

impl DrillKind {
    pub(crate) const ALL: [Self; 10] = [
        Self::Boxes,
        Self::HeadLandmarks,
        Self::Ellipses,
        Self::Shadows,
        Self::Values,
        Self::Lines,
        Self::Contours,
        Self::NegativeSpace,
        Self::Gesture,
        Self::BrushControl,
    ];

    pub(crate) fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.spec().id == id)
    }

    pub(crate) const fn spec(self) -> DrillSpec {
        match self {
            Self::Boxes => DrillSpec {
                id: "boxes",
                title: copy::DRILL_BOXES_TITLE,
                summary: copy::DRILL_BOXES_SUMMARY,
                category: DrillCategory::Form,
                default_mode: DrillMode::Copy,
                default_placement: RefPlacement::Sidebar,
                default_draw_secs: 0,
                default_sprint: Some(5),
                supports_solve: true,
                supports_flash: true,
            },
            Self::HeadLandmarks => DrillSpec {
                id: "head_landmarks",
                title: copy::DRILL_HEAD_TITLE,
                summary: copy::DRILL_HEAD_SUMMARY,
                category: DrillCategory::Character,
                default_mode: DrillMode::Solve,
                default_placement: RefPlacement::OnCanvas,
                default_draw_secs: 0,
                default_sprint: Some(5),
                supports_solve: true,
                supports_flash: true,
            },
            Self::Ellipses => DrillSpec {
                id: "ellipses",
                title: copy::DRILL_ELLIPSES_TITLE,
                summary: copy::DRILL_ELLIPSES_SUMMARY,
                category: DrillCategory::Form,
                default_mode: DrillMode::Solve,
                default_placement: RefPlacement::OnCanvas,
                default_draw_secs: 0,
                default_sprint: Some(5),
                supports_solve: true,
                supports_flash: true,
            },
            Self::Shadows => DrillSpec {
                id: "shadows",
                title: copy::DRILL_SHADOWS_TITLE,
                summary: copy::DRILL_SHADOWS_SUMMARY,
                category: DrillCategory::Light,
                default_mode: DrillMode::Solve,
                default_placement: RefPlacement::OnCanvas,
                default_draw_secs: 0,
                default_sprint: Some(5),
                supports_solve: true,
                supports_flash: true,
            },
            Self::Values => DrillSpec {
                id: "values",
                title: copy::DRILL_VALUES_TITLE,
                summary: copy::DRILL_VALUES_SUMMARY,
                category: DrillCategory::Light,
                default_mode: DrillMode::Copy,
                default_placement: RefPlacement::Sidebar,
                default_draw_secs: 0,
                default_sprint: Some(5),
                supports_solve: true,
                supports_flash: true,
            },
            Self::Lines => DrillSpec {
                id: "lines",
                title: copy::DRILL_LINES_TITLE,
                summary: copy::DRILL_LINES_SUMMARY,
                category: DrillCategory::Control,
                default_mode: DrillMode::Solve,
                default_placement: RefPlacement::OnCanvas,
                default_draw_secs: 0,
                default_sprint: None,
                supports_solve: true,
                supports_flash: false,
            },
            Self::Contours => DrillSpec {
                id: "contours",
                title: copy::DRILL_CONTOURS_TITLE,
                summary: copy::DRILL_CONTOURS_SUMMARY,
                category: DrillCategory::Character,
                default_mode: DrillMode::Solve,
                default_placement: RefPlacement::OnCanvas,
                default_draw_secs: 0,
                default_sprint: Some(5),
                supports_solve: true,
                supports_flash: true,
            },
            Self::NegativeSpace => DrillSpec {
                id: "negative_space",
                title: copy::DRILL_NEG_TITLE,
                summary: copy::DRILL_NEG_SUMMARY,
                category: DrillCategory::Control,
                default_mode: DrillMode::Copy,
                default_placement: RefPlacement::Sidebar,
                default_draw_secs: 0,
                default_sprint: Some(5),
                supports_solve: false,
                supports_flash: true,
            },
            Self::Gesture => DrillSpec {
                id: "gesture",
                title: copy::DRILL_GESTURE_TITLE,
                summary: copy::DRILL_GESTURE_SUMMARY,
                category: DrillCategory::Character,
                default_mode: DrillMode::Copy,
                default_placement: RefPlacement::Sidebar,
                default_draw_secs: 60,
                default_sprint: Some(5),
                supports_solve: true,
                supports_flash: true,
            },
            Self::BrushControl => DrillSpec {
                id: "brush_control",
                title: copy::DRILL_BRUSH_TITLE,
                summary: copy::DRILL_BRUSH_SUMMARY,
                category: DrillCategory::Control,
                default_mode: DrillMode::Solve,
                default_placement: RefPlacement::OnCanvas,
                default_draw_secs: 0,
                default_sprint: None,
                supports_solve: true,
                supports_flash: false,
            },
        }
    }

    pub(crate) fn paint_thumb<S: PaintSink + ?Sized>(self, p: &mut Painter<'_, S>, ctx: PaintCtx) {
        match self {
            Self::Boxes => boxes::paint_thumb(p, ctx),
            Self::HeadLandmarks => head_landmarks::paint_thumb(p, ctx),
            Self::Ellipses => ellipses::paint_thumb(p, ctx),
            Self::Shadows => shadows::paint_thumb(p, ctx),
            Self::Values => values::paint_thumb(p, ctx),
            Self::Lines => lines::paint_thumb(p, ctx),
            Self::Contours => contours::paint_thumb(p, ctx),
            Self::NegativeSpace => negative_space::paint_thumb(p, ctx),
            Self::Gesture => gesture::paint_thumb(p, ctx),
            Self::BrushControl => brush_control::paint_thumb(p, ctx),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct DrillSpec {
    pub id: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub category: DrillCategory,
    pub default_mode: DrillMode,
    pub default_placement: RefPlacement,
    pub default_draw_secs: u16,
    pub default_sprint: Option<u8>,
    pub supports_solve: bool,
    pub supports_flash: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct DrillColors {
    pub fg: Color,
    pub accent: Color,
    pub surface: Color,
    pub hairline: Color,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct PaintCtx {
    pub rect: Rect,
    pub stroke_width: f64,
    pub colors: DrillColors,
    /// `true` when painting on the white document canvas, `false` on dark UI cards.
    pub on_paper: bool,
}

impl PaintCtx {
    pub(crate) fn ink(self) -> Color {
        if self.on_paper {
            Color::from_rgb8(30, 35, 44)
        } else {
            self.colors.fg
        }
    }

    /// Map Lambertian brightness `[0.0, 1.0]` into readable fill tone for either dark UI cards or white paper.
    pub(crate) fn shade_fill(self, brightness: f64, alpha: f32) -> Color {
        let b = brightness.clamp(0.0, 1.0);
        if self.on_paper {
            let v = (42.0 + b * 175.0) as u8;
            Color::from_rgb8(v, v, (v as u16 + 4).min(255) as u8).with_alpha(alpha * 0.55)
        } else {
            let v = (36.0 + b * 96.0) as u8;
            Color::from_rgb8(
                v,
                (v as u16 + 4).min(255) as u8,
                (v as u16 + 10).min(255) as u8,
            )
            .with_alpha(alpha * 0.9)
        }
    }

    pub(crate) fn shadow_fill(self, alpha: f32) -> Color {
        if self.on_paper {
            Color::from_rgb8(34, 40, 52).with_alpha(alpha * 0.52)
        } else {
            Color::from_rgb8(14, 16, 20).with_alpha(alpha * 0.82)
        }
    }

    /// Deepen light theme accents on white paper so ghost overlays stay crisp and legible.
    pub(crate) fn guide_accent(self, alpha: f32) -> Color {
        if self.on_paper {
            let rgba = self.colors.accent.to_rgba8();
            Color::from_rgb8(
                (u16::from(rgba.r) * 58 / 100) as u8,
                (u16::from(rgba.g) * 62 / 100) as u8,
                (u16::from(rgba.b) * 78 / 100) as u8,
            )
            .with_alpha((alpha * 1.25).clamp(0.15, 0.96))
        } else {
            self.colors.accent.with_alpha(alpha)
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) enum DrillState {
    Boxes {
        settings: boxes::Settings,
        inst: boxes::Instance,
    },
    HeadLandmarks {
        settings: head_landmarks::Settings,
        inst: head_landmarks::Instance,
    },
    Ellipses {
        settings: ellipses::Settings,
        inst: ellipses::Instance,
    },
    Shadows {
        settings: shadows::Settings,
        inst: shadows::Instance,
    },
    Values {
        settings: values::Settings,
        inst: values::Instance,
    },
    Lines {
        settings: lines::Settings,
        inst: lines::Instance,
    },
    Contours {
        settings: contours::Settings,
        inst: contours::Instance,
    },
    NegativeSpace {
        settings: negative_space::Settings,
        inst: negative_space::Instance,
    },
    Gesture {
        settings: gesture::Settings,
        inst: Box<gesture::Instance>,
    },
    BrushControl {
        settings: brush_control::Settings,
        inst: brush_control::Instance,
    },
}

impl DrillState {
    pub(crate) fn new(kind: DrillKind, seed: u64) -> Self {
        match kind {
            DrillKind::Boxes => {
                let settings = boxes::Settings::default();
                Self::Boxes {
                    inst: boxes::generate(seed, settings),
                    settings,
                }
            }
            DrillKind::HeadLandmarks => {
                let settings = head_landmarks::Settings::default();
                Self::HeadLandmarks {
                    inst: head_landmarks::generate(seed, settings),
                    settings,
                }
            }
            DrillKind::Ellipses => {
                let settings = ellipses::Settings::default();
                Self::Ellipses {
                    inst: ellipses::generate(seed, settings),
                    settings,
                }
            }
            DrillKind::Shadows => {
                let settings = shadows::Settings::default();
                Self::Shadows {
                    inst: shadows::generate(seed, settings),
                    settings,
                }
            }
            DrillKind::Values => {
                let settings = values::Settings::default();
                Self::Values {
                    inst: values::generate(seed, settings),
                    settings,
                }
            }
            DrillKind::Lines => {
                let settings = lines::Settings::default();
                Self::Lines {
                    inst: lines::generate(seed, settings),
                    settings,
                }
            }
            DrillKind::Contours => {
                let settings = contours::Settings::default();
                Self::Contours {
                    inst: contours::generate(seed, settings),
                    settings,
                }
            }
            DrillKind::NegativeSpace => {
                let settings = negative_space::Settings::default();
                Self::NegativeSpace {
                    inst: negative_space::generate(seed, settings),
                    settings,
                }
            }
            DrillKind::Gesture => {
                let settings = gesture::Settings::default();
                Self::Gesture {
                    inst: Box::new(gesture::generate(seed, settings)),
                    settings,
                }
            }
            DrillKind::BrushControl => {
                let settings = brush_control::Settings::default();
                Self::BrushControl {
                    inst: brush_control::generate(seed, settings),
                    settings,
                }
            }
        }
    }

    pub(crate) fn kind(&self) -> DrillKind {
        match self {
            Self::Boxes { .. } => DrillKind::Boxes,
            Self::HeadLandmarks { .. } => DrillKind::HeadLandmarks,
            Self::Ellipses { .. } => DrillKind::Ellipses,
            Self::Shadows { .. } => DrillKind::Shadows,
            Self::Values { .. } => DrillKind::Values,
            Self::Lines { .. } => DrillKind::Lines,
            Self::Contours { .. } => DrillKind::Contours,
            Self::NegativeSpace { .. } => DrillKind::NegativeSpace,
            Self::Gesture { .. } => DrillKind::Gesture,
            Self::BrushControl { .. } => DrillKind::BrushControl,
        }
    }

    pub(crate) fn regenerate(&mut self, seed: u64) {
        match self {
            Self::Boxes { settings, inst } => *inst = boxes::generate(seed, *settings),
            Self::HeadLandmarks { settings, inst } => {
                *inst = head_landmarks::generate(seed, *settings)
            }
            Self::Ellipses { settings, inst } => *inst = ellipses::generate(seed, *settings),
            Self::Shadows { settings, inst } => *inst = shadows::generate(seed, *settings),
            Self::Values { settings, inst } => *inst = values::generate(seed, *settings),
            Self::Lines { settings, inst } => *inst = lines::generate(seed, *settings),
            Self::Contours { settings, inst } => *inst = contours::generate(seed, *settings),
            Self::NegativeSpace { settings, inst } => {
                *inst = negative_space::generate(seed, *settings)
            }
            Self::Gesture { settings, inst } => **inst = gesture::generate(seed, *settings),
            Self::BrushControl { settings, inst } => {
                *inst = brush_control::generate(seed, *settings)
            }
        }
    }

    pub(crate) fn palette(&self) -> Option<&'static [[u8; 4]]> {
        match self {
            Self::Values { inst, .. } => Some(values::palette(inst)),
            _ => None,
        }
    }

    pub(crate) fn target_dark_pct(&self) -> Option<u8> {
        match self {
            Self::Values { inst, .. } => Some(inst.target_dark_pct),
            _ => None,
        }
    }

    /// Returns `true` when the drill has active non-solution construction guides
    /// (e.g. horizon line and vanishing points) that should draw subtly on the canvas.
    pub(crate) fn has_canvas_guides(&self) -> bool {
        match self {
            Self::Boxes { settings, .. } => settings.vp_guide != boxes::VpGuide::Off,
            _ => false,
        }
    }

    pub(crate) fn paint_canvas_guides<S: PaintSink + ?Sized>(
        &self,
        p: &mut Painter<'_, S>,
        ctx: PaintCtx,
    ) {
        if let Self::Boxes { settings, inst } = self {
            boxes::paint_canvas_guides(p, ctx, inst, *settings);
        }
    }

    pub(crate) fn paint_reference<S: PaintSink + ?Sized>(
        &self,
        p: &mut Painter<'_, S>,
        ctx: PaintCtx,
        alpha: f32,
    ) {
        match self {
            Self::Boxes { settings, inst } => {
                boxes::paint_reference(p, ctx, inst, *settings, alpha)
            }
            Self::HeadLandmarks { settings, inst } => {
                head_landmarks::paint_reference(p, ctx, inst, *settings, alpha)
            }
            Self::Ellipses { settings, inst } => {
                ellipses::paint_reference(p, ctx, inst, *settings, alpha)
            }
            Self::Shadows { settings, inst } => {
                shadows::paint_reference(p, ctx, inst, *settings, alpha)
            }
            Self::Values { inst, .. } => values::paint_reference(p, ctx, inst, alpha),
            Self::Lines { inst, .. } => lines::paint_reference(p, ctx, inst, alpha),
            Self::Contours { settings, inst } => {
                contours::paint_reference(p, ctx, inst, *settings, alpha)
            }
            Self::NegativeSpace { settings, inst } => {
                negative_space::paint_reference(p, ctx, inst, *settings, alpha)
            }
            Self::Gesture { settings, inst } => {
                gesture::paint_reference(p, ctx, inst, *settings, alpha)
            }
            Self::BrushControl { inst, .. } => brush_control::paint_reference(p, ctx, inst, alpha),
        }
    }

    pub(crate) fn paint_solve_prompt<S: PaintSink + ?Sized>(
        &self,
        p: &mut Painter<'_, S>,
        ctx: PaintCtx,
    ) {
        match self {
            Self::Boxes { inst, .. } => boxes::paint_solve_prompt(p, ctx, inst),
            Self::HeadLandmarks { inst, .. } => head_landmarks::paint_solve_prompt(p, ctx, inst),
            Self::Ellipses { settings, inst } => {
                ellipses::paint_solve_prompt(p, ctx, inst, *settings)
            }
            Self::Shadows { inst, .. } => shadows::paint_solve_prompt(p, ctx, inst),
            Self::Values { inst, .. } => values::paint_solve_prompt(p, ctx, inst),
            Self::Lines { inst, .. } => lines::paint_solve_prompt(p, ctx, inst),
            Self::Contours { inst, .. } => contours::paint_solve_prompt(p, ctx, inst),
            Self::NegativeSpace { settings, inst } => {
                negative_space::paint_reference(p, ctx, inst, *settings, 0.35)
            }
            Self::Gesture { inst, .. } => gesture::paint_solve_prompt(p, ctx, inst),
            Self::BrushControl { inst, .. } => brush_control::paint_solve_prompt(p, ctx, inst),
        }
    }

    pub(crate) fn paint_solution<S: PaintSink + ?Sized>(
        &self,
        p: &mut Painter<'_, S>,
        ctx: PaintCtx,
        opts: CompareOptions,
    ) {
        match self {
            Self::Boxes { settings, inst } => boxes::paint_solution(p, ctx, inst, *settings, opts),
            Self::HeadLandmarks { settings, inst } => {
                head_landmarks::paint_solution(p, ctx, inst, *settings, opts)
            }
            Self::Ellipses { settings, inst } => {
                ellipses::paint_solution(p, ctx, inst, *settings, opts)
            }
            Self::Shadows { settings, inst } => {
                shadows::paint_solution(p, ctx, inst, *settings, opts)
            }
            Self::Values { inst, .. } => values::paint_solution(p, ctx, inst, opts),
            Self::Lines { inst, .. } => lines::paint_solution(p, ctx, inst, opts),
            Self::Contours { settings, inst } => {
                contours::paint_solution(p, ctx, inst, *settings, opts)
            }
            Self::NegativeSpace { settings, inst } => {
                negative_space::paint_solution(p, ctx, inst, *settings, opts)
            }
            Self::Gesture { settings, inst } => {
                gesture::paint_solution(p, ctx, inst, *settings, opts)
            }
            Self::BrushControl { inst, .. } => brush_control::paint_solution(p, ctx, inst, opts),
        }
    }
}
