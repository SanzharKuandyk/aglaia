//! Compile the ordered brush catalog into typed Brush values.
//! Validate the data before emitting Rust. No user text becomes executable syntax.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    ops::RangeInclusive,
};

use super::settings::{Settings, TOOL_DIAMETER};

const TIPS: &[&str] = &[
    "Round",
    "Pencil",
    "Nib",
    "Wash",
    "Rake",
    "Flick",
    "Lock",
    "Silk",
    "Shine",
    "Pastel",
    "Flat",
    "Air",
    "Bristle",
    "Blender",
    "Wedge",
    "OutlineLock",
    "ShadeRibbon",
];
const CATEGORIES: &[&str] = &["Ink", "Pencils", "Dry", "Paint", "Tone", "Hair"];
const QUALITIES: &[&str] = &["Fast", "Balanced", "Fine"];

// Every field is an integer in the Brush struct. Ranges match the editor controls.
const NUMERIC_FIELDS: &[(&str, RangeInclusive<u32>)] = &[
    ("diameter", TOOL_DIAMETER),
    ("opacity", 1..=100),
    ("flow", 1..=100),
    ("wet", 0..=100),
    ("hardness", 0..=100),
    ("sensitivity", 0..=100),
    ("opacity_pressure", 0..=100),
    ("grain", 0..=100),
    ("tilt_shading", 0..=100),
    ("velocity_taper", 0..=100),
    ("scatter", 0..=100),
    ("jitter", 0..=100),
    ("roundness", 15..=100),
    ("angle", 0..=180),
    ("edge_pool", 0..=100),
    ("smoothing", 0..=100),
];

struct Section<'a> {
    name: &'a str,
    body: String,
}

fn sections(text: &str) -> Result<Vec<Section<'_>>, String> {
    let mut sections: Vec<Section<'_>> = Vec::new();
    let mut names = BTreeSet::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            let name = name.trim();
            if name.is_empty() || name.chars().count() > 24 || name.chars().any(char::is_control) {
                return Err(format!("line {}: invalid section name", index + 1));
            }
            if !names.insert(name) {
                return Err(format!("duplicate brush section [{name}]"));
            }
            sections.push(Section {
                name,
                body: String::new(),
            });
        } else {
            let section = sections
                .last_mut()
                .ok_or("expected a [defaults] section first")?;
            section.body.push_str(line);
            section.body.push('\n');
        }
    }
    if sections.first().map(|s| s.name) != Some("defaults") {
        return Err("expected a [defaults] section first".into());
    }
    Ok(sections)
}

fn choice<'a>(
    settings: &mut Settings<'a>,
    key: &str,
    allowed: &'static [&'static str],
    fallback: Option<&'static str>,
) -> Result<&'static str, String> {
    let value = settings
        .take(key)
        .map(|(_, raw)| raw)
        .or(fallback)
        .ok_or_else(|| format!("missing key '{key}'"))?;
    allowed
        .iter()
        .copied()
        .find(|&item| item == value)
        .ok_or_else(|| format!("invalid '{key}', expected {}", allowed.join(", ")))
}

type Numbers = BTreeMap<&'static str, u32>;

fn numbers(settings: &mut Settings<'_>, defaults: Option<&Numbers>) -> Result<Numbers, String> {
    let mut values = Numbers::new();
    for (name, range) in NUMERIC_FIELDS {
        let fallback = defaults.map(|values| values[name]);
        values.insert(*name, settings.number(name, range.clone(), fallback)?);
    }
    Ok(values)
}

fn write_brush(output: &mut String, values: &Numbers, tip: &str, quality: &str, ink: [u8; 4]) {
    writeln!(
        output,
        "Brush {{ tip: Tip::{tip}, quality: Quality::{quality}, ink: {ink:?},"
    )
    .expect("write to String");
    for (field, value) in values {
        writeln!(output, "    {field}: {value},").expect("write to String");
    }
    output.push('}');
}

