//! Display choices belong to the workspace. None change the exported artwork.
use std::io::{self, ErrorKind};

use xilem::Color;

use super::{App, Request};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Scheme {
    #[default]
    Slate,
    Graphite,
    Iris,
    Sage,
}

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub recessed: Color,
    pub base: Color,
    pub panel: Color,
    pub bar: Color,
    pub raised: Color,
    pub hairline: Color,
    pub accent: Color,
    pub selected: Color,
}

impl Scheme {
    pub const ALL: [Self; 4] = [Self::Slate, Self::Graphite, Self::Iris, Self::Sage];

    pub fn name(self) -> &'static str {
        match self {
            Self::Slate => "Slate",
            Self::Graphite => "Graphite",
            Self::Iris => "Iris",
            Self::Sage => "Sage",
        }
    }

    pub const fn palette(self) -> Palette {
        let (recessed, base, panel, bar, raised, hairline, accent, selected) = match self {
            Self::Slate => (
                [15, 17, 21],
                [20, 22, 26],
                [28, 31, 37],
                [33, 37, 44],
                [42, 47, 55],
                [56, 63, 75],
                [157, 189, 229],
                [44, 59, 79],
            ),
            Self::Graphite => (
                [17, 17, 18],
                [22, 22, 23],
                [30, 30, 32],
                [35, 35, 37],
                [45, 45, 48],
                [60, 60, 65],
                [205, 205, 207],
                [58, 58, 61],
            ),
            Self::Iris => (
                [18, 16, 23],
                [23, 21, 29],
                [32, 29, 39],
                [38, 34, 46],
                [48, 43, 58],
                [66, 59, 79],
                [191, 172, 228],
                [65, 52, 84],
            ),
            Self::Sage => (
                [15, 20, 19],
                [20, 26, 25],
                [26, 33, 32],
                [31, 39, 38],
                [41, 51, 49],
                [55, 69, 66],
                [155, 200, 177],
                [43, 65, 56],
            ),
        };
        Palette {
            recessed: Color::from_rgb8(recessed[0], recessed[1], recessed[2]),
            base: Color::from_rgb8(base[0], base[1], base[2]),
            panel: Color::from_rgb8(panel[0], panel[1], panel[2]),
            bar: Color::from_rgb8(bar[0], bar[1], bar[2]),
            raised: Color::from_rgb8(raised[0], raised[1], raised[2]),
            hairline: Color::from_rgb8(hairline[0], hairline[1], hairline[2]),
            accent: Color::from_rgb8(accent[0], accent[1], accent[2]),
            selected: Color::from_rgb8(selected[0], selected[1], selected[2]),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Surround {
    #[default]
    Dark,
    Gray,
    Light,
}

impl Surround {
    pub const ALL: [Self; 3] = [Self::Dark, Self::Gray, Self::Light];

    pub fn name(self) -> &'static str {
        match self {
            Self::Dark => "Dark",
            Self::Gray => "Gray",
            Self::Light => "Light",
        }
    }

    pub fn color(self) -> Color {
        let value = match self {
            Self::Dark => 21,
            Self::Gray => 94,
            Self::Light => 185,
        };
        Color::from_rgb8(value, value, value)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Startup {
    #[default]
    Home,
    Recent,
    Canvas,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum CursorStyle {
    #[default]
    Shape,
    Circle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Preferences {
    pub startup: Startup,
    pub scheme: Scheme,
    pub surround: Surround,
    pub light_selection: bool,
    pub show_ring: bool,
    pub show_footer: bool,
    pub cursor_style: CursorStyle,
    pub cursor_dot: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            startup: Startup::Home,
            scheme: Scheme::Slate,
            surround: Surround::Dark,
            light_selection: false,
            show_ring: true,
            show_footer: true,
            cursor_style: CursorStyle::Shape,
            cursor_dot: true,
        }
    }
}

impl Preferences {
    fn encode(self) -> String {
        format!(
            "{} {} {} {} {} {:?} {:?} {}\n",
            self.scheme.name(),
            self.surround.name(),
            self.light_selection,
            self.show_ring,
            self.show_footer,
            self.startup,
            self.cursor_style,
            self.cursor_dot,
        )
    }

    fn decode(text: &str) -> Option<Self> {
        let mut fields = text.split_whitespace();
        let scheme = fields.next()?;
        let surround = fields.next()?;
        let prefs = Self {
            scheme: Scheme::ALL.into_iter().find(|s| s.name() == scheme)?,
            surround: Surround::ALL.into_iter().find(|s| s.name() == surround)?,
            light_selection: fields.next()?.parse().ok()?,
            show_ring: fields.next()?.parse().ok()?,
            show_footer: fields.next()?.parse().ok()?,
            startup: match fields.next() {
                None | Some("Home") => Startup::Home,
                Some("Recent") => Startup::Recent,
                Some("Canvas") => Startup::Canvas,
                _ => return None,
            },
            cursor_style: match fields.next() {
                None | Some("Shape") => CursorStyle::Shape,
                Some("Circle") => CursorStyle::Circle,
                _ => return None,
            },
            cursor_dot: match fields.next() {
                None => true,
                Some(raw) => raw.parse().ok()?,
            },
        };
        fields.next().is_none().then_some(prefs)
    }
}

#[derive(Default)]
pub(super) struct DisplaySettings {
    pub current: Preferences,
    loaded: bool,
    changed: bool,
    pub writing: bool,
}

impl App {
    pub(super) fn set_display(&mut self, update: impl FnOnce(&mut Preferences)) {
        let previous = self.display.current;
        update(&mut self.display.current);
        if previous != self.display.current {
            self.display.changed = true;
            self.store_display();
        }
    }

    pub(super) fn display_loaded(&mut self, data: io::Result<String>) {
        let saved = match data {
            Ok(text) => Preferences::decode(&text),
            Err(e) if e.kind() == ErrorKind::NotFound => Some(Preferences::default()),
            Err(_) => None,
        };
        let Some(saved) = saved else {
            self.notice = "Display settings unreadable. Changes apply this session only.".into();
            return;
        };
        self.display.loaded = true;
        if self.display.changed {
            self.store_display();
        } else {
            self.display.current = saved;
        }
    }

    pub(super) fn display_written(&mut self, result: io::Result<()>) {
        self.display.writing = false;
        if result.is_err() {
            self.notice = "Could not save display settings".into();
        }
        self.store_display();
    }

    // Coalesce changes while one atomic replacement is in flight.
    fn store_display(&mut self) {
        let display = &mut self.display;
        if !display.loaded || !display.changed || display.writing {
            return;
        }
        let data = display.current.encode();
        if self
            .io
            .jobs
            .as_ref()
            .is_some_and(|tx| tx.send(Request::WriteDisplay(data)).is_ok())
        {
            display.writing = true;
            display.changed = false;
        } else {
            self.notice = "Display settings apply this session only".into();
        }
    }
}

#[cfg(test)]
mod tests {
    use xilem::tokio::sync::mpsc::unbounded_channel;

    use super::*;

    #[test]
    fn early_input_wins_and_pending_changes_share_one_write() {
        let mut app = App::new();
        let (tx, mut rx) = unbounded_channel();
        app.io.jobs = Some(tx);
        app.set_display(|p| p.scheme = Scheme::Iris);
        assert!(rx.try_recv().is_err());
        app.display_loaded(Ok(Preferences::default().encode()));
        assert_eq!(app.display.current.scheme, Scheme::Iris);
        assert!(matches!(rx.try_recv(), Ok(Request::WriteDisplay(_))));

        app.set_display(|p| p.show_footer = false);
        app.set_display(|p| p.surround = Surround::Gray);
        assert!(rx.try_recv().is_err());
        app.display_written(Ok(()));
        let Request::WriteDisplay(text) = rx.try_recv().unwrap() else {
            panic!("expected display preferences");
        };
        assert_eq!(Preferences::decode(&text), Some(app.display.current));
        app.display_written(Ok(()));
        assert!(!app.display.writing && rx.try_recv().is_err());
    }

    #[test]
    fn unreadable_display_file_is_never_overwritten() {
        let mut app = App::new();
        let (tx, mut rx) = unbounded_channel();
        app.io.jobs = Some(tx);
        app.display_loaded(Ok("Slate Dark false true true unknown".into()));
        app.set_display(|p| p.show_ring = false);
        assert!(!app.display.current.show_ring && rx.try_recv().is_err());
    }
}
