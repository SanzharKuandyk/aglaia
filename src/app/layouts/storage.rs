//! layouts.v1 is local UI state. Validate the whole file before installing it.
use std::fmt::Write;

use crate::config::DOCK_WIDTH;

use super::{LayoutSpec, Layouts, NamedLayout, Panel};

impl Layouts {
    pub(super) fn encode(&self) -> String {
        let mut out = format!("{}\n", self.active);
        for layout in &self.saved {
            let spec = layout.spec;
            let order = spec.order.map(Panel::label).join(",");
            writeln!(
                out,
                "{}\t{}\t{}\t{}\t{}\t{}\t{order}",
                layout.name, spec.width, spec.left, spec.brush_rows, spec.wheel_px, spec.layer_rows
            )
            .expect("writing to String");
        }
        out
    }

    pub(super) fn decode(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let mut layouts = Self {
            active: lines.next()?.parse().ok()?,
            writable: true,
            ..Self::default()
        };
        for line in lines {
            if layouts.saved.len() == Self::MAX_SAVED {
                return None;
            }
            let mut fields = line.split('\t');
            let name = fields.next()?;
            if name.trim() != name {
                return None;
            }
            layouts.validate_name(name, 0).ok()?;
            let width = fields.next()?.parse().ok()?;
            let left = fields.next()?.parse().ok()?;
            let brush_rows = fields.next()?.parse().ok()?;
            let wheel_px = fields.next()?.parse().ok()?;
            let layer_rows = fields.next()?.parse().ok()?;
            let mut names = fields.next()?.split(',');
            let mut order = Panel::ALL;
            for slot in &mut order {
                let label = names.next()?;
                *slot = Panel::ALL
                    .into_iter()
                    .find(|panel| panel.label() == label)?;
            }
            if fields.next().is_some()
                || names.next().is_some()
                || !Panel::ALL.iter().all(|panel| order.contains(panel))
                || !DOCK_WIDTH.contains(&width)
                || (brush_rows != 0 && !LayoutSpec::ROWS.contains(&brush_rows))
                || (layer_rows != 0 && !LayoutSpec::LAYER_ROWS.contains(&layer_rows))
                || (wheel_px != 0 && !LayoutSpec::WHEEL.contains(&wheel_px))
            {
                return None;
            }
            layouts.saved.push(NamedLayout {
                name: name.into(),
                spec: LayoutSpec {
                    width,
                    left,
                    brush_rows,
                    layer_rows,
                    wheel_px,
                    order,
                },
            });
        }
        (layouts.active < layouts.len()).then_some(layouts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_layouts_never_partially_load() {
        let valid = "1\nInking\t220\ttrue\t6\t108\t7\tBrushes,Color,Layers\n";
        assert_eq!(Layouts::decode(valid).unwrap().encode(), valid);
        for bad in [
            valid.replace("Inking", "Default"),
            valid.replace("220", "260"),
            valid.replace("108", "12"),
            valid.replace("\t6\t", "\t9\t"),
            valid.replace("Color", "Layers"),
            valid.replace("1\n", "2\n"),
            format!("{valid}{}", &valid[2..]),
            format!("{valid}truncated"),
        ] {
            assert!(Layouts::decode(&bad).is_none());
        }
    }
}