pub fn compile(text: &str) -> Result<String, String> {
    let sections = sections(text)?;
    let mut fields = Settings::parse(&sections[0].body)?;
    let defaults = numbers(&mut fields, None)?;
    let default_tip = choice(&mut fields, "tip", TIPS, None)?;
    let default_quality = choice(&mut fields, "quality", QUALITIES, None)?;
    let ink = [
        fields.number("ink_r", 0..=255, None)?,
        fields.number("ink_g", 0..=255, None)?,
        fields.number("ink_b", 0..=255, None)?,
        fields.number("ink_a", 0..=255, None)?,
    ];
    fields.finish()?;

    let mut output = String::from("pub(super) const DEFAULT_BRUSH: Brush = ");
    write_brush(&mut output, &defaults, default_tip, default_quality, ink);
    output.push_str(";\nconst PRESETS: &[Preset] = &[\n");
    let mut tips = BTreeSet::new();
    for section in &sections[1..] {
        let result = (|| -> Result<(), String> {
            let mut fields = Settings::parse(&section.body)?;
            let tip = choice(&mut fields, "tip", TIPS, None)?;
            let category = choice(&mut fields, "category", CATEGORIES, None)?;
            let quality = choice(&mut fields, "quality", QUALITIES, Some(default_quality))?;
            let (_, note) = fields
                .take("note")
                .filter(|(_, note)| !note.is_empty())
                .ok_or("missing brush description")?;
            let values = numbers(&mut fields, Some(&defaults))?;
            fields.finish()?;
            tips.insert(tip);
            writeln!(
                output,
                "Preset {{ name: {:?}, note: {note:?}, category: Category::{category}, brush:",
                section.name
            )
            .expect("write to String");
            write_brush(&mut output, &values, tip, quality, ink);
            output.push_str("},\n");
            Ok(())
        })();
        result.map_err(|error| format!("[{}]: {error}", section.name))?;
    }
    for tip in TIPS {
        if !tips.contains(tip) {
            return Err(format!("no starter preset for tip '{tip}'"));
        }
    }
    output.push_str("];\n");
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::compile;

    const INPUT: &str = include_str!("../../../../config/brushes.txt");

    #[test]
    fn valid_catalog_compiles_in_shelf_order() {
        let source = compile(INPUT).unwrap();
        assert!(source.find("name: \"Pencil\"").unwrap() < source.find("name: \"Round\"").unwrap());
        let initial = INPUT
            .lines()
            .find(|line| line.starts_with("diameter = "))
            .unwrap();
        let changed = if initial.ends_with(" = 12") {
            "diameter = 16"
        } else {
            "diameter = 12"
        };
        let changed = INPUT.replacen(initial, changed, 1);
        assert_ne!(compile(&changed).unwrap(), source);
    }

    #[test]
    fn rejects_invalid_catalog_values() {
        let input = INPUT.replace("\r\n", "\n");
        for (key, new) in [
            ("diameter", "diameter = 513"),
            ("roundness", "roundness = 14"),
            ("flow", "flow = 0"),
            ("grain", "grainn = 58"),
            ("grain", "grain = 58\ngrain = 12"),
            ("quality", ""),
        ] {
            let original = input
                .lines()
                .find(|line| line.starts_with(&format!("{key} = ")))
                .unwrap();
            let invalid = input.replacen(original, new, 1);
            assert_ne!(invalid, input);
            assert!(compile(&invalid).is_err(), "accepted {new}");
        }
        for (old, new) in [
            ("tip = Pencil\n", "tip = Pencil; panic!()\n"),
            ("category = Pencils\n", "category = Custom\n"),
            ("[Soft lead]", "[Pencil]"),
        ] {
            let invalid = input.replacen(old, new, 1);
            assert_ne!(invalid, input);
            assert!(compile(&invalid).is_err(), "accepted {new}");
        }
    }
}
