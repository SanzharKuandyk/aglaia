//! Compile localized `key = value` text catalogs into typed `&'static str` constants.
//! Validate syntax, identifiers, escapes and `{placeholder}` markers before emitting Rust.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

pub fn compile(text: &str) -> Result<String, String> {
    let sections = parse(text)?;
    let mut out = String::new();
    for (section, entries) in sections {
        writeln!(out, "pub mod {section} {{").expect("write to String");
        for (key, value) in entries {
            let ident = key.to_ascii_uppercase();
            writeln!(out, "    pub const {ident}: &str = {value:?};").expect("write to String");
        }
        writeln!(out, "}}\n").expect("write to String");
    }
    Ok(out)
}

fn is_valid_ident(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some('a'..='z'))
        && chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
}

fn validate_placeholders(value: &str, context: &str) -> Result<(), String> {
    let mut chars = value.char_indices();
    while let Some((_, ch)) = chars.next() {
        match ch {
            '{' => {
                let mut name = String::new();
                let mut closed = false;
                for (_, inner) in chars.by_ref() {
                    if inner == '}' {
                        closed = true;
                        break;
                    }
                    if !(inner.is_ascii_alphanumeric() || inner == '_') {
                        return Err(format!(
                            "{context}: invalid placeholder character '{inner}'"
                        ));
                    }
                    name.push(inner);
                }
                if !closed || name.is_empty() {
                    return Err(format!("{context}: malformed placeholder in value"));
                }
            }
            '}' => return Err(format!("{context}: unmatched '}}' in value")),
            _ => {}
        }
    }
    Ok(())
}

fn unescape(raw: &str, context: &str) -> Result<String, String> {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('\\') => out.push('\\'),
                Some(other) => return Err(format!("{context}: unknown escape '\\{other}'")),
                None => return Err(format!("{context}: trailing backslash")),
            }
        } else if ch.is_control() {
            return Err(format!("{context}: unescaped control character"));
        } else {
            out.push(ch);
        }
    }
    Ok(out)
}

type Sections<'a> = BTreeMap<&'a str, Vec<(&'a str, String)>>;

fn parse(text: &str) -> Result<Sections<'_>, String> {
    let mut sections: BTreeMap<&str, Vec<(&str, String)>> = BTreeMap::new();
    let mut seen_keys: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut current: Option<&str> = None;

    for (index, raw_line) in text.lines().enumerate() {
        let line_no = index + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            let name = name.trim();
            if !is_valid_ident(name) {
                return Err(format!("line {line_no}: invalid section [{name}]"));
            }
            current = Some(name);
            sections.entry(name).or_default();
            seen_keys.entry(name).or_default();
            continue;
        }
        let Some(section) = current else {
            return Err(format!(
                "line {line_no}: expected a [section] header before entries"
            ));
        };
        let Some((key, raw_value)) = line.split_once('=') else {
            return Err(format!("line {line_no}: expected key = value"));
        };
        let key = key.trim();
        if !is_valid_ident(key) {
            return Err(format!(
                "line {line_no}: invalid key '{key}' in [{section}]"
            ));
        }
        if !seen_keys.get_mut(section).unwrap().insert(key) {
            return Err(format!(
                "line {line_no}: duplicate key '{key}' in [{section}]"
            ));
        }
        let context = format!("line {line_no} ([{section}].{key})");
        let value = unescape(raw_value.trim(), &context)?;
        if value.is_empty() {
            return Err(format!("{context}: empty value"));
        }
        validate_placeholders(&value, &context)?;
        sections.get_mut(section).unwrap().push((key, value));
    }

    if sections.is_empty() {
        return Err("text catalog is empty".into());
    }
    Ok(sections)
}

#[cfg(test)]
mod tests {
    use super::compile;

    const EN: &str = include_str!("../../resources/en/ui.txt");

    #[test]
    fn english_catalog_compiles_cleanly() {
        let code = compile(EN).unwrap();
        assert!(code.contains("pub mod cookbook"));
        assert!(code.contains("pub mod color_sheet"));
        assert!(code.contains("pub mod brush_tip"));
    }

    #[test]
    fn preserves_hash_colors_and_escapes() {
        let code = compile("[color]\nplaceholder = #RRGGBB\ntip = Line 1\\nLine 2").unwrap();
        assert!(code.contains("\"#RRGGBB\""));
        assert!(code.contains("\"Line 1\\nLine 2\""));
    }

    #[test]
    fn rejects_invalid_sections_duplicates_escapes_and_placeholders() {
        for bad in [
            "key = value",
            "[Bad]\nkey = value",
            "[ok]\nkey = one\nkey = two",
            "[ok]\nkey = ",
            "[ok]\nkey = bad \\q escape",
            "[ok]\nkey = unclosed {name",
            "[ok]\nkey = stray } brace",
            "[ok]\nkey = {bad-name}",
        ] {
            assert!(compile(bad).is_err(), "expected error for:\n{bad}");
        }
    }
}
