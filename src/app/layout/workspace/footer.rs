//! Bottom status, context-aware hotkey strip and camera bar for the workspace.

use xilem::masonry::properties::LineBreaking;

use crate::editor::RecordingState;

use super::super::*;

const FOOTER_LAYER_NAME_CHARS: usize = 15;

struct HintItem {
    keys: Vec<String>,
    label: &'static str,
    lit: bool,
    dim: bool,
}

fn short_chord(chord: &str) -> String {
    match chord {
        "Backspace" => "Bksp".into(),
        "Delete" => "Del".into(),
        "Ctrl+Space" => "Ctrl+Spc".into(),
        other => other.to_owned(),
    }
}

fn keycap(text: String, lit: bool) -> impl WidgetView<App> + use<> {
    sized_box(
        label(text)
            .text_size(10.)
            .color(if lit { accent() } else { FG })
            .line_break_mode(LineBreaking::Clip),
    )
    .padding(Padding::from_vh(1.px(), 5.px()))
    .background_color(if lit { selected_bg() } else { raised_bg() })
    .border(
        if lit {
            accent().with_alpha(0.65)
        } else {
            hairline()
        },
        1.px(),
    )
    .corner_radius(4.px())
}

fn hint_chip(item: HintItem) -> impl WidgetView<App> + use<> {
    let caps = item
        .keys
        .into_iter()
        .map(|k| keycap(k, item.lit))
        .collect::<Vec<_>>();
    let text_color = if item.lit {
        FG
    } else if item.dim {
        MUTED.with_alpha(0.45)
    } else {
        MUTED
    };
    flex_row((
        flex_row(caps).gap(2.px()),
        label(item.label)
            .text_size(11.)
            .color(text_color)
            .line_break_mode(LineBreaking::Clip),
    ))
    .gap(4.px())
}

fn push_cmd(items: &mut Vec<HintItem>, app: &App, cmd: Command, caption: &'static str) {
    let chord = short_chord(&app.shortcuts.map.binding(cmd).chord);
    if !chord.is_empty() {
        items.push(HintItem {
            keys: vec![chord],
            label: caption,
            lit: false,
            dim: false,
        });
    }
}

fn push_pair(
    items: &mut Vec<HintItem>,
    app: &App,
    first: Command,
    second: Command,
    caption: &'static str,
) {
    let a = short_chord(&app.shortcuts.map.binding(first).chord);
    let b = short_chord(&app.shortcuts.map.binding(second).chord);
    if !a.is_empty() && !b.is_empty() {
        items.push(HintItem {
            keys: vec![a, b],
            label: caption,
            lit: false,
            dim: false,
        });
    }
}

fn push_fixed(items: &mut Vec<HintItem>, keys: &[&str], caption: &'static str, lit: bool) {
    items.push(HintItem {
        keys: keys.iter().map(|&k| k.to_owned()).collect(),
        label: caption,
        lit,
        dim: false,
    });
}

