//! Bottom status and camera bar for the canvas workspace.

use xilem::masonry::properties::LineBreaking;

use crate::editor::RecordingState;

use super::super::*;

const FOOTER_LAYER_NAME_CHARS: usize = 15;

pub(in crate::app::layout) fn footer(app: &App) -> impl WidgetView<App> + use<> {
    let s = &app.editor.session;
    let camera = &app.editor.canvas;
    let key = |cmd| app.shortcuts.map.binding(cmd).chord.as_str();
    let notice = feedback(app);
    let message = !notice.is_empty();
    let hint = if message {
        notice
    } else if app.viewport.compact || s.selection.is_some() {
        String::new()
    } else if app.shortcuts.held.is_some() {
        format!("Release to resume {:?}", s.tool)
    } else if s.tool == Tool::Fill {
        format!(
            "{} Change source · Flag layers to use as boundaries",
            key(FillSource)
        )
    } else if s.current_layer().fill_reference {
        "Fill reference · Choose Reference layers in the Fill toolbar".into()
    } else {
        format!(
            "Hold   {} Zoom    {} Rotate    {} Pan    {} Pick",
            key(HoldZoom),
            key(HoldRotate),
            key(HoldPan),
            key(HoldPick)
        )
    };
    let current = s.current_layer();
    let layer = &current.name;
    let kind = if current.image().is_some() {
        "Image"
    } else if current.is_vector() {
        "Vector"
    } else {
        "Raster"
    };
    let footer_selection = s.selection.is_some() && app.viewport.focus_mode;
    flex_row((
        (s.recording_state() == RecordingState::Recording)
            .then(|| label("REC").text_size(11.).color(accent())),
        (s.recording_state() == RecordingState::Full).then(|| {
            label("REC full")
                .text_size(11.)
                .color(Color::from_rgb8(231, 184, 132))
        }),
        label(format!("{:?}", app.editor.tool()))
            .text_size(12.)
            .color(accent()),
        (!app.viewport.narrow).then(|| {
            label(format!(
                " /   {kind}   /   {}",
                layer
                    .chars()
                    .take(FOOTER_LAYER_NAME_CHARS)
                    .collect::<String>()
            ))
            .text_size(12.)
            .color(MUTED)
        }),
        footer_selection.then(|| {
            hinted(
                tab("Transform", false, Transform),
                "Transform selection",
                "Ctrl+T · Move, resize, rotate or flip selected pixels",
            )
        }),
        footer_selection.then(|| tab("Deselect", true, Deselect)),
        (!app.viewport.compact).then(|| FlexSpacer::Fixed(12.px())),
        label(hint)
            .text_size(12.)
            .color(if message { accent() } else { MUTED })
            .line_break_mode(LineBreaking::Clip)
            .flex(1.),
        tab(
            if s.document.frame.infinite {
                "∞ Frame".to_owned()
            } else if app.viewport.narrow {
                "Size".into()
            } else {
                format!("{} × {}", s.document.width, s.document.height)
            },
            false,
            Resize,
        ),
        tab("−", false, ZoomOut),
        label(format!("{:.1}%", camera.viewport.zoom() * 100.))
            .text_size(12.)
            .color(FG),
        tab("+", false, ZoomIn),
        icon(Icon::Fit, "Fit canvas", false, |a| a.dispatch(Fit)),
        tab(
            format!("{:.0}°", camera.angle.to_degrees()),
            false,
            Straighten,
        ),
        hinted(tab("Flip", camera.mirrored, Mirror), "Flip view", {
            let chord = &app.shortcuts.map.binding(Mirror).chord;
            if chord.is_empty() {
                "Mirror canvas horizontally".to_owned()
            } else {
                format!("{chord} · Mirror canvas horizontally")
            }
        }),
    ))
    .gap(4.px())
    .padding(Padding::from_vh(0.px(), 9.px()))
    .background_color(panel_bg())
}
