use jiff::ZonedDateTime;
use jiff::civil::{Date, date};
use xilem::{kurbo::Rect, masonry::imaging::Painter, view::canvas};

use super::*;

const FIRST_YEAR: i16 = 1970;
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

fn intensity(marks: u64) -> usize {
    match marks {
        0 => 0,
        1..=24 => 1,
        25..=99 => 2,
        100..=249 => 3,
        _ => 4,
    }
}

fn year_button(text: &'static str, year: i16, disabled: bool) -> impl WidgetView<App> {
    button(label(text).text_size(12.).color(FG), move |a: &mut App| {
        a.activity.year = year;
    })
    .disabled(disabled)
    .height(26.px())
    .padding(Padding::from_vh(3.px(), 7.px()))
    .background_color(RAISED)
    .corner_radius(6.px())
    .border_width(0.px())
}

pub(super) fn content(app: &App) -> impl WidgetView<App> + use<> {
    let scale = [
        RAISED,
        selected_bg(),
        accent().with_alpha(0.5),
        accent().with_alpha(0.75),
        accent(),
    ];
    let today = ZonedDateTime::now().date();
    let current_year = today.year();
    let year = app.activity.year;
    let first = date(year, 1, 1);
    let last = date(year, 12, 31);
    let offset = first.weekday().to_monday_zero_offset() as usize;
    let mut cells = vec![None; offset];
    let mut total = 0;
    let mut training_total = 0;
    let mut active_days = 0;

    let dates = std::iter::successors(Some(first), move |day: &Date| {
        (*day < last).then(|| day.tomorrow().expect("another day in the year"))
    });
    for day in dates {
        if day > today {
            cells.push(Some(BASE));
            continue;
        }
        let [drawing, training] = app.activity.days.get(&day).copied().unwrap_or_default();
        let marks = u64::from(drawing) + u64::from(training);
        total += marks;
        training_total += u64::from(training);
        active_days += usize::from(marks != 0);
        cells.push(Some(scale[intensity(marks)]));
    }

    let days = if active_days == 1 {
        "active day"
    } else {
        "active days"
    };
    let summary = format!("{active_days} {days}   ·   {training_total} training marks");
    let columns = cells.len().div_ceil(7);
    let compact = app.viewport.compact || app.viewport.short;
    let home_padding = if compact { 16. } else { 30. };
    let content_width = app.viewport.width - 2. * home_padding;
    let panel_width = if app.viewport.roomy {
        (content_width - 26.) / 2.15
    } else {
        content_width
    };
    let panel_padding = if compact { 10. } else { 14. };
    let calendar_height =
        (((panel_width - 2. * panel_padding) / columns as f64) * 7.).clamp(42., 148.);
    let calendar = canvas(move |_: &mut App, _, scene, size| {
        let x_step = size.width / columns as f64;
        let step = x_step.min(size.height / 7.);
        let side = (step - 2.).max(0.);
        let top = (size.height - step * 7.) / 2.;
        let mut painter = Painter::new(scene);
        for (index, &color) in cells.iter().enumerate() {
            if let Some(color) = color {
                let x = (index / 7) as f64 * x_step + (x_step - side) / 2.;
                let y = (index % 7) as f64 * step + top + 1.;
                painter
                    .fill(
                        Rect::new(x, y, x + side, y + side).to_rounded_rect(1.5),
                        color,
                    )
                    .draw();
            }
        }
    })
    .alt_text(format!(
        "{year} activity, Monday to Sunday. {total} marks. {summary}."
    ));

    let months = MONTHS
        .into_iter()
        .map(|month| label(month).text_size(11.).color(MUTED).flex(1.))
        .collect::<Vec<_>>();
    let swatches = scale
        .map(|color| sized_box(label("")).dims(8.px()).background_color(color))
        .into_iter()
        .collect::<Vec<_>>();
    flex_col((
        flex_row((
            label("Drawing activity").text_size(18.).color(FG),
            FlexSpacer::Flex(1.),
            year_button("Previous", year - 1, year <= FIRST_YEAR),
            label(year.to_string()).text_size(13.).color(FG),
            year_button("Next", year + 1, year >= current_year),
        ))
        .gap(7.px()),
        flex_row((
            label(total.to_string()).text_size(26.).color(accent()),
            label(if total == 1 { "mark" } else { "marks" })
                .text_size(13.)
                .color(FG),
            FlexSpacer::Flex(1.),
            label(summary).text_size(12.).color(MUTED),
        ))
        .gap(6.px()),
        flex_row(months),
        sized_box(calendar).height(calendar_height.px()),
        flex_row((
            FlexSpacer::Flex(1.),
            label("Less").text_size(10.).color(MUTED),
            flex_row(swatches).gap(2.px()),
            label("More").text_size(10.).color(MUTED),
        ))
        .gap(4.px()),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(5.px())
    .padding(if app.viewport.compact || app.viewport.short {
        10.px()
    } else {
        14.px()
    })
    .background_color(panel_bg())
    .corner_radius(14.px())
}
