use std::time::Duration;

use xilem::{
    core::fork,
    tokio::time::sleep,
    view::{canvas, task},
};

use crate::app::timelapse::Preview;
use crate::editor::RecordingState;

use super::*;

const FRAME_TIME: Duration = Duration::from_millis(125);

pub(super) fn recording_row(app: &App) -> impl WidgetView<App> + use<> {
    let session = &app.active_editor().session;
    let edits = session.recorded_edits();
    let state = session.recording_state();
    let status = match state {
        RecordingState::Off => "Keep edits beyond Undo".to_owned(),
        RecordingState::Recording => format!("Recording  ·  {edits} edits"),
        RecordingState::Stopped => format!("Stopped  ·  {edits} edits"),
        RecordingState::Full => format!("Limit reached  ·  {edits} edits"),
    };
    let action = match state {
        RecordingState::Off => "Record",
        RecordingState::Recording => "Stop",
        _ => "Clear…",
    };
    flex_row((
        flex_col((
            label(status).text_size(14.).color(FG),
            label("This canvas session only. Includes undo and redo.")
                .text_size(12.)
                .color(MUTED),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Start)
        .gap(4.px()),
        FlexSpacer::Flex(1.),
        control(action, state == RecordingState::Off, move |a| {
            match state {
                RecordingState::Off => a.drawing_editor().session.start_recording(),
                RecordingState::Recording => a.drawing_editor().session.stop_recording(),
                _ => {
                    a.overlay = Overlay::ClearRecording;
                    return;
                }
            }
            if matches!(a.overlay, Overlay::Timelapse(_)) {
                a.show_replay();
            }
        }),
    ))
    .padding(10.px())
    .background_color(BASE)
    .corner_radius(8.px())
}

pub(super) fn clear_dialog() -> impl WidgetView<App> {
    dialog(
        flex_col((
            label("Clear this recording?").text_size(18.).color(FG),
            label("The recording will be lost. Your artwork and undo steps stay intact.")
                .text_size(12.)
                .color(MUTED),
            flex_row((
                control("Cancel", false, |a| a.overlay = Overlay::Timeline),
                FlexSpacer::Flex(1.),
                control("Clear recording", false, |a| {
                    a.drawing_editor().session.clear_recording();
                    a.overlay = Overlay::Timeline;
                }),
            )),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(16.px()),
    )
}

pub(super) fn dialog_view(app: &App, preview: &Preview) -> impl WidgetView<App> + use<> {
    let timeline = &preview.timeline;
    let last = timeline.last();
    let frame = timeline.frame;
    let skipped = timeline.skipped();
    let playing = timeline.playing;
    let status = if let Some(mark) = timeline.start {
        format!("Start at {mark}   ·   Seek to the last frame, then choose Skip range")
    } else {
        format!("{}   ·   {skipped} skipped", preview.replay.label())
    };
    let ticks = playing.then(|| {
        task(
            |proxy, _: &mut App| async move {
                loop {
                    sleep(FRAME_TIME).await;
                    if proxy.message(()).is_err() {
                        break;
                    }
                }
            },
            |a: &mut App, ()| a.with_preview(Preview::tick),
        )
    });
    let drawing = canvas(|a: &mut App, ctx, scene, size| {
        a.with_preview(|p| {
            p.canvas
                .preview(scene, size, &p.replay.document, ctx.scale_factor())
        })
    })
    .alt_text("Timelapse preview");
    let controls = flex_col((
        flex_row((
            label("Timelapse").text_size(19.).color(FG),
            FlexSpacer::Flex(1.),
            label(format!("Edit {frame} / {last}"))
                .text_size(13.)
                .color(MUTED),
            control("Done", false, cancel),
        ))
        .gap(12.px()),
        sized_box(drawing).background_color(BASE).flex(1.),
        label(status).text_size(12.).color(accent()),
        scrub("Edit", frame as u32, 0..=last.max(1) as u32, "", |a, v| {
            a.with_preview(|p| {
                p.timeline.playing = false;
                p.seek(v as usize);
            })
        })
        .disabled(last == 0)
        .height(30.px()),
        flex_row((
            action(
                if playing { "Pause" } else { "Play" },
                accent(),
                true,
                last == 0 || skipped > last,
                |a| a.with_preview(Preview::play_pause),
            ),
            control("Start", false, |a| {
                a.with_preview(|p| {
                    p.timeline.playing = false;
                    p.seek(0)
                })
            }),
            FlexSpacer::Flex(1.),
            control(
                if timeline.start.is_some() {
                    "Skip range"
                } else {
                    "Mark start"
                },
                timeline.start.is_some(),
                |a| a.with_preview(|p| p.timeline.cut()),
            ),
            control("Reset skips", false, |a| {
                a.with_preview(|p| p.timeline.reset())
            }),
        ))
        .gap(6.px()),
        recording_row(app),
        label(
            if app.active_editor().session.recording_state() == RecordingState::Off {
                "Undo preview. Record starts a new timeline from the current canvas."
            } else {
                "Recording stays until you clear or close this canvas. Skips reset on close."
            },
        )
        .text_size(12.)
        .color(MUTED),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(12.px());
    let window = modal(
        (app.viewport.width - 40.).clamp(480., 920.),
        (app.viewport.height - 48.).min(704.).px().into(),
        controls,
    );
    fork(window, ticks)
}
