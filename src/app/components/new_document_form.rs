use xilem::WidgetView;
use xilem::{
    masonry::layout::AsUnit,
    style::Style,
    view::{FlexExt, button, flex_col, flex_row, label, text_input},
};

use crate::{
    app::layout::{FG, MUTED, raised_bg, selected_bg},
    document::Resolution,
};

pub struct NewDocumentForm {
    pub name: String,
    pub width: String,
    pub height: String,
    pub dpi: String,
    recent_sizes: Vec<(u32, u32)>,
}

const DEFAULT_SIZE: (u32, u32) = (1600, 1000);

impl Default for NewDocumentForm {
    fn default() -> Self {
        Self {
            name: "Untitled".into(),
            width: DEFAULT_SIZE.0.to_string(),
            height: DEFAULT_SIZE.1.to_string(),
            dpi: Resolution::DEFAULT.ppi().to_string(),
            recent_sizes: Vec::new(),
        }
    }
}

impl NewDocumentForm {
    fn set_size(&mut self, (width, height): (u32, u32)) {
        self.width = width.to_string();
        self.height = height.to_string();
    }

    pub fn suggest(&mut self, sizes: &[(u32, u32)]) {
        self.recent_sizes = sizes.to_vec();
        self.set_size(sizes.first().copied().unwrap_or(DEFAULT_SIZE));
    }

    pub fn content(&mut self) -> impl WidgetView<Self> + use<> {
        let buttons = self
            .recent_sizes
            .iter()
            .copied()
            .map(|size| {
                let selected =
                    self.width == size.0.to_string() && self.height == size.1.to_string();
                button(
                    label(format!("{} × {}", size.0, size.1))
                        .text_size(12.)
                        .color(FG),
                    move |form: &mut Self| form.set_size(size),
                )
                .height(27.px())
                .background_color(if selected { selected_bg() } else { raised_bg() })
                .border_width(0.px())
                .corner_radius(6.px())
            })
            .collect::<Vec<_>>();
        let mut buttons = buttons.into_iter();
        let mut groups = Vec::new();
        while buttons.len() > 0 {
            groups.push(flex_row(buttons.by_ref().take(3).collect::<Vec<_>>()).gap(6.px()));
        }
        flex_col((
            label("Document name"),
            text_input(self.name.clone(), |form: &mut Self, text| {
                form.name = text;
            }),
            (!groups.is_empty()).then(|| label("Recent sizes").text_size(12.).color(MUTED)),
            flex_col(groups).gap(5.px()),
            label("Dimensions (px)"),
            flex_row((
                text_input(self.width.clone(), |form: &mut Self, text| {
                    form.width = text
                })
                .flex(1.),
                label("×"),
                text_input(self.height.clone(), |form: &mut Self, text| {
                    form.height = text
                })
                .flex(1.),
            ))
            .gap(8.px()),
            label("Print resolution (DPI)"),
            text_input(self.dpi.clone(), |form: &mut Self, text| {
                form.dpi = text;
            }),
        ))
        .gap(7.px())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_dimensions_preserve_name_and_resolution() {
        let mut form = NewDocumentForm {
            name: "Portrait study".into(),
            dpi: "600".into(),
            ..Default::default()
        };
        form.suggest(&[(2000, 3000), (1200, 800)]);
        assert_eq!(
            (form.width.as_str(), form.height.as_str()),
            ("2000", "3000")
        );
        form.set_size((1200, 800));
        assert_eq!((form.width.as_str(), form.height.as_str()), ("1200", "800"));
        form.suggest(&[]);
        assert_eq!(
            (form.width.as_str(), form.height.as_str()),
            ("1600", "1000")
        );
        assert_eq!(form.name, "Portrait study");
        assert_eq!(form.dpi, "600");
    }
}
