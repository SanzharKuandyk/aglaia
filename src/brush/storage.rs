//! Persist custom tools only. Upgrades can extend the starter palette without
//! replacing a user's color or duplicating the first nine bundled presets.
use std::fmt::Write;

use super::{Brush, Category, Quality, Recipe, Shelf, Tip};

const HEADER: &str = "INSOMNIA-BRUSHES-5";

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
                "{}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                recipe.name,
                b.tip,
                b.diameter,
                b.opacity,
                b.hardness,
                b.sensitivity,
                b.grain,
                b.quality,
                b.smoothing,
                b.flow,
                b.wet,
                b.opacity_pressure,
                b.tilt_shading,
                b.velocity_taper,
                b.scatter,
                b.jitter,
                b.roundness,
                b.angle,
                b.edge_pool,
            )
            .expect("writing to String");
        }
        text
    }

    pub fn decode(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let version = match lines.next()? {
            HEADER => 5,
            "INSOMNIA-BRUSHES-4" => 4,
            "INSOMNIA-BRUSHES-3" => 3,
            "INSOMNIA-BRUSHES-2" => 2,
            "INSOMNIA-BRUSHES-1" => 1,
            _ => return None,
        };
        let mut shelf = Self::default();
        let mut count = 0;
        for (i, line) in lines.enumerate() {
            let recipe = parse_recipe(line, version)?;
            if version == 1 && LEGACY_STARTERS.get(i) == Some(&recipe.name.as_str()) {
                count += 1;
                continue;
            }
            shelf.add(recipe).ok()?;
        }
        if version == 1 && count != LEGACY_STARTERS.len() {
            return None;
        }
        shelf.loaded = true;
        Some(shelf)
    }
}

fn parse_percent(value: Option<&str>, min: u8) -> Option<u8> {
    let parsed: u8 = value?.parse().ok()?;
    (min..=100).contains(&parsed).then_some(parsed)
}

fn parse_recipe(line: &str, version: u8) -> Option<Recipe> {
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
        "Bristle" if version >= 3 => Tip::Bristle,
        "Blender" if version >= 3 => Tip::Blender,
        "Wedge" if version >= 5 => Tip::Wedge,
        "OutlineLock" if version >= 5 => Tip::OutlineLock,
        "ShadeRibbon" if version >= 5 => Tip::ShadeRibbon,
        _ => return None,
    };
    let mut brush = Brush {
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
        smoothing: if version == 1 {
            0
        } else {
            fields.next()?.parse().ok()?
        },
        // Fields absent from older saved recipes keep their historical meaning
        // even when the bundled default brush is tuned.
        flow: 100,
        wet: 0,
        opacity_pressure: 0,
        tilt_shading: 0,
        velocity_taper: 0,
        scatter: 0,
        jitter: 0,
        roundness: 100,
        angle: 0,
        edge_pool: 0,
        ..Brush::default()
    };
    if version >= 3 {
        brush.flow = parse_percent(fields.next(), 1)?;
        brush.wet = parse_percent(fields.next(), 0)?;
        brush.opacity_pressure = parse_percent(fields.next(), 0)?;
        brush.tilt_shading = parse_percent(fields.next(), 0)?;
        brush.velocity_taper = parse_percent(fields.next(), 0)?;
        brush.scatter = parse_percent(fields.next(), 0)?;
        brush.jitter = parse_percent(fields.next(), 0)?;
        if version >= 4 {
            brush.roundness = parse_percent(fields.next(), 15)?;
            let angle: u16 = fields.next()?.parse().ok()?;
            if angle > 180 {
                return None;
            }
            brush.angle = angle;
            if version >= 5 {
                brush.edge_pool = parse_percent(fields.next(), 0)?;
            }
        }
    } else if matches!(tip, Tip::Air | Tip::Wash) {
        brush.opacity_pressure = 70;
    }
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
    assert_eq!(shelf.active().name, "Pencil");
    assert_eq!(shelf.entries().len(), Shelf::default().entries().len() + 1);
    assert_eq!(shelf.entries().last().unwrap().name, "Personal");
}

#[test]
fn v3_brushes_round_trip_pro_dynamics() {
    let mut shelf = Shelf::default();
    let custom = Brush {
        tip: Tip::Bristle,
        diameter: 42,
        opacity: 88,
        flow: 55,
        wet: 68,
        hardness: 74,
        sensitivity: 60,
        opacity_pressure: 45,
        grain: 35,
        tilt_shading: 50,
        velocity_taper: 25,
        scatter: 18,
        jitter: 22,
        roundness: 45,
        angle: 35,
        quality: Quality::Fine,
        smoothing: 30,
        ..Brush::default()
    };
    shelf.add(Recipe::new("My oil", custom).unwrap()).unwrap();
    let decoded = Shelf::decode(&shelf.encode()).unwrap();
    assert_eq!(decoded.entries().last().unwrap().brush, custom);
}

#[test]
fn v5_brushes_round_trip_edge_pool_and_new_tips() {
    let mut shelf = Shelf::default();
    for (name, tip, edge_pool) in [
        ("Custom wedge", Tip::Wedge, 35),
        ("Custom lock", Tip::OutlineLock, 0),
        ("Custom ribbon", Tip::ShadeRibbon, 60),
    ] {
        let brush = Brush {
            tip,
            edge_pool,
            ..Brush::default()
        };
        shelf.add(Recipe::new(name, brush).unwrap()).unwrap();
    }
    let decoded = Shelf::decode(&shelf.encode()).unwrap();
    let tail: Vec<_> = decoded.entries().iter().rev().take(3).collect();
    assert_eq!(tail[2].brush.tip, Tip::Wedge);
    assert_eq!(tail[2].brush.edge_pool, 35);
    assert_eq!(tail[1].brush.tip, Tip::OutlineLock);
    assert_eq!(tail[0].brush.tip, Tip::ShadeRibbon);
    assert_eq!(tail[0].brush.edge_pool, 60);
}
