//! Material Design Icons by name. A stored button names its icon as `mdi2b-brain`: the
//! prefix, the icon's first letter, and the icon's name.

use std::sync::OnceLock;

const TABLE: &str = include_str!("../assets/icons.txt");

pub const FALLBACK: &str = "mdi2r-robot";

struct Icon {
    name: String,
    glyph: char,
}

fn catalog() -> &'static [Icon] {
    static CATALOG: OnceLock<Vec<Icon>> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let mut icons: Vec<Icon> = TABLE
            .lines()
            .filter_map(|line| {
                let (short, code) = line.split_once(' ')?;
                let glyph = char::from_u32(u32::from_str_radix(code, 16).ok()?)?;
                let initial = short.chars().next()?;
                Some(Icon {
                    name: format!("mdi2{initial}-{short}"),
                    glyph,
                })
            })
            .collect();
        icons.sort_by(|a, b| a.name.cmp(&b.name));
        icons
    })
}

fn find(name: &str) -> Option<&'static Icon> {
    let icons = catalog();
    icons
        .binary_search_by(|icon| icon.name.as_str().cmp(name))
        .ok()
        .map(|at| &icons[at])
}

pub fn exists(name: &str) -> bool {
    find(name).is_some()
}

/// The character of the icon font, falling back to the robot.
pub fn glyph(name: &str) -> char {
    find(name)
        .or_else(|| find(FALLBACK))
        .map_or('?', |icon| icon.glyph)
}

/// Names containing the query, all of them for an empty one.
pub fn search(query: &str) -> impl Iterator<Item = &'static str> {
    let needle = query.trim().to_lowercase();
    catalog()
        .iter()
        .filter(move |icon| icon.name.contains(&needle))
        .map(|icon| icon.name.as_str())
}

/// The name without its prefix, as shown in a tooltip.
pub fn display_name(name: &str) -> &str {
    name.split_once('-').map_or(name, |(_, rest)| rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_an_icon_by_its_stored_name() {
        assert!(exists("mdi2b-brain"));
        assert!(exists(FALLBACK));
        assert!(!exists("mdi2x-nothing-like-this"));
        assert_eq!(glyph("mdi2x-nothing-like-this"), glyph(FALLBACK));
        assert_ne!(glyph("mdi2b-brain"), glyph(FALLBACK));
    }

    #[test]
    fn searches_and_names() {
        assert!(search("arrow-collapse").any(|name| name == "mdi2a-arrow-collapse-vertical"));
        assert_eq!(search("").count(), search("  ").count());
        assert!(search("").count() > 5000);
        assert_eq!(display_name("mdi2a-arrow-up"), "arrow-up");
    }
}
