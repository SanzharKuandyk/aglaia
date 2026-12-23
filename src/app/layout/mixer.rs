use xilem::view::text_input;

use crate::{
    app::HexEditTarget,
    text::{color as color_copy, common, mixer as copy},
};

use super::{
    color::{
        begin_hex_edit, cancel_hex_edit, commit_hex_edit, contrast_ink, format_hex_rgb,
        parse_hex_rgb, tap_hex_edit,
    },
    *,
};

const VARIANT_NAMES: [&str; 7] = [
    copy::VARIANT_DEEP,
    copy::VARIANT_SHADE,
    copy::VARIANT_COOL,
    copy::VARIANT_INK,
    copy::VARIANT_WARM,
    copy::VARIANT_LIGHT,
    copy::VARIANT_PALE,
];

pub(super) fn content(app: &App) -> impl WidgetView<App> + use<> {
    let [r, g, b, _] = app.active_editor().session.brush.ink;
    let ink = [r, g, b];
    let [r, g, b, _] = app.color.secondary;
    let secondary = [r, g, b];
    let channels = [copy::RED, copy::GREEN, copy::BLUE]
        .into_iter()
        .zip(ink)
        .enumerate()
        .map(|(index, (name, value))| {
            scrub(name, u32::from(value), 0..=255, "", move |app, next| {
                app.drawing_editor().session.brush.ink[index] = next as u8;
            })
            .height(24.px())
        })
        .collect::<Vec<_>>();

    let tones = variants(ink)
        .into_iter()
        .zip(VARIANT_NAMES)
        .enumerate()
        .map(|(index, (rgb, name))| {
            swatch(name, rgb, index == 3, move |app| set_ink(app, rgb)).flex(1.)
        })
        .collect::<Vec<_>>();

    let swatches = app
        .color
        .palette
        .into_iter()
        .enumerate()
        .map(|(index, rgb)| {
            swatch(
                (index + 1).to_string(),
                rgb,
                rgb == ink && !app.color.store_swatch,
                move |app| {
                    if app.color.store_swatch {
                        let [r, g, b, _] = app.active_editor().session.brush.ink;
                        app.color.palette[index] = [r, g, b];
                        app.color.store_swatch = false;
                    } else {
                        set_ink(app, app.color.palette[index]);
                    }
                },
            )
            .flex(1.)
        })
        .collect::<Vec<_>>();

    dialog(
        flex_col((
            label(copy::TITLE).text_size(21.).color(FG),
            flex_row((
                preview(app, copy::CURRENT_INK, ink, HexEditTarget::MixerPrimary).flex(1.),
                preview(
                    app,
                    copy::SECONDARY,
                    secondary,
                    HexEditTarget::MixerSecondary,
                )
                .flex(1.),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(8.px()),
            flex_col(channels)
                .cross_axis_alignment(CrossAxisAlignment::Stretch)
                .gap(3.px()),
            flex_col((
                flex_row((
                    label(copy::TONAL_VARIATIONS).text_size(14.).color(FG),
                    FlexSpacer::Flex(1.),
                    label(copy::TONAL_HINT).text_size(12.).color(MUTED),
                )),
                flex_row(tones).gap(5.px()),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(5.px()),
            flex_col((
                flex_row((
                    label(copy::SESSION_SWATCHES).text_size(14.).color(FG),
                    FlexSpacer::Flex(1.),
                    app.color
                        .store_swatch
                        .then(|| label(copy::STORE_HINT).text_size(12.).color(accent())),
                    control(copy::STORE_INK, app.color.store_swatch, |app| {
                        app.color.store_swatch = !app.color.store_swatch;
                    }),
                ))
                .gap(8.px()),
                flex_row(swatches).gap(5.px()),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(5.px()),
            FlexSpacer::Flex(1.),
            flex_row((
                control(copy::SWAP_COLORS, false, |app| {
                    cancel_hex_edit(app);
                    let prev = app.active_editor().session.brush.ink;
                    let next = std::mem::replace(&mut app.color.secondary, prev);
                    app.drawing_editor().session.brush.ink = next;
                }),
                FlexSpacer::Flex(1.),
                control(common::DONE, true, cancel),
            ))
            .gap(8.px()),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(11.px()),
    )
}

fn preview(
    app: &App,
    name: &'static str,
    rgb: [u8; 3],
    target: HexEditTarget,
) -> impl WidgetView<App> + use<> {
    let [r, g, b] = rgb;
    let editing = app.color.hex_edit == Some(target);
    let body = if editing {
        let preview_rgb = parse_hex_rgb(&app.color.hex_text).unwrap_or(rgb);
        flex_row((
            sized_box(label(" "))
                .dims(24.px())
                .background_color(Color::from_rgb8(
                    preview_rgb[0],
                    preview_rgb[1],
                    preview_rgb[2],
                ))
                .border(hairline(), 1.px())
                .corner_radius(5.px()),
            text_input(app.color.hex_text.clone(), |a: &mut App, text| {
                a.color.hex_text = text;
                a.color.hex_error = false;
            })
            .on_enter(|a: &mut App, text| {
                a.color.hex_text = text;
                commit_hex_edit(a);
            })
            .on_cancel(|a: &mut App, _| cancel_hex_edit(a))
            .placeholder(color_copy::HEX_PLACEHOLDER)
            .text_size(13.)
            .flex(1.),
            button(label("✓").text_size(12.).color(BASE), |a: &mut App| {
                commit_hex_edit(a);
            })
            .dims(26.px())
            .padding(0.px())
            .background_color(accent())
            .border_width(0.px())
            .corner_radius(6.px()),
        ))
        .gap(6.px())
        .height(46.px())
        .padding(Padding::from_vh(6.px(), 8.px()))
        .background_color(recessed_bg())
        .border(
            if app.color.hex_error {
                ERROR_RED
            } else {
                accent()
            },
            1.px(),
        )
        .corner_radius(8.px())
        .boxed()
    } else {
        let ink = contrast_ink(rgb);
        let fill = Color::from_rgb8(r, g, b);
        let pill_bg = ink.with_alpha(0.12);
        zstack((
            button(
                flex_row((
                    label(format_hex_rgb(rgb)).text_size(14.5).color(ink),
                    FlexSpacer::Flex(1.),
                ))
                .padding(Padding::from_vh(0.px(), 12.px())),
                move |a: &mut App| tap_hex_edit(a, target),
            )
            .height(46.px())
            .padding(0.px())
            .background_color(fill)
            .border(hairline(), 1.px())
            .corner_radius(8.px()),
            sized_box(
                button(
                    sized_box(icons::tinted(
                        Icon::Edit,
                        copy::EDIT_HEX,
                        ink.with_alpha(0.85),
                    ))
                    .dims(13.px()),
                    move |a: &mut App| begin_hex_edit(a, target),
                )
                .dims(26.px())
                .padding(6.px())
                .background_color(pill_bg)
                .border_width(0.px())
                .corner_radius(6.px()),
            )
            .padding(Padding::from_vh(0.px(), 10.px()))
            .alignment(UnitPoint::RIGHT),
        ))
        .boxed()
    };
    flex_col((label(name).text_size(12.).color(MUTED), body))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(5.px())
}

fn swatch(
    caption: impl Into<String>,
    rgb: [u8; 3],
    selected: bool,
    click: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    let [r, g, b] = rgb;
    button(
        label(caption.into())
            .text_size(11.)
            .color(contrast_ink(rgb)),
        click,
    )
    .height(35.px())
    .padding(0.px())
    .background_color(Color::from_rgb8(r, g, b))
    .border(if selected { accent() } else { RAISED }, 1.px())
    .corner_radius(6.px())
}

fn set_ink(app: &mut App, [r, g, b]: [u8; 3]) {
    let s = &mut app.drawing_editor().session;
    let alpha = s.brush.ink[3];
    s.brush.ink = [r, g, b, alpha];
}

fn variants(ink: [u8; 3]) -> [[u8; 3]; 7] {
    let shade = |amount: f64| {
        let cooling = [1., 0.81, 0.57];
        std::array::from_fn(|i| (f64::from(ink[i]) * (1. - amount * cooling[i])).round() as u8)
    };
    let tint = |amount: f64| {
        let warming = [1., 0.83, 0.60];
        std::array::from_fn(|i| {
            (f64::from(ink[i]) + f64::from(255 - ink[i]) * amount * warming[i]).round() as u8
        })
    };
    [
        shade(0.65),
        shade(0.43),
        shade(0.21),
        ink,
        tint(0.21),
        tint(0.43),
        tint(0.65),
    ]
}

#[cfg(test)]
mod tests {
    use super::variants;

    #[test]
    fn variants_preserve_the_ink_and_increase_each_channel() {
        for ink in [[0, 0, 0], [255, 255, 255], [60, 87, 204], [255, 0, 72]] {
            let colors = variants(ink);
            assert_eq!(colors[3], ink);
            for pair in colors.windows(2) {
                assert!((0..3).all(|channel| pair[0][channel] <= pair[1][channel]));
            }
        }
    }

    #[test]
    fn neutral_ink_shifts_toward_cool_shadows_and_warm_lights() {
        let colors = variants([128; 3]);
        for [r, g, b] in colors.into_iter().filter(|color| *color != [128; 3]) {
            if r < 128 {
                assert!(b > g && g > r);
            } else {
                assert!(r > g && g > b);
            }
        }
    }
}
