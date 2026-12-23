//! Small, built-in single-stroke glyphs. Coordinates use a 24 px view box.
use xilem::{
    Color, WidgetView,
    core::memoize,
    kurbo::{Affine, BezPath, Cap, Join, Stroke},
    masonry::{imaging::Painter, layout::AsUnit},
    style::Style,
    view::{button, canvas, sized_box},
};

use super::{App, FG, accent, panel_bg, selected_bg};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Icon {
    Settings,
    Brush,
    Pressure,
    Eraser,
    Picker,
    Hand,
    Rotate,
    Select,
    Lasso,
    Object,
    Line,
    Fill,
    Copy,
    Grid,
    Fit,
    Panel,
    PanelLeft,
    Focus,
    Visible,
    Hidden,
    Up,
    Down,
    ChevronLeft,
    ChevronRight,
    ChevronDown,
    Lock,
    Unlock,
    Grip,
    Flag,
    Clip,
    Value,
    Finish,
    Liquify,
    Add,
    Bin,
    Folder,
    MoveProject,
    Layers,
    Swap,
    Edit,
    Side,
    SideRight,
    Star,
    StarFilled,
    Alpha,
    Clear,
    Undo,
    Redo,
    History,
    Save,
    Reference,
    Keyboard,
    Book,
    Palette,
    Pause,
    Play,
}

