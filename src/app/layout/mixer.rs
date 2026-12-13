use super::*;

const VARIANT_NAMES: [&str; 7] = ["Deep", "Shade", "Cool", "Ink", "Warm", "Light", "Pale"];

pub(super) fn content(app: &App) -> impl WidgetView<App> + use<> {
    let [r, g, b, _] = app.editor.session.brush.ink;
    let ink = [r, g, b];
    let [r, g, b, _] = app.secondary;
    let secondary = [r, g, b];
    let channels = ["Red", "Green", "Blue"]
        .into_iter()
        .zip(ink)
        .enumerate()
        .map(|(index, (name, value))| {
            flex_row((
                sized_box(label(name).text_size(13.).color(MUTED)).width(46.px()),
                slider(0., 255., f64::from(value), move |app: &mut App, next| {
                    app.editor.session.brush.ink[index] = next.round() as u8;
                })
                .step(1.)
                .flex(1.),
                sized_box(label(value.to_string()).text_size(13.).color(FG)).width(29.px()),
            ))
            .gap(9.px())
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
        .palette
        .into_iter()
        .enumerate()
        .map(|(index, rgb)| {
            swatch(
                (index + 1).to_string(),
                rgb,
                rgb == ink && !app.store_swatch,
                move |app| {
                    if app.store_swatch {
                        let [r, g, b, _] = app.editor.session.brush.ink;
                        app.palette[index] = [r, g, b];
                        app.store_swatch = false;
                    } else {
                        set_ink(app, app.palette[index]);
                    }
                },
            )
            .flex(1.)
        })
        .collect::<Vec<_>>();

    dialog(
        460.,
        flex_col((
            label("Color mixer").text_size(21.).color(FG),
            flex_row((
                preview("Current ink", ink).flex(1.),
                preview("Secondary", secondary).flex(1.),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(8.px()),
            flex_col(channels)
                .cross_axis_alignment(CrossAxisAlignment::Stretch)
                .gap(3.px()),
            flex_col((
                flex_row((
                    label("Tonal variations").text_size(14.).color(FG),
                    FlexSpacer::Flex(1.),
                    label("Cool shadow to warm light")
                        .text_size(12.)
                        .color(MUTED),
                )),
                flex_row(tones).gap(5.px()),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(5.px()),
            flex_col((
                flex_row((
                    label("Session swatches").text_size(14.).color(FG),
                    FlexSpacer::Flex(1.),
                    app.store_swatch
                        .then(|| label("Choose a slot to replace").text_size(12.).color(MINT)),
                    control("Store ink", app.store_swatch, |app| {
                        app.store_swatch = !app.store_swatch;
                    }),
                ))
                .gap(8.px()),
                flex_row(swatches).gap(5.px()),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(5.px()),
            FlexSpacer::Flex(1.),
            flex_row((
                control("Swap colors", false, |app| {
                    std::mem::swap(&mut app.secondary, &mut app.editor.session.brush.ink);
                }),
                FlexSpacer::Flex(1.),
                label("Esc").text_size(12.).color(MUTED),
                control("Done", true, cancel),
            ))
            .gap(8.px()),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(11.px()),
    )
}

fn preview(name: &'static str, rgb: [u8; 3]) -> impl WidgetView<App> {
    let [r, g, b] = rgb;
    flex_col((
        label(name).text_size(12.).color(MUTED),
        sized_box(
            label(format!("#{r:02X}{g:02X}{b:02X}"))
                .text_size(15.)
                .color(swatch_text(rgb)),
        )
        .height(45.px())
        .background_color(Color::from_rgb8(r, g, b))
        .border(RAISED, 1.px())
        .corner_radius(7.px()),
    ))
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
        label(caption.into()).text_size(11.).color(swatch_text(rgb)),
        click,
    )
    .height(35.px())
    .padding(0.px())
    .background_color(Color::from_rgb8(r, g, b))
    .border(
        if selected { FG } else { RAISED },
        if selected { 2.px() } else { 1.px() },
    )
    .corner_radius(6.px())
}

fn swatch_text(rgb: [u8; 3]) -> Color {
    let [r, g, b] = rgb.map(|channel| {
        let value = f64::from(channel) / 255.;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    });
    if 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.179 {
        Color::BLACK
    } else {
        Color::WHITE
    }
}

fn set_ink(app: &mut App, [r, g, b]: [u8; 3]) {
    let alpha = app.editor.session.brush.ink[3];
    app.editor.session.brush.ink = [r, g, b, alpha];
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
