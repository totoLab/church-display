//! Settings: global themes, which theme each kind of content uses by default, and the output monitor.
//!
//! Themes are global (they style whole content, never one slide or one song). A songbook, the Bible or PDFs can have their own
//! default theme; everything else uses the global default. Saved as one JSON value in the library's `meta` table.
use crate::live::Kind;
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
    /// "light" | "normal" | "bold".
    pub weight: String,
    pub italic: bool,
    pub uppercase: bool,
    /// Outline around the letters, in 1/100 em; 0 = none.
    pub outline: u8,
    pub outline_color: String,
    pub shadow: bool,
    pub shadow_color: String,
    /// 0–100 %.
    pub shadow_opacity: u8,
    /// Blur and downward distance of the shadow, in 1/100 em.
    pub shadow_blur: u8,
    pub shadow_distance: u8,
    /// Text block: "center" | "left" | "right", and "middle" | "top" | "bottom".
    pub align: String,
    pub valign: String,
    /// Line spacing in % of the default (1.3).
    pub line_height: u16,
    /// Letter spacing in 1/100 em (may be negative).
    pub letter_spacing: i8,
    /// A coloured band behind the text, for readability on busy images.
    pub band: bool,
    pub band_color: String,
    /// 0–100 %.
    pub band_opacity: u8,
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
    /// Legacy: logos used to belong to themes. Only read once, to fill the logo list (see `Settings::migrate_logos`).
    pub logo: String,
    pub logo_full: bool,
    pub logo_plain: bool,
    /// Show the reference (Bible verse, or song number, title and songbook) on screen.
    pub ref_show: bool,
    /// Reference strip, fixed at an edge of the screen: "bottom" | "top".
    pub ref_position: String,
    /// "center" | "left" | "right".
    pub ref_align: String,
    /// Reference size in % of its default (4.5% of the screen height).
    pub ref_size: u16,
    /// How the projector changes slide: "fade" (crossfade) | "rise" (fade in from slightly below) | "none" (cut).
    pub transition: String,
    /// Transition length in milliseconds.
    pub transition_ms: u16,
}

impl Default for Theme {
    fn default() -> Self {
        Theme {
            id: "default".into(),
            name: "Predefinito".into(),
            font: "sans".into(),
            size: 100,
            color: "#ffffff".into(),
            weight: "bold".into(),
            italic: false,
            uppercase: false,
            outline: 0,
            outline_color: "#000000".into(),
            shadow: true,
            shadow_color: "#000000".into(),
            shadow_opacity: 75,
            shadow_blur: 15,
            shadow_distance: 4,
            align: "center".into(),
            valign: "middle".into(),
            line_height: 100,
            letter_spacing: 0,
            band: false,
            band_color: "#000000".into(),
            band_opacity: 50,
            bg_color: "#000000".into(),
            bg_image: String::new(),
            blur: 0,
            brightness: 100,
            tint: "#000000".into(),
            tint_strength: 0,
            logo: String::new(),
            logo_full: false,
            logo_plain: false,
            ref_show: true,
            ref_position: "bottom".into(),
            ref_align: "center".into(),
            ref_size: 100,
            transition: "fade".into(),
            transition_ms: 400,
        }
    }
}

/// A logo for the Logo button. The library keeps a list; one is active.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Logo {
    pub id: String,
    pub name: String,
    /// Asset hash of the image.
    pub image: String,
    /// The image fills the screen (never cropped) instead of sitting inside a margin.
    pub full: bool,
    /// Plain black behind the logo (default); off = the default theme's background.
    pub plain: bool,
}

impl Default for Logo {
    fn default() -> Self {
        Logo { id: String::new(), name: String::new(), image: String::new(), full: false, plain: true }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub themes: Vec<Theme>,
    /// Logos for the Logo button (synced with the defaults), and the one in use on this PC (per PC, like the monitor;
    /// picked from the Logo button); "" = none (the Logo screen is plain black).
    pub logos: Vec<Logo>,
    pub active_logo: String,
    /// Theme for content without its own default.
    pub default_theme: String,
    /// "" = use the global default.
    pub bible_theme: String,
    /// "" = use the global default.
    pub pdf_theme: String,
    /// Songbook name → theme id.
    pub book_themes: BTreeMap<String, String>,
    /// Songbook name → colour (#rrggbb); a songbook without one gets an automatic colour in the UI.
    #[serde(default)]
    pub book_colors: BTreeMap<String, String>,
    /// Monitor name for the projector; "" = automatic (first monitor the operator window is not on).
    pub output_monitor: String,
    /// What the projector shows at startup: "blank" | "logo" | "theme" (theme background). Per PC, like the monitor.
    pub startup_screen: String,
    /// A pick (operator window or phone) opens as a preview, off air, until a slide is chosen. Per PC, like the monitor.
    pub preview: bool,
    /// Phones may use this PC as a remote. Per PC.
    pub remote: bool,
    /// Look for a new version on its own. Per PC.
    pub update_auto: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { themes: vec![Theme::default()], logos: vec![], active_logo: String::new(), default_theme: "default".into(), bible_theme: String::new(), pdf_theme: String::new(), book_themes: BTreeMap::new(), book_colors: BTreeMap::new(), output_monitor: String::new(), startup_screen: "blank".into(), preview: false, remote: true, update_auto: true }
    }
}