impl Icon {
    fn path(self) -> &'static str {
        match self {
            Self::Book => {
                "M3 5.5 Q7.5 4 12 6.5 Q16.5 4 21 5.5 V18.5 Q16.5 17 12 19.5 Q7.5 17 3 18.5 Z M12 6.5 V19.5"
            }
            Self::Palette => {
                "M4 6 H20 Q21 6 21 7 V17 Q21 18 20 18 H4 Q3 18 3 17 V7 Q3 6 4 6 Z M8 10 h0.1 M12 10 h0.1 M16 10 h0.1 M8 14 h0.1 M12 14 h0.1 M16 14 h0.1"
            }
            Self::Flag => "M5 21 V4 Q8 2 12 4 T20 4 V15 Q16 17 12 15 T5 15",
            Self::Finish => "M12 3 L14.2 9.8 L21 12 L14.2 14.2 L12 21 L9.8 14.2 L3 12 L9.8 9.8 Z",
            // Flowing warp waves representing Liquify distortion.
            Self::Liquify => {
                "M3 7 C7 3 11 11 15 7 C18 4 20 6 21 7 M3 12 C7 8 11 16 15 12 C18 9 20 11 21 12 M3 17 C7 13 11 21 15 17 C18 14 20 16 21 17"
            }
            // A base layer line with an arrow clipping down onto it.
            Self::Clip => "M4 19 H20 M8 4 V13 H16 M13 10 L16 13 L13 16",
            // Half-shaded circle representing luminance / grayscale inspection.
            Self::Value => {
                "M12 3 A9 9 0 1 0 12 21 A9 9 0 1 0 12 3 M12 3 V21 M12 7 L16 11 M12 12 L18 18"
            }
            Self::Settings => {
                "M3 6 H8 M12 6 H21 M3 12 H14 M18 12 H21 M3 18 H6 M10 18 H21 M8 4 H12 V8 H8 Z M14 10 H18 V14 H14 Z M6 16 H10 V20 H6 Z"
            }
            Self::Pressure => {
                "M3 18 H7 L19 6 L15 2 L3 14 Z M12 5 L16 9 M3 21 H15 Q20 21 21 15 M18 16 L21 13 L23 16"
            }
            Self::Brush => {
                "M9 13 L18 3 Q21 1 21 5 L12 16 Z M9 13 Q5 12 5 17 Q5 20 2 20 Q10 23 12 16"
            }
            Self::Eraser => {
                "M3 14 L14 3 Q15 2 16 3 L21 8 Q22 9 21 10 L11 20 H8 L3 15 Z M7 10 L15 17 M10 20 H22"
            }
            Self::Picker => {
                "M4 17 L13 8 M7 20 L16 11 M4 17 L3 21 L7 20 M10 6 L18 14 M13 8 L18 3 Q22 2 21 6 L16 11"
            }
            Self::Hand => {
                "M8 12 V5 Q10 2 11 5 V11 V3 Q13 1 14 3 V11 V5 Q16 3 17 5 V12 V8 Q20 6 20 9 V15 Q20 21 14 21 H12 Q9 21 7 18 L3 12 Q3 9 6 11 L8 14 Z"
            }
            Self::Rotate => "M5 9 A8 8 0 1 1 5 16 M5 3 V9 H11",
            Self::Object => "M4 3 L19 12 L12 13 L16 20 L13 22 L9 15 L5 20 Z",
            Self::Lasso => {
                "M6 17 C-3 10 7 2 14 4 C25 6 22 19 9 18 M8 16 C4 13 1 19 6 20 C10 21 12 15 8 16 L17 22"
            }
            Self::Select => {
                "M3 8 V4 H7 M10 4 H14 M17 4 H21 V8 M3 11 V13 M21 11 V13 M3 16 V20 H7 M10 20 H14 M17 20 H21 V16"
            }
            Self::Line => "M5 19 L19 5 M3 17 H7 V21 H3 Z M17 3 H21 V7 H17 Z",
            Self::Fill => {
                "M3 12 L11 4 L19 12 L11 20 Z M3 12 H19 M6 2 L12 8 M20 16 Q16 21 20 21 Q24 21 20 16"
            }
            Self::Copy => "M8 8 H20 V21 H8 Z M5 17 H3 V3 H16 V5",
            Self::Grid => {
                "M3 3 H10 V10 H3 Z M14 3 H21 V10 H14 Z M3 14 H10 V21 H3 Z M14 14 H21 V21 H14 Z"
            }
            Self::Fit => "M3 8 V4 H7 M17 4 H21 V8 M3 16 V20 H7 M17 20 H21 V16 M7 9 H17 V15 H7 Z",
            Self::Panel => {
                "M5 4 H19 Q21 4 21 6 V18 Q21 20 19 20 H5 Q3 20 3 18 V6 Q3 4 5 4 Z M15 4 V20"
            }
            Self::PanelLeft => {
                "M5 4 H19 Q21 4 21 6 V18 Q21 20 19 20 H5 Q3 20 3 18 V6 Q3 4 5 4 Z M9 4 V20"
            }
            Self::Focus => "M4 9 V4 H9 M15 4 H20 V9 M4 15 V20 H9 M15 20 H20 V15",
            Self::Visible => {
                "M2 12 Q12 -2 22 12 Q12 26 2 12 Z M9 12 C9 8 15 8 15 12 C15 16 9 16 9 12"
            }
            Self::Hidden => "M3 3 L21 21 M3 12 Q12 25 20 14 M6 9 L3 12 M10 6 Q17 5 22 12",
            Self::Up => "M12 20 V4 M5 11 L12 4 L19 11",
            Self::Down => "M12 4 V20 M5 13 L12 20 L19 13",
            Self::ChevronLeft => "M15 5 L9 12 L15 19",
            Self::ChevronDown => "M5 9 L12 16 L19 9",
            Self::Lock => "M5 10 H19 V21 H5 Z M8 10 V7 A4 4 0 0 1 16 7 V10 M12 15 V17",
            Self::Unlock => "M5 10 H19 V21 H5 Z M8 10 V7 A4 4 0 0 1 16 7 M12 15 V17",
            Self::Grip => "M9 5 V6 M15 5 V6 M9 11 V12 M15 11 V12 M9 17 V18 M15 17 V18",
            Self::ChevronRight => "M9 5 L15 12 L9 19",
            Self::Layers => "M2 8 L12 3 L22 8 L12 13 Z M2 12 L12 17 L22 12 M2 16 L12 21 L22 16",
            Self::Folder => {
                "M3 18 V5 Q3 4 4 4 H9 L12 7 H20 Q21 7 21 8 V18 Q21 20 19 20 H5 Q3 20 3 18 Z"
            }
            Self::MoveProject => {
                "M3 18 V5 Q3 4 4 4 H9 L12 7 H20 Q21 7 21 8 V18 Q21 20 19 20 H5 Q3 20 3 18 Z M8 13 H16 M13 10 L16 13 L13 16"
            }
            Self::Bin => "M3 6 H21 M9 6 V3 H15 V6 M6 6 L7 21 H17 L18 6 M10 10 V17 M14 10 V17",
            Self::Swap => "M4 8 H20 L16 4 M20 16 H4 L8 20",
            Self::Edit => "M4 16 L17 3 L21 7 L8 20 L3 21 Z M14 6 L18 10",
            Self::Side => "M3 4 H21 V20 H3 Z M9 4 V20 M17 9 L14 12 L17 15",
            Self::SideRight => "M3 4 H21 V20 H3 Z M15 4 V20 M7 9 L10 12 L7 15",
            Self::Star | Self::StarFilled => {
                "M12 3.2 L14.6 8.5 L20.4 9.3 L16.2 13.4 L17.2 19.2 L12 16.5 L6.8 19.2 L7.8 13.4 L3.6 9.3 L9.4 8.5 Z"
            }
            Self::Alpha => {
                "M4 4 H20 V20 H4 Z M4 12 H20 M12 4 V20 M5 8 L8 5 M5 11 L11 5 M13 16 L16 13 M13 19 L19 13 M16 19 L19 16"
            }
            Self::Clear => {
                "M3 3 H8 M16 3 H21 M21 6 V11 M21 15 V20 H16 M3 6 V11 M3 15 V20 H8 M9 8 L15 15 M15 8 L9 15"
            }
            Self::History => "M3 11 A9 9 0 1 1 5 18 M3 5 V11 H9 M12 7 V12 L15 14",
            Self::Save => {
                "M4 3 H16 L21 8 V20 Q21 21 20 21 H4 Q3 21 3 20 V4 Z M8 3 V9 H15 V3 M7 21 V14 H17 V21"
            }
            Self::Reference => {
                "M5 4 H19 Q21 4 21 6 V18 Q21 20 19 20 H5 Q3 20 3 18 V6 Q3 4 5 4 M3 17 L9 11 L13 15 L16 12 L21 17 M15 8 H16"
            }
            Self::Keyboard => {
                "M4 5 H20 Q22 5 22 7 V17 Q22 19 20 19 H4 Q2 19 2 17 V7 Q2 5 4 5 M6 9 h0.1 M10 9 h0.1 M14 9 h0.1 M18 9 h0.1 M6 12 h0.1 M10 12 h0.1 M14 12 h0.1 M18 12 h0.1 M9 15 H15"
            }
            Self::Undo => "M9 5 L4 10 L9 15 M4 10 H15 C22 10 22 19 15 19 H10",
            Self::Redo => "M15 5 L20 10 L15 15 M20 10 H9 C2 10 2 19 9 19 H14",
            Self::Add => "M4 12 H20 M12 4 V20",
            Self::Pause => "M8 5 V19 M16 5 V19",
            Self::Play => "M7 5 L19 12 L7 19 Z",
        }
    }
}

