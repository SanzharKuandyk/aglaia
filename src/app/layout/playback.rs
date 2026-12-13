use std::time::Duration;

use xilem::{
    core::fork,
    tokio::time::sleep,
    view::{canvas, task},
};

use crate::app::timelapse::Preview;

use super::*;

const FRAME_TIME: Duration = Duration::from_millis(125);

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
        label("Retained undo steps only. Skips reset when you close this preview.")
            .text_size(12.)
            .color(MUTED),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(12.px());
    let window = modal(
        (app.window_width - 40.).clamp(480., 920.),
        (app.window_height - 48.).min(704.).px().into(),
        controls,
    );
    fork(window, ticks)
}
