//! Compiled UI text catalog generated from `resources/en/ui.txt` by `build.rs`.
//! Static lookups return `&'static str` with zero allocation; `fmt` handles
//! named `{placeholder}` substitution so translations can reorder words freely.

include!(concat!(env!("OUT_DIR"), "/text.rs"));

#[cfg(test)]
#[path = "text_catalog.rs"]
mod catalog;

/// Replace `{name}` placeholders in `template` using the supplied key-value pairs.
pub fn fmt(template: &str, args: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find('}') else {
            out.push_str(&rest[open..]);
            return out;
        };
        let key = &after_open[..close];
        if let Some((_, value)) = args.iter().find(|(name, _)| *name == key) {
            out.push_str(value);
        } else {
            out.push('{');
            out.push_str(key);
            out.push('}');
        }
        rest = &after_open[close + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::fmt;

    #[test]
    fn fmt_replaces_and_reorders_named_placeholders() {
        assert_eq!(
            fmt(
                "{count} items in {name}",
                &[("name", "Hair"), ("count", "3")]
            ),
            "3 items in Hair"
        );
        assert_eq!(fmt("Plain text", &[]), "Plain text");
        assert_eq!(
            fmt("Keep {unknown} intact", &[("other", "x")]),
            "Keep {unknown} intact"
        );
    }
}