const FONTS: [&str; 3] = ["sans", "serif", "condensed"];

fn hex_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn asset_ref(s: &str) -> bool {
    s.is_empty() || crate::util::is_hash(s)
}

/// Theme and logo ids end up in CSS and URLs.
fn valid_id(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// The synced part of the settings: which theme each kind of content uses, songbook colours and the logo list.
/// The output monitor and the other per-PC fields stay out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Defaults {
    pub default_theme: String,
    pub bible_theme: String,
    /// Missing in changes logged by older versions.
    #[serde(default)]
    pub pdf_theme: String,
    pub book_themes: BTreeMap<String, String>,
    /// Missing in changes logged by older versions.
    #[serde(default)]
    pub book_colors: BTreeMap<String, String>,
    /// The logo list travels with the defaults (which one is active stays per PC). `None` in changes logged by older versions.
    #[serde(default)]
    pub logos: Option<Vec<Logo>>,
}

impl Defaults {
    pub fn of(s: &Settings) -> Self {
        Defaults { default_theme: s.default_theme.clone(), bible_theme: s.bible_theme.clone(), pdf_theme: s.pdf_theme.clone(), book_themes: s.book_themes.clone(), book_colors: s.book_colors.clone(), logos: Some(s.logos.clone()) }
    }

    /// Put these defaults into `s`. Changes logged before the logo list have none: `s` keeps its own.
    pub fn apply_to(self, s: &mut Settings) {
        (s.default_theme, s.bible_theme, s.pdf_theme, s.book_themes, s.book_colors) = (self.default_theme, self.bible_theme, self.pdf_theme, self.book_themes, self.book_colors);
        if let Some(logos) = self.logos {
            s.logos = logos;
        }
    }
}

/// Apply what the screen changed in a name → value map (`base` → `mine`) on top of `now`.
fn rebase_map(now: &mut BTreeMap<String, String>, base: &BTreeMap<String, String>, mine: &BTreeMap<String, String>) {
    for k in base.keys().chain(mine.keys()) {
        match (base.get(k), mine.get(k)) {
            (b, m) if b == m => {}
            (_, Some(m)) => _ = now.insert(k.clone(), m.clone()),
            (_, None) => _ = now.remove(k),
        }
    }
}

