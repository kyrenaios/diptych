//! What the user chose, kept in ~/.config/diptych/settings.json.

use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub palette: String,
    /// The typeface of the interface, and its size in points.
    pub ui: String,
    pub ui_size: f64,
    /// Square corners everywhere, not only for the window.
    pub square: bool,
    pub greek: String,
    pub latin: String,
    pub display: String,
    pub greek_size: f64,
    pub latin_size: f64,
    pub leading: f64,
    /// The widths of the side panes and of the text, in pixels.
    pub library_width: f64,
    pub companion_width: f64,
    pub column: f64,
    /// The share of the text that the original takes.
    pub share: f64,
    /// The size of the dictionary card, at most.
    pub card_width: f64,
    pub card_height: f64,
    pub model: String,
    /// Whether to offer the orchestrator models of agy too.
    pub orchestrators: bool,
    /// The keys of the favorite authors, and the ids of the favorite works.
    pub favorite_authors: Vec<String>,
    pub favorite_works: Vec<String>,
    /// The page read last.
    pub last: String,
}

/// The least and the most of each width.
pub const LIBRARY: (f64, f64) = (180.0, 700.0);
pub const COMPANION: (f64, f64) = (260.0, 1100.0);
pub const COLUMN: (f64, f64) = (420.0, 2600.0);
pub const CARD_WIDTH: (f64, f64) = (300.0, 2000.0);
pub const CARD_HEIGHT: (f64, f64) = (160.0, 2000.0);
pub const SHARE: (f64, f64) = (0.25, 0.75);

impl Default for Settings {
    fn default() -> Self {
        Settings {
            palette: "solarized-dark".into(),
            ui: "Fira Sans".into(),
            ui_size: 10.0,
            square: false,
            greek: "GFS Didot".into(),
            latin: "EB Garamond".into(),
            display: "GFS Nicefore".into(),
            greek_size: 15.0,
            latin_size: 13.5,
            leading: 1.3,
            library_width: 280.0,
            companion_width: 360.0,
            column: 1120.0,
            share: 0.5,
            card_width: 640.0,
            card_height: 600.0,
            model: "gemini-4-hydrogen-low".into(),
            orchestrators: false,
            favorite_authors: Vec::new(),
            favorite_works: Vec::new(),
            last: "urn:cts:greekLit:tlg0012.tlg001.humanitext-grc2:1.1-1.69".into(),
        }
    }
}

fn path() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"))
        .join("diptych/settings.json")
}

impl Settings {
    pub fn from_json(v: &Value) -> Settings {
        let d = Settings::default();
        let text = |key: &str, or: String| v[key].as_str().map_or(or, String::from);
        let number = |key: &str, or: f64, low: f64, high: f64| v[key].as_f64().map_or(or, |n| n.clamp(low, high));
        let list = |key: &str| -> Vec<String> {
            v[key].as_array().into_iter().flatten().filter_map(|s| s.as_str().map(String::from)).collect()
        };
        Settings {
            palette: text("palette", d.palette),
            ui: text("ui", d.ui),
            ui_size: number("ui_size", d.ui_size, 6.0, 24.0),
            square: v["square"].as_bool().unwrap_or(d.square),
            greek: text("greek", d.greek),
            latin: text("latin", d.latin),
            display: text("display", d.display),
            greek_size: number("greek_size", d.greek_size, 6.0, 48.0),
            latin_size: number("latin_size", d.latin_size, 6.0, 48.0),
            leading: number("leading", d.leading, 1.0, 2.5),
            library_width: number("library_width", d.library_width, LIBRARY.0, LIBRARY.1),
            companion_width: number("companion_width", d.companion_width, COMPANION.0, COMPANION.1),
            column: number("column", d.column, COLUMN.0, COLUMN.1),
            share: number("share", d.share, SHARE.0, SHARE.1),
            card_width: number("card_width", d.card_width, CARD_WIDTH.0, CARD_WIDTH.1),
            card_height: number("card_height", d.card_height, CARD_HEIGHT.0, CARD_HEIGHT.1),
            model: text("model", d.model),
            orchestrators: v["orchestrators"].as_bool().unwrap_or(d.orchestrators),
            favorite_authors: list("favorite_authors"),
            favorite_works: list("favorite_works"),
            last: text("last", d.last),
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "palette": self.palette, "ui": self.ui, "ui_size": self.ui_size,
            "square": self.square, "greek": self.greek, "latin": self.latin,
            "display": self.display, "greek_size": self.greek_size,
            "latin_size": self.latin_size, "leading": self.leading,
            "library_width": self.library_width, "companion_width": self.companion_width,
            "column": self.column, "share": self.share,
            "card_width": self.card_width, "card_height": self.card_height,
            "model": self.model, "orchestrators": self.orchestrators, "last": self.last,
            "favorite_authors": self.favorite_authors, "favorite_works": self.favorite_works,
        })
    }

    /// Add to a list of favorites, or take away. Whether it is there now.
    pub fn toggle(list: &mut Vec<String>, key: &str) -> bool {
        let before = list.len();
        list.retain(|k| k != key);
        let added = list.len() == before;
        if added {
            list.push(key.into());
        }
        added
    }

    pub fn load() -> Settings {
        let text = std::fs::read_to_string(path()).unwrap_or_default();
        Settings::from_json(&serde_json::from_str(&text).unwrap_or_default())
    }

    pub fn save(&self) {
        let path = path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let text = serde_json::to_string_pretty(&self.to_json()).unwrap_or_default();
        if let Err(e) = std::fs::write(&path, text) {
            eprintln!("diptych: {}: {e}", path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_favorite_comes_and_goes() {
        let mut list = vec!["x".to_string()];
        assert!(Settings::toggle(&mut list, "y"));
        assert!(!Settings::toggle(&mut list, "x"));
        assert_eq!(list, ["y"]);
    }

    #[test]
    fn settings_survive_a_round_trip_and_bad_values() {
        let s = Settings { greek: "GFS Porson".into(), greek_size: 20.0, favorite_works: vec!["a.b".into()], ..Default::default() };
        assert_eq!(Settings::from_json(&s.to_json()), s);
        assert_eq!(Settings::from_json(&Value::Null), Settings::default());
        assert_eq!(Settings::from_json(&json!({"greek_size": 900})).greek_size, 48.0);
        assert_eq!(Settings::from_json(&json!({"share": 7, "column": -1})).share, SHARE.1);
        assert_eq!(Settings::from_json(&json!({"share": 7, "column": -1})).column, COLUMN.0);
    }
}
