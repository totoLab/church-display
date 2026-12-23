//! The one live state (what is on air) and the commands that change it. Operator, projector and phones are views of it.
use crate::bible::BibleIndex;
use crate::settings::{Logo, Settings, Theme};
use crate::window::place_output;
use crate::{docs, import, sync, update, util, Core, Round, SyncState, LOG_ROUNDS};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Serialize, Default)]
pub(crate) struct Slide {
    /// Short tag shown on the slide card: S1, Rit., 3:16.
    pub(crate) label: String,
    pub(crate) text: String,
    /// Bible only: "Giovanni 3:16", shown under the verse on the projector.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(crate) reference: String,
}

/// What is on air. Sent to the pages as "song" | "bible" | "pdf" | "video" | "" (nothing yet).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    #[default]
    #[serde(rename = "")]
    None,
    Song,
    Bible,
    Pdf,
    Video,
}

/// The one live state. Operator, projector and phones are all views of it.
#[derive(Clone, Serialize, Default)]
pub(crate) struct Live {
    pub(crate) kind: Kind,
    pub(crate) title: String,
    pub(crate) subtitle: String,
    pub(crate) slides: Vec<Slide>,
    pub(crate) index: usize,
    pub(crate) blank: bool,
    pub(crate) logo: bool,
    /// Phones currently connected to the remote.
    pub(crate) phones: usize,
    /// This PC's LAN IP, for the remote's QR. Changes when the PC switches adapter (Wi-Fi ↔ cable, hotspot).
    pub(crate) ip: String,
    /// Remote switched off on this PC (Settings → Generale): phones are dropped and refused.
    pub(crate) remote_off: bool,
    /// Song on air (id), so the operator can open it in the editor.
    pub(crate) song_id: String,
    /// Bumped on every song edit, delete or restore, and when sync brings in songs, themes or a Bible:
    /// clients reload their lists.
    pub(crate) library: u64,
    /// Bumped when this PC's document list changes (a PDF added, re-measured or removed): clients reload it.
    pub(crate) docs: u64,
    pub(crate) sync: SyncState,
    pub(crate) update: update::UpdateState,
    /// Bible only: the chapter on screen [book, chapter], so Next/Prev can roll into the next/previous one and the
    /// pickers can go back to it after a preview.
    pub(crate) chapter: Option<(u8, u16)>,
    /// Bible only: the translation the chapter on air comes from (Next/Prev stay in it).
    #[serde(skip)]
    pub(crate) bible: Option<Arc<BibleIndex>>,
    /// The theme on air: the operator's live choice, else the content's default (see `Settings::theme_for`).
    pub(crate) theme: Theme,
    /// This PC's preview setting: the operator window and the phones open a pick off air first.
    pub(crate) preview: bool,
    /// The logo list and the active one, for the Logo button's menu. `logo_bg`: the default theme, drawn behind a logo
    /// that doesn't use plain black.
    pub(crate) logos: Vec<Logo>,
    pub(crate) active_logo: String,
    pub(crate) logo_bg: Option<Theme>,
    /// Songbook of the song on air (picks its default theme).
    #[serde(skip)]
    pub(crate) book: String,
    /// Theme picked live by the operator; cleared when new content goes on air.
    #[serde(skip)]
    pub(crate) chosen: Option<String>,
    /// PDF on air (kind "pdf"): which file and how it is framed. Always sent, `null` included, so clients drop it.
    pub(crate) pdf: Option<docs::PdfView>,
    /// Video on air (kind "video"), sent like `pdf`.
    pub(crate) video: Option<docs::VideoView>,
}

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub(crate) enum Cmd {
    Next,
    Prev,
    Goto { index: usize },
    Blank,
    Logo,
    /// `keep`: if this song is already on air, stay on the same slide (the editor's "Metti in onda" after a save).
    ShowSong {
        id: String,
        #[serde(default)]
        keep: bool,
        /// Start on this slide (the operator's preview sends the one clicked).
        #[serde(default)]
        index: Option<usize>,
    },
    ShowVerse { book: u8, chapter: u16, verse: u16 },
    /// Switch the theme on air (`None` = back to the content's default). Defaults are not changed.
    SetTheme { id: Option<String> },
    /// Put a document on air: a PDF at `page` (0-based, default the first), a video playing from the start.
    ShowDoc { hash: String, page: Option<usize> },
    /// Frame the PDF on air: layout mode, zoom, pan, margins. Fields left out stay as they are.
    PdfView {
        fit: Option<String>,
        zoom: Option<f32>,
        cx: Option<f32>,
        cy: Option<f32>,
        trim: Option<bool>,
    },
    /// Play, pause, seek (seconds) the video on air. `hash`: only if that one is still on air (the projector
    /// reporting the end of a video that was just replaced).
    Video { play: Option<bool>, pos: Option<f64>, hash: Option<String> },
}