impl Settings {
    /// Reject anything the projector can't render safely (values end up in CSS), and drop dangling references.
    pub fn validated(mut self) -> Result<Self, String> {
        if self.themes.is_empty() {
            return Err("serve almeno un tema".into());
        }
        let mut seen = std::collections::HashSet::new();
        for t in &mut self.themes {
            if !valid_id(&t.id) || !seen.insert(t.id.clone()) {
                return Err(format!("id del tema non valido: {:?}", t.id));
            }
            if ![&t.color, &t.bg_color, &t.tint, &t.outline_color, &t.shadow_color, &t.band_color].iter().all(|c| hex_color(c)) || !asset_ref(&t.bg_image) || !asset_ref(&t.logo) {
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
            let pick = |v: &mut String, ok: &[&str]| {
                if !ok.contains(&v.as_str()) {
                    *v = ok[0].into();
                }
            };
            pick(&mut t.weight, &["bold", "normal", "light"]);
            pick(&mut t.align, &["center", "left", "right"]);
            pick(&mut t.valign, &["middle", "top", "bottom"]);
            pick(&mut t.transition, &["fade", "rise", "none"]);
            t.transition_ms = t.transition_ms.clamp(100, 2000);
            t.outline = t.outline.min(15);
            t.shadow_opacity = t.shadow_opacity.min(100);
            t.shadow_blur = t.shadow_blur.min(50);
            t.shadow_distance = t.shadow_distance.min(30);
            t.line_height = t.line_height.clamp(70, 200);
            t.letter_spacing = t.letter_spacing.clamp(-5, 30);
            t.band_opacity = t.band_opacity.min(100);
            t.ref_size = t.ref_size.clamp(50, 200);
            t.size = t.size.clamp(50, 200);
            t.blur = t.blur.min(40);
            t.brightness = t.brightness.clamp(20, 200);
            t.tint_strength = t.tint_strength.min(100);
        }
        let mut ids = std::collections::HashSet::new();
        for l in &mut self.logos {
            if !valid_id(&l.id) || !ids.insert(l.id.clone()) || l.image.is_empty() || !asset_ref(&l.image) {
                return Err(format!("logo non valido: {:?}", l.name));
            }
            l.name = l.name.trim().to_string();
            if l.name.is_empty() {
                l.name = "Logo".into();
            }
        }
        // A logo in use that isn't in the list (deleted on another PC, or the list being rebuilt after «discard») is kept:
        // it is per PC, and shows as no logo (`active_logo()`) until the list has it again.
        if !["blank", "logo", "theme"].contains(&self.startup_screen.as_str()) {
            self.startup_screen = "blank".into();
        }
        let exists = |id: &str| self.themes.iter().any(|t| t.id == id);
        if !exists(&self.default_theme) {
            self.default_theme = self.themes[0].id.clone();
        }
        if !exists(&self.bible_theme) {
            self.bible_theme.clear();
        }
        if !exists(&self.pdf_theme) {
            self.pdf_theme.clear();
        }
        let ids: Vec<String> = self.themes.iter().map(|t| t.id.clone()).collect();
        self.book_themes.retain(|_, id| ids.contains(id));
        self.book_colors.retain(|_, c| hex_color(c));
        Ok(self)
    }

    /// What the Settings screen changed (`mine` against the `base` it started from), applied on top of `self`, the
    /// current settings. Changes merged from other PCs while the screen was open survive, unless the screen changed the
    /// same theme or the same field (then the screen's edit is the newer one and wins).
    pub fn rebased(&self, base: &Settings, mine: &Settings) -> Settings {
        let mut s = self.clone();
        let find = |v: &[Theme], id: &str| v.iter().find(|t| t.id == id).cloned();
        let ids: std::collections::BTreeSet<_> = base.themes.iter().chain(&mine.themes).map(|t| t.id.clone()).collect();
        for id in ids {
            let (b, m) = (find(&base.themes, &id), find(&mine.themes, &id));
            if b == m {
                continue;
            }
            match m {
                Some(t) => match s.themes.iter_mut().find(|x| x.id == id) {
                    Some(x) => *x = t,
                    None => s.themes.push(t),
                },
                None => s.themes.retain(|x| x.id != id),
            }
        }
        let ids: std::collections::BTreeSet<_> = base.logos.iter().chain(&mine.logos).map(|l| l.id.clone()).collect();
        for id in ids {
            let (b, m) = (base.logos.iter().find(|l| l.id == id), mine.logos.iter().find(|l| l.id == id));
            if b == m {
                continue;
            }
            match (m, s.logos.iter_mut().find(|x| x.id == id)) {
                (Some(l), Some(x)) => *x = l.clone(),
                (Some(l), None) => s.logos.push(l.clone()),
                (None, _) => s.logos.retain(|x| x.id != id),
            }
        }
        for (field, b, m) in [(&mut s.active_logo, &base.active_logo, &mine.active_logo), (&mut s.default_theme, &base.default_theme, &mine.default_theme), (&mut s.bible_theme, &base.bible_theme, &mine.bible_theme), (&mut s.pdf_theme, &base.pdf_theme, &mine.pdf_theme), (&mut s.output_monitor, &base.output_monitor, &mine.output_monitor), (&mut s.startup_screen, &base.startup_screen, &mine.startup_screen)] {
            if b != m {
                *field = m.clone();
            }
        }
        if base.preview != mine.preview {
            s.preview = mine.preview;
        }
        if base.remote != mine.remote {
            s.remote = mine.remote;
        }
        if base.update_auto != mine.update_auto {
            s.update_auto = mine.update_auto;
        }
        rebase_map(&mut s.book_themes, &base.book_themes, &mine.book_themes);
        rebase_map(&mut s.book_colors, &base.book_colors, &mine.book_colors);
        s
    }

    /// Libraries from before the logo list: each theme's logo becomes a list entry (same image and switches = one entry),
    /// and the default theme's is the active one. Ids come from the content, so every PC that migrates gets the same list.
    /// Returns whether it filled the list.
    pub fn migrate_logos(&mut self) -> bool {
        if !self.logos.is_empty() {
            return false;
        }
        for t in self.themes.iter().filter(|t| !t.logo.is_empty()) {
            let id = format!("{}-{}{}", &t.logo[..8], t.logo_full as u8, t.logo_plain as u8);
            if !self.logos.iter().any(|l| l.id == id) {
                self.logos.push(Logo { id: id.clone(), name: t.name.clone(), image: t.logo.clone(), full: t.logo_full, plain: t.logo_plain });
            }
            if t.id == self.default_theme {
                self.active_logo = id;
            }
        }
        !self.logos.is_empty()
    }

    pub fn active_logo(&self) -> Option<&Logo> {
        self.logos.iter().find(|l| l.id == self.active_logo)
    }

    fn by_id(&self, id: &str) -> Option<&Theme> {
        self.themes.iter().find(|t| t.id == id)
    }

    /// The theme for content: an explicit live choice, else the songbook's, Bible's or PDF default, else the global default.
    pub fn theme_for(&self, kind: Kind, book: &str, chosen: Option<&str>) -> Theme {
        let own = match kind {
            Kind::Song => self.book_themes.get(book).map(String::as_str),
            Kind::Bible => Some(self.bible_theme.as_str()),
            Kind::Pdf | Kind::Video => Some(self.pdf_theme.as_str()), // «File» in Settings; the field keeps its synced name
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
    fn defaults_round_trip() {
        let mut s = Settings { default_theme: "b".into(), pdf_theme: "c".into(), logos: vec![Logo { id: "l".into(), image: "a".repeat(64), ..Logo::default() }], ..Settings::default() };
        s.book_colors.insert("L".into(), "#336699".into());
        let mut t = Settings::default();
        Defaults::of(&s).apply_to(&mut t);
        assert_eq!(Defaults::of(&t), Defaults::of(&s));
        Defaults { logos: None, ..Defaults::of(&Settings::default()) }.apply_to(&mut t);
        assert_eq!(t.logos.len(), 1); // an older change has no logo list: this PC's stays
    }

    #[test]
    fn pdf_theme_falls_back_to_default() {
        let mut s = Settings { themes: vec![theme("a"), theme("b")], default_theme: "a".into(), ..Settings::default() };
        assert_eq!(s.theme_for(Kind::Pdf, "", None).id, "a");
        s.pdf_theme = "b".into();
        assert_eq!(s.theme_for(Kind::Pdf, "", None).id, "b");
        assert_eq!(s.theme_for(Kind::Video, "", None).id, "b");
    }

    #[test]
    fn rebased_keeps_what_sync_brought_in_meanwhile() {
        let base = Settings { themes: vec![theme("a"), theme("b")], default_theme: "a".into(), ..Settings::default() };
        // While the screen was open, sync changed "b", added "c" and set a Bible theme.
        let mut now = base.clone();
        now.themes[1].size = 150;
        now.themes.push(theme("c"));
        now.bible_theme = "c".into();
        // The screen only renamed "a" and gave a songbook a theme.
        let mut mine = base.clone();
        mine.themes[0].name = "Nuovo nome".into();
        mine.book_themes.insert("Libro".into(), "a".into());
        mine.book_colors.insert("Libro".into(), "#336699".into());

        let s = now.rebased(&base, &mine);
        assert_eq!(s.themes.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
        assert_eq!((s.themes[0].name.as_str(), s.themes[1].size), ("Nuovo nome", 150));
        assert_eq!((s.bible_theme.as_str(), s.book_themes["Libro"].as_str()), ("c", "a"));
        assert_eq!(s.book_colors["Libro"], "#336699");

        // Deleting on the screen deletes; a theme sync changed but the screen didn't touch stays as sync left it.
        let mut mine = base.clone();
        mine.themes.remove(0);
        mine.default_theme = "b".into();
        let s = now.rebased(&base, &mine);
        assert_eq!((s.themes.len(), s.default_theme.as_str(), s.themes[0].size), (2, "b", 150));
    }

    #[test]
    fn defaults_resolve_per_songbook_bible_and_global() {
        let mut s = Settings { themes: vec![theme("a"), theme("b"), theme("c")], default_theme: "a".into(), bible_theme: "c".into(), ..Settings::default() };
        s.book_themes.insert("Libro B".into(), "b".into());
        assert_eq!(s.theme_for(Kind::Song, "Libro A", None).id, "a"); // no songbook default → global
        assert_eq!(s.theme_for(Kind::Song, "Libro B", None).id, "b");
        assert_eq!(s.theme_for(Kind::Bible, "", None).id, "c");
        assert_eq!(s.theme_for(Kind::Song, "Libro B", Some("c")).id, "c"); // live choice wins
        assert_eq!(s.theme_for(Kind::Song, "Libro B", Some("gone")).id, "b"); // deleted live choice falls back
        assert_eq!(s.theme_for(Kind::None, "", None).id, "a");
    }

    #[test]
    fn logos_migrate_from_themes_and_validate() {
        let h = "a".repeat(64);
        let mut s = Settings { themes: vec![Theme { logo: h.clone(), logo_full: true, ..theme("a") }, Theme { logo: h.clone(), logo_full: true, ..theme("b") }, theme("c")], default_theme: "a".into(), ..Settings::default() };
        assert!(s.migrate_logos());
        assert_eq!((s.logos.len(), s.active_logo.as_str(), s.logos[0].full, s.logos[0].plain), (1, s.logos[0].id.as_str(), true, false));
        assert!(!s.migrate_logos()); // once
        s.active_logo = "gone".into();
        let v = s.clone().validated().unwrap();
        assert_eq!((v.active_logo.as_str(), v.active_logo().is_none()), ("gone", true)); // kept, but shows no logo
        s.logos[0].image = "../x".into();
        assert!(s.validated().is_err());
    }

    #[test]
    fn transitions_validate() {
        let ok = |kind: &str, ms: u16| {
            let v = Settings { themes: vec![Theme { transition: kind.into(), transition_ms: ms, ..theme("a") }], ..Settings::default() }.validated().unwrap();
            (v.themes[0].transition.clone(), v.themes[0].transition_ms)
        };
        assert_eq!(ok("rise", 800), ("rise".into(), 800));
        assert_eq!(ok("none", 0), ("none".into(), 100));
        assert_eq!(ok("spin", 9000), ("fade".into(), 2000));
        let old: Theme = serde_json::from_str(r##"{"id":"o","name":"Old"}"##).unwrap();
        assert_eq!((old.transition.as_str(), old.transition_ms), ("fade", 400));
    }

    #[test]
    fn text_effects_clamp_and_old_themes_get_defaults() {
        let t = Theme { weight: "heavy".into(), align: "justify".into(), valign: "x".into(), outline: 99, shadow_blur: 200, line_height: 10, letter_spacing: -100, band_opacity: 200, ..theme("a") };
        let v = Settings { themes: vec![t], ..Settings::default() }.validated().unwrap();
        let t = &v.themes[0];
        assert_eq!((t.transition.as_str(), t.transition_ms), ("fade", 400)); // untouched defaults survive
        assert_eq!((t.weight.as_str(), t.align.as_str(), t.valign.as_str()), ("bold", "center", "middle"));
        assert_eq!((t.outline, t.shadow_blur, t.line_height, t.letter_spacing, t.band_opacity), (15, 50, 70, -5, 100));

        // A theme saved before text effects existed loads with the defaults.
        let old: Theme = serde_json::from_str(r##"{"id":"o","name":"Old","shadow":false,"color":"#eeeeee"}"##).unwrap();
        assert_eq!((old.weight.as_str(), old.outline, old.shadow, old.shadow_opacity, old.line_height), ("bold", 0, false, 75, 100));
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
        assert!(bad(Theme { bg_image: "A".repeat(64), ..theme("a") })); // asset names are lowercase sha256
        assert!(!bad(Theme { bg_image: "a".repeat(64), ..theme("a") }));
        assert!(bad(theme("a b")));
        assert!(bad(Theme { outline_color: "#000; x".into(), ..theme("a") }));
        assert!(bad(Theme { band_color: "black".into(), ..theme("a") }));
        assert!(Settings { themes: vec![], ..Settings::default() }.validated().is_err());
        assert!(Settings { themes: vec![theme("a"), theme("a")], ..Settings::default() }.validated().is_err());
    }

    #[test]
    fn defaults_apply_to_keeps_the_logos_when_a_change_has_none() {
        let logo = |id: &str| Logo { id: id.into(), name: id.into(), image: "a".repeat(64), ..Logo::default() };
        let mut s = Settings { logos: vec![logo("mine")], ..Settings::default() };
        let mut d = Defaults::of(&Settings { default_theme: "x".into(), book_colors: [("L".into(), "#112233".into())].into(), ..Settings::default() });
        d.logos = None; // logged by a version before the logo list
        d.apply_to(&mut s);
        assert_eq!((s.default_theme.as_str(), s.book_colors["L"].as_str(), s.logos[0].id.as_str()), ("x", "#112233", "mine"));
        let mut d = Defaults::of(&s);
        d.logos = Some(vec![logo("theirs")]);
        d.apply_to(&mut s);
        assert_eq!(s.logos, vec![logo("theirs")]);
    }
}