pub(super) fn icon(
    glyph: Icon,
    name: &'static str,
    on: bool,
    click: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    icon_button(glyph, name, on, 27., click)
}

pub(super) fn icon_button(
    glyph: Icon,
    name: &'static str,
    on: bool,
    side: f64,
    click: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    const GLYPH: f64 = 17.;
    button(sized_box(symbol(glyph, name, on)).dims(GLYPH.px()), click)
        .background_color(if on { selected_bg() } else { panel_bg() })
        .dims(side.px())
        .padding(((side - GLYPH) / 2.).px())
        .corner_radius(6.px())
        .border_width(0.px())
}

pub(super) fn symbol(glyph: Icon, name: &'static str, on: bool) -> impl WidgetView<App> {
    tinted(glyph, name, if on { accent() } else { FG })
}

pub(super) fn tinted(glyph: Icon, name: &'static str, color: Color) -> impl WidgetView<App> {
    memoize((glyph, name, color), |&(glyph, name, color)| {
        let path = BezPath::from_svg(glyph.path()).expect("valid built-in icon");
        canvas(move |_: &mut App, _, scene, size| {
            let stroke = Stroke::new(1.8)
                .with_caps(Cap::Round)
                .with_join(Join::Round);
            let scale = Affine::scale(size.width.min(size.height) / 24.);
            let mut painter = Painter::new(scene);
            if glyph == Icon::StarFilled {
                painter.fill(&path, color).transform(scale).draw();
            }
            painter
                .stroke(&path, &stroke, color)
                .transform(scale)
                .draw();
        })
        .alt_text(name)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyphs_have_valid_paths() {
        use Icon::*;
        for glyph in [
            Brush,
            Pressure,
            Eraser,
            Picker,
            Hand,
            Rotate,
            Object,
            Lasso,
            Select,
            Line,
            Fill,
            Copy,
            Grid,
            Fit,
            Panel,
            PanelLeft,
            Focus,
            Visible,
            Hidden,
            Layers,
            Up,
            Down,
            Add,
            Bin,
            Folder,
            MoveProject,
            Swap,
            Edit,
            Side,
            SideRight,
            Star,
            StarFilled,
            Clear,
            Alpha,
            Undo,
            Redo,
            History,
            Save,
            Reference,
            Keyboard,
            Book,
            Palette,
            ChevronLeft,
            ChevronRight,
            ChevronDown,
            Lock,
            Unlock,
            Grip,
            Flag,
            Clip,
            Value,
            Finish,
            Liquify,
            Pause,
            Play,
        ] {
            assert!(BezPath::from_svg(glyph.path()).is_ok())
        }
    }
}
