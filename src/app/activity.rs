//! Local drawing effort. Keep artwork, paths and project identities out of this file.
use std::{collections::BTreeMap, io};

use jiff::{ZonedDateTime, civil::Date};

use super::{App, Request};

type Days = BTreeMap<Date, [u32; 2]>;

#[derive(Default)]
pub(super) struct Activity {
    pub(super) year: i16,
    pub(super) days: Days,
    loaded: bool,
    unavailable: bool,
    pending: bool,
    unsent: u32,
    closing: bool,
}

fn decode(data: &str) -> Option<Days> {
    let mut days = Days::new();
    for line in data.lines() {
        let mut columns = line.split_whitespace();
        let day = columns.next()?.parse::<Date>().ok()?;
        let counts = [columns.next()?.parse().ok()?, columns.next()?.parse().ok()?];
        if columns.next().is_some() || days.insert(day, counts).is_some() {
            return None;
        }
    }
    Some(days)
}

impl Activity {
    pub(super) fn enter_home(&mut self) {
        if self.year == 0 {
            self.year = ZonedDateTime::now().year();
        }
    }

    fn merge(&mut self, data: io::Result<String>) -> bool {
        let previous = match data {
            Ok(text) => decode(&text),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Some(Days::new()),
            Err(_) => None,
        };
        let Some(previous) = previous else {
            return false;
        };
        for (day, counts) in previous {
            let entry = self.days.entry(day).or_default();
            for i in 0..2 {
                entry[i] = entry[i].saturating_add(counts[i]);
            }
        }
        self.loaded = true;
        true
    }
}

impl App {
    pub(super) fn count_mark(&mut self, training: bool) {
        let today = ZonedDateTime::now().date();
        let activity = &mut self.activity;
        let count = &mut activity.days.entry(today).or_default()[usize::from(training)];
        *count = count.saturating_add(1);
        activity.unsent = activity.unsent.saturating_add(1);
        if activity.unsent >= 16 {
            self.flush_activity(false);
        }
    }

    pub(super) fn activity_loaded(&mut self, data: io::Result<String>) {
        if !self.activity.merge(data) {
            self.activity.unavailable = true;
            self.notice = "Activity unavailable. Counts are session only.".into();
        }
        self.flush_activity(self.activity.closing);
    }

    pub(super) fn activity_written(&mut self, result: io::Result<()>) {
        self.activity.pending = false;
        if result.is_err() {
            self.activity.unsent = 1;
            self.notice = "Could not save activity".into();
            if self.activity.closing {
                self.running = false
            }
        } else if self.activity.closing || self.activity.unsent >= 16 {
            self.flush_activity(self.activity.closing);
        }
    }

    pub(super) fn flush_activity(&mut self, close: bool) {
        use std::fmt::Write;
        let activity = &mut self.activity;
        activity.closing |= close;
        if activity.pending {
            return;
        }
        if activity.unsent > 0 && self.io.jobs.is_some() {
            if !activity.loaded {
                if !activity.unavailable {
                    return;
                }
            } else {
                let mut text = String::new();
                for (date, [drawing, training]) in &activity.days {
                    writeln!(text, "{date} {drawing} {training}").expect("writing to a string");
                }
                if self
                    .io
                    .jobs
                    .as_ref()
                    .is_some_and(|tx| tx.send(Request::WriteActivity(text)).is_ok())
                {
                    activity.pending = true;
                    activity.unsent = 0;
                    return;
                }
            }
        }
        if activity.closing {
            self.running = false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_keeps_early_marks_and_separate_practice_counts() {
        let mut a = Activity::default();
        let leap = jiff::civil::date(2024, 2, 29);
        a.days.insert(leap, [1, 2]);
        assert!(a.merge(Ok("2024-02-29 3 9\n".into())));
        assert_eq!(a.days[&leap], [4, 11]);
        assert!(decode("2025-02-29 9 0").is_none());
        assert!(decode("2025-02-28 9 0\n2025-02-28 1 1").is_none());
    }
}