/// Blank or Logo covers the screen: a video under it stops there (and stays stopped when uncovered).
pub(crate) fn pause_hidden(l: &mut Live) {
    if l.blank || l.logo {
        if let Some(v) = l.video.as_mut() {
            v.change(Some(false), None);
        }
    }
}

impl Core {
    pub(crate) fn state_json(&self) -> String {
        let mut l = self.live.lock().unwrap();
        if let Some(v) = l.video.as_mut() {
            v.advance();
        }
        serde_json::to_string(&*l).unwrap()
    }

    pub(crate) fn retheme(&self, l: &mut Live) {
        let s = self.settings.lock().unwrap();
        l.theme = s.theme_for(l.kind, &l.book, l.chosen.as_deref());
        l.preview = s.preview;
        l.logos = s.logos.clone();
        l.active_logo = s.active_logo().map(|g| g.id.clone()).unwrap_or_default(); // not in the list: no logo
        l.logo_bg = s.active_logo().filter(|g| !g.plain).map(|_| s.theme_for(Kind::None, "", None));
    }

    pub(crate) fn broadcast(&self) {
        let _ = self.tx.send(self.state_json());
    }

    /// Put a Bible chapter on the live state, pointing at `index`.
    pub(crate) fn load_chapter(&self, l: &mut Live, book: u8, chapter: u16, index: Option<usize>) -> bool {
        let Some(b) = self.bible.read().unwrap().clone() else { return false };
        load_chapter_from(l, b, book, chapter, index)
    }

    /// Put a song's slides on the live state (index, blank and theme are up to the caller).
    pub(crate) fn load_song(&self, l: &mut Live, s: import::Song) {
        l.kind = Kind::Song;
        l.subtitle = s.book.clone();
        // On screen: "12. Titolo (Raccolta)", without the number when the song has none.
        let reference = if s.number > 0 { format!("{}. {} ({})", s.number, s.title, s.book) } else { format!("{} ({})", s.title, s.book) };
        // Operator and remote header: "12. Titolo", number first like in the song list.
        l.title = if s.number > 0 { format!("{}. {}", s.number, s.title) } else { s.title };
        l.slides = s.sections.into_iter().map(|x| Slide { label: x.label, text: x.text, reference: reference.clone() }).collect();
        l.chapter = None;
        l.book = s.book;
        l.song_id = s.id;
        l.pdf = None;
        l.video = None;
    }

    /// Put a document on air. A PDF: one slide per page (the page number as its label), framed as last chosen for it.
    /// A video: one slide, playing from the start.
    pub(crate) fn load_doc(&self, l: &mut Live, d: &docs::Doc) {
        let video = d.kind == Kind::Video;
        l.kind = d.kind;
        l.title = d.name.clone();
        l.subtitle = if video { "Video" } else { "PDF" }.into();
        l.slides = (1..=d.pages).map(|p| Slide { label: if video { d.name.clone() } else { p.to_string() }, ..Default::default() }).collect();
        l.index = 0;
        l.chapter = None;
        l.book.clear();
        l.song_id.clear();
        l.pdf = (!video).then(|| docs::PdfView::new(d));
        l.video = video.then(|| docs::VideoView::new(d));
    }

    /// After a song was saved, deleted or restored: every client reloads its lists. What is on air does not change:
    /// the operator puts the new version on screen on purpose ("Metti in onda" in the editor).
    pub(crate) fn song_changed(&self) {
        self.live.lock().unwrap().library += 1;
        self.broadcast();
        let _ = self.kick.send(false);
    }

