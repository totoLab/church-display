//! Settings: global themes, which theme each kind of content uses by default, and the output monitor.
//!
//! Themes are global (they style whole content, never one slide or one song). A songbook or the Bible can have its own
//! default theme; everything else uses the global default. Saved as one JSON value in the library's `meta` table.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub id: String,
    pub name: String,
    /// "sans" | "serif" | "condensed" (system font stacks, nothing downloaded).
    pub font: String,
    /// Text size in % of the automatic size.
    pub size: u16,
    pub color: String,
    pub shadow: bool,
    pub bg_color: String,
    /// Asset hash of the background image; "" = solid colour only.
    pub bg_image: String,
    /// Image effects (CSS filters on the background image only).
    pub blur: u8,
    /// 100 = unchanged, lower darkens, higher brightens.
    pub brightness: u16,
    pub tint: String,
    /// 0 = no tint.
    pub tint_strength: u8,
    /// Asset hash of the logo shown by the Logo button; "" = the app name as text.
    pub logo: String,
    /// Show the reference (Bible verse, or song number, title and songbook) on screen.
    pub ref_show: bool,
    /// Reference strip, fixed at an edge of the screen: "bottom" | "top".
    pub ref_position: String,
    /// "center" | "left" | "right".
    pub ref_align: String,
    /// Reference size in % of its default (4.5% of the screen height).
    pub ref_size: u16,
}

impl Default for Theme {
    fn default() -> Self {
        Theme {
            id: "default".into(),
            name: "Predefinito".into(),
            font: "sans".into(),
            size: 100,
            color: "#ffffff".into(),
            shadow: true,
            bg_color: "#000000".into(),
            bg_image: String::new(),
            blur: 0,
            brightness: 100,
            tint: "#000000".into(),
            tint_strength: 0,
            logo: String::new(),
            ref_show: true,
            ref_position: "bottom".into(),
            ref_align: "center".into(),
            ref_size: 100,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub themes: Vec<Theme>,
    /// Theme for content without its own default.
    pub default_theme: String,
    /// "" = use the global default.
    pub bible_theme: String,
    /// Songbook name → theme id.
    pub book_themes: BTreeMap<String, String>,
    /// Monitor name for the projector; "" = automatic (first monitor the operator window is not on).
    pub output_monitor: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { themes: vec![Theme::default()], default_theme: "default".into(), bible_theme: String::new(), book_themes: BTreeMap::new(), output_monitor: String::new() }
    }
}

const FONTS: [&str; 3] = ["sans", "serif", "condensed"];

fn hex_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn asset_ref(s: &str) -> bool {
    s.is_empty() || (s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit()))
}

impl Settings {
    /// Reject anything the projector can't render safely (values end up in CSS), and drop dangling references.
    pub fn validated(mut self) -> Result<Self, String> {
        if self.themes.is_empty() {
            return Err("serve almeno un tema".into());
        }
        let mut seen = std::collections::HashSet::new();
        for t in &mut self.themes {
            if t.id.is_empty() || !t.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') || !seen.insert(t.id.clone()) {
                return Err(format!("id del tema non valido: {:?}", t.id));
            }
            if ![&t.color, &t.bg_color, &t.tint].iter().all(|c| hex_color(c)) || !asset_ref(&t.bg_image) || !asset_ref(&t.logo) {
                return Err(format!("valori non validi nel tema {:?}", t.name));
            }
            if !FONTS.contains(&t.font.as_str()) {
                t.font = "sans".into();
            }
            t.name = t.name.trim().to_string();
            if t.name.is_empty() {
                t.name = "Tema".into();
            }
            if !["bottom", "top"].contains(&t.ref_position.as_str()) {
                t.ref_position = "bottom".into();
            }
            if !["center", "left", "right"].contains(&t.ref_align.as_str()) {
                t.ref_align = "center".into();
            }
            t.ref_size = t.ref_size.clamp(50, 200);
            t.size = t.size.clamp(50, 200);
            t.blur = t.blur.min(40);
            t.brightness = t.brightness.clamp(20, 200);
            t.tint_strength = t.tint_strength.min(100);
        }
        let exists = |id: &str| self.themes.iter().any(|t| t.id == id);
        if !exists(&self.default_theme) {
            self.default_theme = self.themes[0].id.clone();
        }
        if !exists(&self.bible_theme) {
            self.bible_theme.clear();
        }
        let ids: Vec<String> = self.themes.iter().map(|t| t.id.clone()).collect();
        self.book_themes.retain(|_, id| ids.contains(id));
        Ok(self)
    }

    fn by_id(&self, id: &str) -> Option<&Theme> {
        self.themes.iter().find(|t| t.id == id)
    }

    /// The theme for content: an explicit live choice, else the songbook's or Bible's default, else the global default.
    pub fn theme_for(&self, kind: &str, book: &str, chosen: Option<&str>) -> Theme {
        let own = match kind {
            "song" => self.book_themes.get(book).map(String::as_str),
            "bible" => Some(self.bible_theme.as_str()),
            _ => None,
        };
        [chosen, own, Some(self.default_theme.as_str())]
            .into_iter()
            .flatten()
            .find_map(|id| self.by_id(id))
            .or(self.themes.first())
            .cloned()
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme(id: &str) -> Theme {
        Theme { id: id.into(), name: id.into(), ..Theme::default() }
    }

    #[test]
    fn defaults_resolve_per_songbook_bible_and_global() {
        let mut s = Settings { themes: vec![theme("a"), theme("b"), theme("c")], default_theme: "a".into(), bible_theme: "c".into(), ..Settings::default() };
        s.book_themes.insert("Libro B".into(), "b".into());
        assert_eq!(s.theme_for("song", "Libro A", None).id, "a"); // no songbook default → global
        assert_eq!(s.theme_for("song", "Libro B", None).id, "b");
        assert_eq!(s.theme_for("bible", "", None).id, "c");
        assert_eq!(s.theme_for("song", "Libro B", Some("c")).id, "c"); // live choice wins
        assert_eq!(s.theme_for("song", "Libro B", Some("gone")).id, "b"); // deleted live choice falls back
        assert_eq!(s.theme_for("", "", None).id, "a");
    }

    #[test]
    fn validation_clamps_and_drops_dangling_defaults() {
        let mut s = Settings { themes: vec![Theme { size: 900, blur: 255, ref_size: 5, ref_position: "middle".into(), ref_align: "x;".into(), ..theme("a") }], default_theme: "gone".into(), bible_theme: "gone".into(), ..Settings::default() };
        s.book_themes.insert("L".into(), "gone".into());
        let v = s.validated().unwrap();
        assert_eq!((v.themes[0].size, v.themes[0].blur), (200, 40));
        assert_eq!((v.themes[0].ref_size, v.themes[0].ref_position.as_str(), v.themes[0].ref_align.as_str()), (50, "bottom", "center"));
        assert_eq!((v.default_theme.as_str(), v.bible_theme.as_str()), ("a", ""));
        assert!(v.book_themes.is_empty());

        let bad = |t: Theme| Settings { themes: vec![t], ..Settings::default() }.validated().is_err();
        assert!(bad(Theme { color: "red; background: url(x)".into(), ..theme("a") }));
        assert!(bad(Theme { bg_image: "../../etc/passwd".into(), ..theme("a") }));
        assert!(bad(theme("a b")));
        assert!(Settings { themes: vec![], ..Settings::default() }.validated().is_err());
        assert!(Settings { themes: vec![theme("a"), theme("a")], ..Settings::default() }.validated().is_err());
    }
}
