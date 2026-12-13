//! Persist custom tools only. Upgrades can extend the starter palette without
//! replacing a user's color or duplicating the first nine bundled presets.
use std::fmt::Write;

use super::{Brush, Category, Quality, Recipe, Shelf, Tip};

const HEADER: &str = "INSOMNIA-BRUSHES-2";

// The v1 writer included its bundled brushes in this exact order.
const LEGACY_STARTERS: [&str; 9] = [
    "Round",
    "Graphite",
    "Ink nib",
    "Dry charcoal",
    "Soft wash",
    "Fine liner",
    "Ribbon",
    "Chalk",
    "Glaze",
];

impl Shelf {
    pub fn encode(&self) -> String {
        let mut text = format!("{HEADER}\n");
        for recipe in self
            .entries()
            .iter()
            .filter(|r| r.category == Category::Custom)
        {
            let b = recipe.brush;
            writeln!(
                text,
                "{}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}",
                recipe.name,
                b.tip,
                b.diameter,
                b.opacity,
                b.hardness,
                b.sensitivity,
                b.grain,
                b.quality,
                b.smoothing
            )
            .expect("writing to String");
        }
        text
    }
    pub fn decode(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let legacy = match lines.next()? {
            HEADER => false,
            "INSOMNIA-BRUSHES-1" => true,
            _ => return None,
        };
        let mut shelf = Self::default();
        let mut count = 0;
        for (i, line) in lines.enumerate() {
            let recipe = parse_recipe(line, legacy)?;
            if legacy && LEGACY_STARTERS.get(i) == Some(&recipe.name.as_str()) {
                count += 1;
                continue;
            }
            shelf.add(recipe).ok()?;
        }
        if legacy && count != LEGACY_STARTERS.len() {
            return None;
        }
        shelf.loaded = true;
        Some(shelf)
    }
}

fn parse_recipe(line: &str, legacy: bool) -> Option<Recipe> {
    let mut fields = line.split('\t');
    let name = fields.next()?;
    let tip = match fields.next()? {
        "Round" => Tip::Round,
        "Pencil" => Tip::Pencil,
        "Nib" => Tip::Nib,
        "Wash" => Tip::Wash,
        "Rake" => Tip::Rake,
        "Flick" => Tip::Flick,
        "Lock" => Tip::Lock,
        "Silk" => Tip::Silk,
        "Shine" => Tip::Shine,
        "Pastel" => Tip::Pastel,
        "Air" => Tip::Air,
        "Flat" => Tip::Flat,
        _ => return None,
    };
    let brush = Brush {
        tip,
        diameter: fields.next()?.parse().ok()?,
        opacity: fields.next()?.parse().ok()?,
        hardness: fields.next()?.parse().ok()?,
        sensitivity: fields.next()?.parse().ok()?,
        grain: fields.next()?.parse().ok()?,
        quality: match fields.next()? {
            "Fast" => Quality::Fast,
            "Balanced" => Quality::Balanced,
            "Fine" => Quality::Fine,
            _ => return None,
        },
        smoothing: if legacy {
            0
        } else {
            fields.next()?.parse().ok()?
        },
        ..Brush::default()
    };
    if fields.next().is_some() {
        return None;
    }
    Recipe::new(name, brush).ok()
}

#[test]
fn legacy_catalog_order_is_independent_of_the_current_shelf() {
    let mut data = String::from("INSOMNIA-BRUSHES-1\n");
    for name in LEGACY_STARTERS.into_iter().chain(["Personal"]) {
        writeln!(data, "{name}\tRound\t16\t100\t100\t70\t0\tBalanced").unwrap();
    }
    let shelf = Shelf::decode(&data).unwrap();
    assert_eq!(shelf.active().name, "Graphite");
    assert_eq!(shelf.entries().len(), Shelf::default().entries().len() + 1);
    assert_eq!(shelf.entries().last().unwrap().name, "Personal");
}