    /// The active Bible changed here (switched, or updated by an import): reload it, and the chapter on air follows it
    /// to the same verse in the new translation.
    /// `keep_air`: the verse on air keeps the slides it has (the operator previews the new translation first).
    pub(crate) fn bible_changed(&self, keep_air: bool) {
        let b = self.db.lock().unwrap().bible().ok().flatten();
        let mut l = self.live.lock().unwrap();
        *self.bible.write().unwrap() = b.map(|b| BibleIndex::new(b).into());
        if let (true, false, Some((book, chapter))) = (l.kind == Kind::Bible, keep_air, l.chapter) {
            let i = l.index;
            self.load_chapter(&mut l, book, chapter, Some(i));
        }
        l.library += 1;
        drop(l);
        self.broadcast();
    }

    /// Bring in what a sync round merged. What is on air keeps its slides (as after a local save); only its theme follows.
    pub(crate) fn synced(&self, o: sync::Outcome) {
        if let Some(b) = o.bible {
            *self.bible.write().unwrap() = Some(BibleIndex::new(b).into());
        }
        if o.touched.settings {
            let s = self.db.lock().unwrap().settings().unwrap_or_default();
            *self.settings.lock().unwrap() = s;
        }
        let mut l = self.live.lock().unwrap();
        if o.touched.settings {
            self.retheme(&mut l);
        }
        if o.touched.songs || o.touched.settings || o.touched.bible {
            l.library += 1;
        }
    }

    /// Save a round in this PC's sync log (kept in the library, so it survives a restart; never synced).
    pub(crate) fn log_round(&self, r: Round) {
        let saved = serde_json::to_string(&r).map_err(|e| e.to_string()).and_then(|j| self.db.lock().unwrap().add_sync_round(&j, LOG_ROUNDS).map_err(|e| e.to_string()));
        if let Err(e) = saved {
            log::error!("could not save the sync log: {e}");
        }
    }

    /// Not what the newest round of the log already says (a folder that stays offline fails every round).
    pub(crate) fn is_new_error(&self, msg: &str) -> bool {
        self.rounds().first().is_none_or(|r| r.error != msg)
    }

    /// Log a failed round, unless the log already ends with the same error.
    pub(crate) fn log_error_once(&self, msg: &str) {
        if self.is_new_error(msg) {
            self.log_round(Round { at: util::now_ms(), pushed: 0, applied: vec![], more: 0, error: msg.into() });
        }
    }

    /// The sync log, newest first. Rounds that don't parse (from another version) are skipped.
    pub(crate) fn rounds(&self) -> Vec<Round> {
        let json = self.db.lock().unwrap().sync_rounds().unwrap_or_default();
        json.iter().filter_map(|j| serde_json::from_str(j).ok()).collect()
    }

    pub(crate) fn set_sync(&self, f: impl FnOnce(&mut SyncState)) {
        f(&mut self.live.lock().unwrap().sync);
        self.broadcast();
    }