fn context_hints(app: &App) -> Vec<HintItem> {
    let s = &app.editor.session;
    let mut items = Vec::new();
    let max_items = if app.viewport.roomy { 6 } else { 4 };

    if app.layer_ui.quick_actions_open {
        push_fixed(&mut items, &["Click"], "Run action", true);
        push_fixed(&mut items, &["Esc"], "Dismiss", false);
        return items;
    }

    if app.shortcuts.held.is_some() {
        let (cmd, caption) = match app.editor.tool() {
            Tool::Zoom => (HoldZoom, "Drag to zoom · release to resume"),
            Tool::Rotate => (HoldRotate, "Drag to rotate · release to resume"),
            Tool::Picker => (HoldPick, "Sample canvas · release to resume"),
            _ => (HoldPan, "Drag to pan · release to resume"),
        };
        let chord = short_chord(&app.shortcuts.map.binding(cmd).chord);
        if !chord.is_empty() {
            items.push(HintItem {
                keys: vec![chord],
                label: caption,
                lit: true,
                dim: false,
            });
        }
        return items;
    }

    if s.liquify_draft().is_some() {
        push_fixed(&mut items, &["1–5"], "Mode", false);
        push_fixed(&mut items, &["L"], "Scope", false);
        push_pair(&mut items, app, Smaller, Larger, "Size");
        push_fixed(&mut items, &["R"], "Reset", false);
        push_fixed(&mut items, &["A"], "Apply", false);
        items.truncate(max_items);
        return items;
    }

    if s.floating().is_some() {
        push_fixed(&mut items, &["←↑↓→"], "Nudge", false);
        push_fixed(&mut items, &["Shift"], "10 px", app.shortcuts.shift);
        push_fixed(&mut items, &["H", "V"], "Flip", false);
        push_fixed(&mut items, &["R"], "Reset", false);
        push_fixed(&mut items, &["Enter"], "Apply", false);
        items.truncate(max_items);
        return items;
    }

    if s.finish_draft().is_some() {
        push_fixed(&mut items, &["1–4"], "Mode", false);
        push_fixed(&mut items, &["R"], "Reset", false);
        push_fixed(&mut items, &["A"], "Apply", false);
        push_fixed(&mut items, &["Esc"], "Cancel", false);
        items.truncate(max_items);
        return items;
    }

    if s.selection.is_some() {
        let selecting = matches!(app.editor.tool(), Tool::Select | Tool::Lasso);
        if selecting {
            push_fixed(&mut items, &["T"], "Transform", false);
            push_cmd(&mut items, app, Brush, "Mask");
            push_cmd(&mut items, app, Clear, "Clear");
            push_fixed(&mut items, &["D"], "Deselect", false);
        } else {
            push_cmd(&mut items, app, Transform, "Transform");
            push_cmd(&mut items, app, Clear, "Clear");
            push_cmd(&mut items, app, Deselect, "Deselect");
            push_cmd(&mut items, app, QuickActions, "Quick");
        }
        items.truncate(max_items);
        return items;
    }

    match s.tool {
        Tool::Brush => {
            push_pair(&mut items, app, Smaller, Larger, "Size");
            push_cmd(&mut items, app, Stabilize, "Smooth");
            push_cmd(&mut items, app, Swap, "Swap");
            push_cmd(&mut items, app, HoldPick, "Pick");
            push_cmd(&mut items, app, HoldPan, "Pan");
            push_cmd(&mut items, app, QuickActions, "Quick");
        }
        Tool::Eraser => {
            if !s.current_layer().is_vector() {
                push_pair(&mut items, app, Smaller, Larger, "Size");
            }
            push_cmd(&mut items, app, HoldPan, "Pan");
            push_cmd(&mut items, app, HoldRotate, "Rotate");
            push_cmd(&mut items, app, QuickActions, "Quick");
        }
        Tool::Fill => {
            push_cmd(&mut items, app, FillSource, "Source");
            push_cmd(&mut items, app, HoldPick, "Pick");
            push_cmd(&mut items, app, HoldPan, "Pan");
            push_cmd(&mut items, app, QuickActions, "Quick");
        }
        Tool::Line | Tool::Rectangle | Tool::Ellipse => {
            push_pair(&mut items, app, Smaller, Larger, "Size");
            push_cmd(&mut items, app, HoldPick, "Pick");
            push_cmd(&mut items, app, HoldPan, "Pan");
            push_cmd(&mut items, app, QuickActions, "Quick");
        }
        Tool::Select | Tool::Lasso => {
            push_fixed(&mut items, &["Drag"], "Select", false);
            push_cmd(&mut items, app, SelectOpaque, "Ink");
            push_cmd(&mut items, app, HoldPan, "Pan");
            push_cmd(&mut items, app, QuickActions, "Quick");
        }
        Tool::Object => {
            push_cmd(&mut items, app, Transform, "Transform");
            push_cmd(&mut items, app, PickLayer, "Pick layer");
            push_cmd(&mut items, app, HoldPan, "Pan");
            push_cmd(&mut items, app, QuickActions, "Quick");
        }
        Tool::Hand | Tool::Rotate | Tool::Zoom | Tool::Picker => {
            push_cmd(&mut items, app, HoldPan, "Pan");
            push_cmd(&mut items, app, HoldZoom, "Zoom");
            push_cmd(&mut items, app, HoldRotate, "Rotate");
            push_cmd(&mut items, app, Fit, "Fit");
            push_cmd(&mut items, app, QuickActions, "Quick");
        }
    }
    items.truncate(max_items);
    items
}

fn active_label(app: &App) -> String {
    let s = &app.editor.session;
    if app.layer_ui.quick_actions_open {
        "Quick actions".into()
    } else if s.liquify_draft().is_some() {
        "Liquify".into()
    } else if s.floating().is_some() {
        "Transform".into()
    } else if s.finish_draft().is_some() {
        "Finish".into()
    } else {
        format!("{:?}", app.editor.tool())
    }
}

pub(in crate::app::layout) fn footer(app: &App) -> impl WidgetView<App> + use<> {
    let s = &app.editor.session;
    let camera = &app.editor.canvas;
    let notice = feedback(app);
    let message = !notice.is_empty();
    let current = s.current_layer();
    let layer = &current.name;
    let kind = if current.is_folder() {
        "Folder"
    } else if current.image().is_some() {
        "Image"
    } else if current.is_vector() {
        "Vector"
    } else {
        "Raster"
    };
    let footer_selection = s.selection.is_some() && app.viewport.focus_mode;
    let show_hints = !message && !app.viewport.compact;
    let chips = if show_hints {
        context_hints(app)
            .into_iter()
            .map(hint_chip)
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };

    let center = if message {
        label(notice)
            .text_size(12.)
            .color(accent())
            .line_break_mode(LineBreaking::Clip)
            .boxed()
    } else if show_hints {
        flex_row(chips).gap(10.px()).boxed()
    } else {
        label("").boxed()
    };

    flex_row((
        (s.recording_state() == RecordingState::Recording)
            .then(|| label("REC").text_size(11.).color(accent())),
        (s.recording_state() == RecordingState::Full).then(|| {
            label("REC full")
                .text_size(11.)
                .color(Color::from_rgb8(231, 184, 132))
        }),
        label(active_label(app)).text_size(12.).color(accent()),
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
        (!app.viewport.compact).then(|| FlexSpacer::Fixed(10.px())),
        center.flex(1.),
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