    pub(crate) fn apply(&self, cmd: Cmd) {
        // Read the song before taking `live`: a merge can hold `db` for a while, and every screen waits on `live`.
        let song = if let Cmd::ShowSong { id, .. } = &cmd { self.reader().song(id).ok().flatten() } else { None };
        {
            let mut l = self.live.lock().unwrap();
            // A new page of the same PDF starts from the whole page again (see the end of this block).
            let (page, doc) = (l.index, l.pdf.as_ref().map(|v| v.hash.clone()));
            match cmd {
                Cmd::Next if l.index + 1 < l.slides.len() => l.index += 1,
                Cmd::Next => {
                    // Past the last verse: continue into the next chapter (or book).
                    if let (Some((b, c)), Some(bible)) = (l.chapter, l.bible.clone()) {
                        if let Some((b, c)) = bible.next_chapter(b, c) {
                            load_chapter_from(&mut l, bible, b, c, Some(0));
                        }
                    }
                }
                Cmd::Prev if l.index > 0 => l.index -= 1,
                Cmd::Prev => {
                    if let (Some((b, c)), Some(bible)) = (l.chapter, l.bible.clone()) {
                        if let Some((b, c)) = bible.prev_chapter(b, c) {
                            load_chapter_from(&mut l, bible, b, c, None);
                        }
                    }
                }
                Cmd::Goto { index } if index < l.slides.len() => {
                    l.index = index;
                    l.blank = false;
                    l.logo = false;
                }
                Cmd::Goto { .. } => return,
                // Blank and Logo are mutually exclusive screens.
                Cmd::Blank => {
                    l.blank = !l.blank;
                    l.logo = false;
                    pause_hidden(&mut l);
                }
                Cmd::Logo => {
                    l.logo = !l.logo;
                    l.blank = false;
                    pause_hidden(&mut l);
                }
                Cmd::ShowSong { id, keep, index } => match song {
                    Some(s) => {
                        let at = index.unwrap_or(if keep && l.kind == Kind::Song && l.song_id == id { l.index } else { 0 });
                        self.load_song(&mut l, s);
                        l.index = at.min(l.slides.len().saturating_sub(1));
                        l.chosen = None;
                        l.blank = false;
                        l.logo = false;
                        self.retheme(&mut l);
                    }
                    None => return,
                },
                Cmd::ShowVerse { book, chapter, verse } => {
                    let at = (verse as usize).saturating_sub(1);
                    if !self.load_chapter(&mut l, book, chapter, Some(at)) {
                        return;
                    }
                    l.book.clear();
                    l.song_id.clear();
                    l.chosen = None;
                    l.blank = false;
                    l.logo = false;
                    self.retheme(&mut l);
                }
                Cmd::SetTheme { id } => {
                    l.chosen = id;
                    self.retheme(&mut l);
                }
                Cmd::ShowDoc { hash, page } => {
                    let d = match self.docs.lock().unwrap().touch(&hash) {
                        Ok(Some(d)) => d,
                        Ok(None) => return,
                        Err(e) => {
                            log::error!("documents: {e}");
                            return;
                        }
                    };
                    self.load_doc(&mut l, &d);
                    l.index = page.unwrap_or(0).min(l.slides.len() - 1);
                    l.chosen = None;
                    l.blank = false;
                    l.logo = false;
                    self.retheme(&mut l);
                }
                Cmd::Video { play, pos, hash } => {
                    let Some(v) = l.video.as_mut().filter(|v| hash.is_none_or(|h| h == v.hash)) else { return };
                    v.change(play, pos);
                    if play == Some(true) {
                        (l.blank, l.logo) = (false, false); // playing means showing it
                    }
                }
                Cmd::PdfView { fit, zoom, cx, cy, trim } => {
                    let Some(v) = l.pdf.as_mut() else { return };
                    if v.change(fit, zoom, cx, cy, trim) {
                        if let Err(e) = self.docs.lock().unwrap().set_layout(&v.hash, &v.fit, v.trim) {
                            log::error!("documents: {e}");
                        }
                    }
                }
            }
            if l.index != page {
                if let Some(v) = l.pdf.as_mut().filter(|v| Some(&v.hash) == doc.as_ref()) {
                    v.reset();
                }
            }
        }
        self.broadcast();
    }

    pub(crate) fn set_phones(&self, delta: isize) {
        let mut l = self.live.lock().unwrap();
        l.phones = l.phones.saturating_add_signed(delta);
        drop(l);
        self.broadcast();
    }
}

impl Core {
    /// The document list changed: clients reload it.
    pub(crate) fn docs_changed(&self) {
        self.live.lock().unwrap().docs += 1;
        self.broadcast();
    }
}

impl Core {
    /// Settings were saved on this PC: use them, put what is on air in its new theme, push soon, move the projector.
    pub(crate) fn settings_changed(&self, s: Settings) -> Settings {
        let old = std::mem::replace(&mut *self.settings.lock().unwrap(), s.clone());
        let moved = old.output_monitor != s.output_monitor;
        let mut l = self.live.lock().unwrap();
        // Songbook colours ride on the songbook list: make every client reload it.
        l.library += u64::from(old.book_colors != s.book_colors);
        self.retheme(&mut l);
        l.update.auto = s.update_auto;
        if !s.update_auto {
            (l.update.version, l.update.notes) = Default::default();
        }
        l.remote_off = !s.remote; // phones connected now get dropped by the broadcast (see `client`)
        drop(l);
        self.broadcast();
        let _ = self.kick.send(false);
        if moved {
            if let Err(e) = place_output(self.app(), &s.output_monitor) {
                log::error!("could not move the output window: {e}");
            }
        }
        s
    }
}

/// Put a chapter of Bible `b` on the live state, pointing at `index`; the state keeps `b`, so Next/Prev roll into
/// the next chapter in the translation on air even after another Bible becomes active.
fn load_chapter_from(l: &mut Live, b: Arc<BibleIndex>, book: u8, chapter: u16, index: Option<usize>) -> bool {
    let Some(verses) = b.chapter(book, chapter) else { return false };
    let name = b.book_name(book);
    l.kind = Kind::Bible;
    l.title = format!("{name} {chapter}");
    l.subtitle = b.translation.clone();
    l.slides = verses
        .iter()
        .map(|v| Slide { label: format!("{}:{}", v.2, v.3), text: v.4.clone(), reference: format!("{name} {}:{} ({})", v.2, v.3, b.translation) })
        .collect();
    l.index = index.unwrap_or(l.slides.len() - 1).min(l.slides.len() - 1);
    l.chapter = Some((book, chapter));
    l.pdf = None;
    l.video = None;
    l.bible = Some(b);
    true
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::bible::BibleIndex;
    use crate::db::Db;
    use crate::import::{Bible, Section, Song, Verse};
    use std::sync::{mpsc, Mutex, RwLock};

    /// A core with no windows: a library with one song and a Bible of John 1–2 and Acts 1, three verses each.
    pub(crate) fn core() -> Core {
        let mut db = Db::memory().unwrap();
        for (id, title) in [("a", "Uno"), ("b", "Due")] {
            let sections = ["prima", "seconda", "terza"].map(|t| Section { label: t.into(), text: format!("{title} {t}") }).to_vec();
            db.save_song(&Song { id: id.into(), title: title.into(), book: "Libro".into(), number: 1, sections }).unwrap();
        }
        let verses = [(43, "Giovanni", 1), (43, "Giovanni", 2), (44, "Atti", 1)].into_iter().flat_map(|(b, n, c)| (1..=3).map(move |v| Verse(b, n.into(), c, v, format!("{n} {c}:{v}")))).collect();
        let bible = BibleIndex::new(Bible { translation: "T".into(), verses });
        let dir = std::env::temp_dir().join(format!("cd-live-{}-{:?}", std::process::id(), std::thread::current().id()));
        Core {
            db: Mutex::new(db),
            bible: RwLock::new(Some(bible.into())),
            kick: mpsc::channel().0,
            live: Default::default(),
            settings: Mutex::new(Settings::default()),
            docs: Mutex::new(docs::Docs::open(dir.join("docs")).unwrap()),
            assets: dir.join("assets"),
            tx: tokio::sync::broadcast::channel(16).0,
            app: None,
            job: Mutex::new(()),
            backups: dir.join("backups"),
            read: None,
        }
    }

    /// A sync merge holds `db` for its whole run (~0.6 s for 8000 songs): a song picked meanwhile must not wait for it.
    #[test]
    fn song_pick_and_search_do_not_wait_for_a_merge() {
        let mut c = core();
        let path = std::env::temp_dir().join(format!("cd-live-read-{}.sqlite", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut db = Db::open(&path).unwrap();
        db.save_song(&Song { id: "b".into(), title: "Due".into(), book: "Libro".into(), number: 1, sections: vec![Section { label: "S1".into(), text: "x".into() }] }).unwrap();
        c.db = Mutex::new(db);
        c.read = Some(Mutex::new(Db::reader(&path).unwrap()));
        let c = std::sync::Arc::new(c);
        let held = c.db.lock().unwrap(); // the merge
        let (tx, rx) = mpsc::channel();
        let c2 = c.clone();
        std::thread::spawn(move || {
            c2.apply(Cmd::ShowSong { id: "b".into(), keep: false, index: None });
            let q = serde_json::from_value(serde_json::json!({ "q": "due" })).unwrap();
            let found = tauri::async_runtime::block_on(crate::api::songs(axum::extract::State(c2), axum::extract::Query(q)));
            assert_eq!(found.map(|j| j.0.len()).ok(), Some(1));
            tx.send(()).unwrap();
        });
        assert!(rx.recv_timeout(std::time::Duration::from_secs(2)).is_ok(), "the pick or the search waited for the merge");
        drop(held);
        assert_eq!(at(&c).0, "1. Due");
        let _ = std::fs::remove_file(&path);
    }

    fn at(c: &Core) -> (String, usize) {
        let l = c.live.lock().unwrap();
        (l.title.clone(), l.index)
    }

    #[test]
    fn verses_roll_over_chapters_and_books() {
        let c = core();
        c.apply(Cmd::ShowVerse { book: 43, chapter: 2, verse: 3 });
        assert_eq!(at(&c), ("Giovanni 2".into(), 2));
        c.apply(Cmd::Next); // past the last verse: the next chapter, and into the next book
        assert_eq!(at(&c), ("Atti 1".into(), 0));
        c.apply(Cmd::Prev); // back before the first verse: the last verse of the chapter before
        assert_eq!(at(&c), ("Giovanni 2".into(), 2));
        c.apply(Cmd::Goto { index: 99 }); // out of range: nothing changes
        assert_eq!(at(&c).1, 2);
    }

    #[test]
    fn verses_roll_over_in_the_translation_on_air() {
        let c = core();
        c.apply(Cmd::ShowVerse { book: 43, chapter: 1, verse: 3 });
        // Another Bible becomes active (a switch with preview on, or sync) while the verse is on air.
        let verses = (1..=3).flat_map(|ch| (1..=3).map(move |v| Verse(43, "Giovanni".into(), ch, v, format!("altra {ch}:{v}")))).collect();
        *c.bible.write().unwrap() = Some(BibleIndex::new(Bible { translation: "T2".into(), verses }).into());
        c.apply(Cmd::Next);
        c.apply(Cmd::Prev);
        c.apply(Cmd::Next);
        let l = c.live.lock().unwrap();
        assert_eq!((l.title.as_str(), l.subtitle.as_str(), l.slides[0].text.as_str()), ("Giovanni 2", "T", "Giovanni 2:1"));
    }

    #[test]
    fn songs_blank_logo_and_keep() {
        let c = core();
        c.apply(Cmd::ShowSong { id: "a".into(), keep: false, index: None });
        c.apply(Cmd::Next);
        assert_eq!(at(&c), ("1. Uno".into(), 1));
        c.apply(Cmd::Next);
        c.apply(Cmd::Next); // a song ends where it ends: no chapter to roll into
        assert_eq!(at(&c).1, 2);

        c.apply(Cmd::ShowSong { id: "a".into(), keep: true, index: None }); // the editor's "put on air" after a save
        assert_eq!(at(&c).1, 2);
        c.apply(Cmd::ShowSong { id: "b".into(), keep: true, index: None }); // another song starts from the top
        assert_eq!(at(&c).1, 0);
        c.apply(Cmd::ShowSong { id: "nope".into(), keep: false, index: None }); // unknown: what is on air stays
        assert_eq!(at(&c).0, "1. Due");

        c.apply(Cmd::Blank);
        c.apply(Cmd::Logo); // exclusive screens
        {
            let l = c.live.lock().unwrap();
            assert_eq!((l.blank, l.logo), (false, true));
        }
        c.apply(Cmd::Goto { index: 1 }); // choosing a slide uncovers the screen
        let l = c.live.lock().unwrap();
        assert_eq!((l.blank, l.logo, l.index), (false, false, 1));
    }

    #[test]
    fn phones_are_counted_in_the_live_state() {
        let c = core();
        c.set_phones(1);
        c.set_phones(1);
        c.set_phones(-1);
        assert_eq!(c.live.lock().unwrap().phones, 1);
        c.set_phones(-1);
        c.set_phones(-1); // never below zero
        assert_eq!(c.live.lock().unwrap().phones, 0);
    }
}
