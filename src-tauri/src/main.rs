#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod backup;
mod bible;
mod db;
mod docs;
mod import;
mod settings;
mod sync;
mod update;

use axum::{
    body::Bytes,
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        DefaultBodyLimit, Path, Query, Request, State,
    },
    http::{header, HeaderValue, Method, StatusCode, Uri},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use bible::BibleIndex;
use db::Db;
use serde::{Deserialize, Serialize};
use settings::{Logo, Settings, Theme};
use std::sync::{atomic::{AtomicUsize, Ordering}, mpsc, Arc, Mutex, RwLock};
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tokio::sync::broadcast;

/// Fixed port (ponytail: make it a setting if it ever clashes). `CHURCHDISPLAY_PORT` overrides it, so a second
/// test instance can run next to `tauri dev` (see kb/debugging.md).
fn port() -> u16 {
    // `tauri dev` gets its own port, so its UI can never talk to the installed app's core.
    std::env::var("CHURCHDISPLAY_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(if tauri::is_dev() { 7778 } else { 7777 })
}

/// Dev tool: `CHURCHDISPLAY_HEADLESS=1` opens no windows (core and web server only). Never in release builds.
fn headless() -> bool {
    cfg!(debug_assertions) && std::env::var_os("CHURCHDISPLAY_HEADLESS").is_some()
}

#[derive(Clone, Serialize, Default)]
struct Slide {
    /// Short tag shown on the slide card: S1, Rit., 3:16.
    label: String,
    text: String,
    /// Bible only: "Giovanni 3:16", shown under the verse on the projector.
    #[serde(skip_serializing_if = "String::is_empty")]
    reference: String,
}

/// The one live state. Operator, projector and phones are all views of it.
#[derive(Clone, Serialize, Default)]
struct Live {
    /// "song" | "bible" | "pdf" | "video" | "" (nothing yet).
    kind: String,
    title: String,
    subtitle: String,
    slides: Vec<Slide>,
    index: usize,
    blank: bool,
    logo: bool,
    /// Phones currently connected to the remote.
    phones: usize,
    /// This PC's LAN IP, for the remote's QR. Changes when the PC switches adapter (Wi-Fi ↔ cable, hotspot).
    ip: String,
    /// Song on air (id), so the operator can open it in the editor.
    song_id: String,
    /// Bumped on every song edit, delete or restore, and when sync brings in songs, themes or a Bible:
    /// clients reload their lists.
    library: u64,
    /// Bumped when this PC's document list changes (a PDF added, re-measured or removed): clients reload it.
    docs: u64,
    sync: SyncState,
    update: update::UpdateState,
    /// Bible only: the chapter on screen, so Next/Prev can roll into the next/previous one.
    #[serde(skip)]
    chapter: Option<(u8, u16)>,
    /// The theme on air: the operator's live choice, else the content's default (see `Settings::theme_for`).
    theme: Theme,
    /// This PC's preview setting: the operator window and the phones open a pick off air first.
    preview: bool,
    /// The logo list and the active one, for the Logo button's menu. `logo_bg`: the default theme, drawn behind a logo
    /// that doesn't use plain black.
    logos: Vec<Logo>,
    active_logo: String,
    logo_bg: Option<Theme>,
    /// Songbook of the song on air (picks its default theme).
    #[serde(skip)]
    book: String,
    /// Theme picked live by the operator; cleared when new content goes on air.
    #[serde(skip)]
    chosen: Option<String>,
    /// PDF on air (kind "pdf"): which file and how it is framed. Always sent, `null` included, so clients drop it.
    pdf: Option<docs::PdfView>,
    /// Video on air (kind "video"), sent like `pdf`.
    video: Option<docs::VideoView>,
}

/// One sync round in the log: what it sent, what it brought in, or why it failed.
#[derive(Clone, Serialize, Deserialize)]
struct Round {
    /// Unix ms.
    at: u64,
    pushed: usize,
    /// At most `LOG_ITEMS`; `more` counts the rest (a first sync brings in the whole library).
    applied: Vec<db::Applied>,
    more: usize,
    error: String,
}
const LOG_ITEMS: usize = 50;
const LOG_ROUNDS: usize = 30;

/// Folder sync as the operator sees it (header dot, Settings).
#[derive(Clone, Serialize, Default)]
struct SyncState {
    /// Shared folder; "" = sync off.
    folder: String,
    /// "off" | "ok" | "error" | "away" (waiting for the operator, see `away`).
    state: String,
    /// Error shown to the operator; with "ok", what the last round couldn't do (some files held back).
    message: String,
    /// Last successful round (Unix ms).
    last: u64,
    /// Percentage of the round in progress; `None` between rounds.
    progress: Option<u8>,
    /// What the core is busy with: "backup" | "sync" | "restore" | "" (nothing).
    busy: String,
    /// Why the last backup failed ("" = fine). Sync does not run until a backup succeeds.
    backup_error: String,
    /// With state "away": this PC's unsent edits, waiting for the operator to send or discard them.
    away: Vec<AwayItem>,
}

#[derive(Clone, Serialize)]
struct AwayItem {
    kind: String,
    label: String,
    deleted: bool,
}

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum Cmd {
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

struct Core {
    db: Mutex<Db>,
    /// Lock order: `live` before `bible`. Replaced when sync brings in another Bible.
    bible: RwLock<Option<BibleIndex>>,
    /// Wakes the sync thread: `false` = a local change (pushed after a short pause), `true` = sync now.
    kick: mpsc::Sender<bool>,
    live: Mutex<Live>,
    /// Lock order: `live` before `settings`, never the other way round.
    settings: Mutex<Settings>,
    /// PDFs on this PC (never synced). Lock order: `live` before `docs`.
    docs: Mutex<docs::Docs>,
    assets: std::path::PathBuf,
    phones: AtomicUsize,
    tx: broadcast::Sender<String>,
    app: tauri::AppHandle,
    /// Held for a whole backup, restore or sync round: they never run together.
    job: Mutex<()>,
    backups: std::path::PathBuf,
}
type Shared = Arc<Core>;

/// Blank or Logo covers the screen: a video under it stops there (and stays stopped when uncovered).
fn pause_hidden(l: &mut Live) {
    if l.blank || l.logo {
        if let Some(v) = l.video.as_mut() {
            v.change(Some(false), None);
        }
    }
}

impl Core {
    fn state_json(&self) -> String {
        let mut l = self.live.lock().unwrap();
        if let Some(v) = l.video.as_mut() {
            v.advance();
        }
        serde_json::to_string(&*l).unwrap()
    }

    fn retheme(&self, l: &mut Live) {
        let s = self.settings.lock().unwrap();
        l.theme = s.theme_for(&l.kind, &l.book, l.chosen.as_deref());
        l.preview = s.preview;
        l.logos = s.logos.clone();
        l.active_logo = s.active_logo.clone();
        l.logo_bg = s.active_logo().filter(|g| !g.plain).map(|_| s.theme_for("", "", None));
    }

    fn broadcast(&self) {
        let _ = self.tx.send(self.state_json());
    }

    /// Put a Bible chapter on the live state, pointing at `index`.
    fn load_chapter(&self, l: &mut Live, book: u8, chapter: u16, index: Option<usize>) -> bool {
        let bible = self.bible.read().unwrap();
        let Some(b) = bible.as_ref() else { return false };
        let Some(verses) = b.chapter(book, chapter) else { return false };
        let name = b.book_name(book);
        l.kind = "bible".into();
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
        true
    }

    /// Put a song's slides on the live state (index, blank and theme are up to the caller).
    fn load_song(&self, l: &mut Live, s: import::Song) {
        l.kind = "song".into();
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
    fn load_doc(&self, l: &mut Live, d: &docs::Doc) {
        let video = d.kind == "video";
        l.kind = d.kind.clone();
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
    fn song_changed(&self) {
        self.live.lock().unwrap().library += 1;
        self.broadcast();
        let _ = self.kick.send(false);
    }

    /// The active Bible changed here (switched, or updated by an import): reload it, and the chapter on air follows it
    /// to the same verse in the new translation.
    fn bible_changed(&self) {
        let b = self.db.lock().unwrap().bible().ok().flatten();
        let mut l = self.live.lock().unwrap();
        *self.bible.write().unwrap() = b.map(BibleIndex::new);
        if let (true, Some((book, chapter))) = (l.kind == "bible", l.chapter) {
            let i = l.index;
            self.load_chapter(&mut l, book, chapter, Some(i));
        }
        l.library += 1;
        drop(l);
        self.broadcast();
    }

    /// Bring in what a sync round merged. What is on air keeps its slides (as after a local save); only its theme follows.
    fn synced(&self, o: sync::Outcome) {
        if let Some(b) = o.bible {
            *self.bible.write().unwrap() = Some(BibleIndex::new(b));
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
    fn log_round(&self, r: Round) {
        let saved = serde_json::to_string(&r).map_err(|e| e.to_string()).and_then(|j| self.db.lock().unwrap().add_sync_round(&j, LOG_ROUNDS).map_err(|e| e.to_string()));
        if let Err(e) = saved {
            eprintln!("could not save the sync log: {e}");
        }
    }

    /// The sync log, newest first. Rounds that don't parse (from another version) are skipped.
    fn rounds(&self) -> Vec<Round> {
        let json = self.db.lock().unwrap().sync_rounds().unwrap_or_default();
        json.iter().filter_map(|j| serde_json::from_str(j).ok()).collect()
    }

    fn set_sync(&self, f: impl FnOnce(&mut SyncState)) {
        f(&mut self.live.lock().unwrap().sync);
        self.broadcast();
    }

    fn apply(&self, cmd: Cmd) {
        {
            let mut l = self.live.lock().unwrap();
            // A new page of the same PDF starts from the whole page again (see the end of this block).
            let (page, doc) = (l.index, l.pdf.as_ref().map(|v| v.hash.clone()));
            match cmd {
                Cmd::Next if l.index + 1 < l.slides.len() => l.index += 1,
                Cmd::Next => {
                    // Past the last verse: continue into the next chapter (or book).
                    let next = l.chapter.and_then(|(b, c)| self.bible.read().unwrap().as_ref()?.next_chapter(b, c));
                    if let Some((b, c)) = next {
                        self.load_chapter(&mut l, b, c, Some(0));
                    }
                }
                Cmd::Prev if l.index > 0 => l.index -= 1,
                Cmd::Prev => {
                    let prev = l.chapter.and_then(|(b, c)| self.bible.read().unwrap().as_ref()?.prev_chapter(b, c));
                    if let Some((b, c)) = prev {
                        self.load_chapter(&mut l, b, c, None);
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
                Cmd::ShowSong { id, keep, index } => match self.db.lock().unwrap().song(&id).ok().flatten() {
                    Some(s) => {
                        let at = index.unwrap_or(if keep && l.kind == "song" && l.song_id == id { l.index } else { 0 });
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
                            eprintln!("documents: {e}");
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
                            eprintln!("documents: {e}");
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

    fn set_phones(&self, delta: isize) {
        let n = if delta > 0 { self.phones.fetch_add(1, Ordering::SeqCst) + 1 } else { self.phones.fetch_sub(1, Ordering::SeqCst) - 1 };
        self.live.lock().unwrap().phones = n;
        let _ = self.tx.send(self.state_json());
    }
}

#[derive(Deserialize)]
struct WsQuery {
    role: Option<String>,
}

async fn ws(ws: WebSocketUpgrade, Query(q): Query<WsQuery>, State(core): State<Shared>) -> Response {
    let phone = q.role.as_deref() == Some("remote");
    ws.on_upgrade(move |s| async move {
        if phone {
            core.set_phones(1);
        }
        client(s, core.clone()).await;
        if phone {
            core.set_phones(-1);
        }
    })
}

async fn client(mut socket: WebSocket, core: Shared) {
    let mut rx = core.tx.subscribe();
    let mut out = Some(core.state_json());
    loop {
        if let Some(s) = out.take() {
            if socket.send(Message::Text(s.into())).await.is_err() {
                return;
            }
        }
        tokio::select! {
            msg = socket.recv() => match msg {
                Some(Ok(Message::Text(t))) => match serde_json::from_str(&t) {
                    Ok(cmd) => core.apply(cmd),
                    Err(e) => eprintln!("bad command {t}: {e}"),
                },
                Some(Ok(_)) => {}
                _ => return,
            },
            s = rx.recv() => out = Some(match s {
                Ok(s) => s,
                Err(broadcast::error::RecvError::Lagged(_)) => core.state_json(),
                Err(_) => return,
            }),
        }
    }
}

#[derive(Deserialize)]
struct SongQuery {
    q: Option<String>,
    book: Option<String>,
    /// Max results (default 100, capped at 2000): browsing a whole songbook needs more than a search.
    limit: Option<usize>,
}

/// Song search (see `Db::search`).
async fn songs(State(core): State<Shared>, Query(sq): Query<SongQuery>) -> Response {
    let book = sq.book.filter(|b| !b.is_empty());
    match core.db.lock().unwrap().search(sq.q.as_deref().unwrap_or(""), book.as_deref(), sq.limit.unwrap_or(100).min(2000)) {
        Ok(list) => Json(list).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

fn err(code: StatusCode, e: impl ToString) -> Response {
    (code, Json(serde_json::json!({ "error": e.to_string() }))).into_response()
}

/// One song with its whole history (newest first), for the editor. `mine` = changed on this PC.
async fn song_detail(State(core): State<Shared>, Path(id): Path<String>) -> Response {
    let db = core.db.lock().unwrap();
    let (song, history) = match (db.song(&id), db.history(&id)) {
        (Ok(s), Ok(h)) => (s, h),
        (Err(e), _) | (_, Err(e)) => return err(StatusCode::INTERNAL_SERVER_ERROR, e),
    };
    if song.is_none() && history.is_empty() {
        return err(StatusCode::NOT_FOUND, "canto non trovato");
    }
    let history: Vec<_> = history.iter().map(|c| serde_json::json!({ "hlc": c.hlc, "mine": c.machine == db.machine(), "song": c.song })).collect();
    Json(serde_json::json!({ "song": song, "history": history })).into_response()
}

/// Save a song from the editor. An empty `id` creates a new song.
async fn save_song(State(core): State<Shared>, Json(song): Json<import::Song>) -> Response {
    let mut song = match song.validated() {
        Ok(s) => s,
        Err(e) => return err(StatusCode::UNPROCESSABLE_ENTITY, e),
    };
    {
        let mut db = core.db.lock().unwrap();
        if song.id.is_empty() {
            match db.new_song_id() {
                Ok(id) => song.id = id,
                Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, e),
            }
        }
        if let Err(e) = db.save_song(&song) {
            return err(StatusCode::INTERNAL_SERVER_ERROR, e);
        }
    }
    core.song_changed();
    Json(song).into_response()
}

async fn delete_song(State(core): State<Shared>, Path(id): Path<String>) -> Response {
    let r = core.db.lock().unwrap().delete_song(&id);
    match r {
        Ok(_) => {
            core.song_changed();
            Json(serde_json::json!({ "ok": true })).into_response()
        }
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

#[derive(Deserialize)]
struct RestoreBody {
    hlc: String,
}

/// Bring back an old version (or undo a deletion) as a new change.
async fn restore_song(State(core): State<Shared>, Path(id): Path<String>, Json(b): Json<RestoreBody>) -> Response {
    let r = core.db.lock().unwrap().restore(&id, &b.hlc);
    match r {
        Ok(_) => {
            core.song_changed();
            Json(serde_json::json!({ "ok": true })).into_response()
        }
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

async fn deleted_songs(State(core): State<Shared>) -> Response {
    match core.db.lock().unwrap().deleted_songs(200) {
        Ok(list) => Json(list).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

async fn songbooks(State(core): State<Shared>) -> Json<serde_json::Value> {
    let db = core.db.lock().unwrap();
    let (books, colors) = (db.songbooks().unwrap_or_default(), db.settings().map(|s| s.book_colors).unwrap_or_default());
    Json(books.iter().map(|(name, count)| serde_json::json!({ "name": name, "count": count, "color": colors.get(name) })).collect())
}

async fn bible_books(State(core): State<Shared>) -> Json<serde_json::Value> {
    match core.bible.read().unwrap().as_ref() {
        Some(b) => Json(serde_json::json!({ "translation": b.translation, "books": b.books })),
        None => Json(serde_json::json!({ "translation": "", "books": [] })),
    }
}

async fn bibles(State(core): State<Shared>) -> Response {
    match core.db.lock().unwrap().bibles() {
        Ok(list) => Json(list.into_iter().map(|(t, n, active)| serde_json::json!({ "translation": t, "verses": n, "active": active })).collect::<Vec<_>>()).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

/// Biggest Bible or songbook file the import screen sends (a whole Bible is ~5 MB of JSON).
const MAX_IMPORT: usize = 64 * 1024 * 1024;

/// Body: a Bible file as-is (plain JSON verse list or getBible). Added next to the others; a Bible with the same name
/// is updated.
async fn add_bible(State(core): State<Shared>, body: String) -> Response {
    let b = match import::any_bible(&body) {
        Ok(b) => b,
        Err(e) => return err(StatusCode::UNPROCESSABLE_ENTITY, e),
    };
    let r = sync::bible_asset(&core.assets, &b).map_err(|e| e.to_string()).and_then(|hash| core.db.lock().unwrap().add_bible(&b, &hash).map_err(|e| e.to_string()));
    if let Err(e) = r {
        return err(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    core.bible_changed();
    let _ = core.kick.send(false);
    Json(serde_json::json!({ "translation": b.translation, "verses": b.verses.len() })).into_response()
}

#[derive(Deserialize)]
struct BibleName {
    translation: String,
}

async fn use_bible(State(core): State<Shared>, Json(q): Json<BibleName>) -> Response {
    let r = core.db.lock().unwrap().use_bible(&q.translation, true);
    match r {
        Ok(true) => {
            core.bible_changed();
            let _ = core.kick.send(false);
            Json(serde_json::json!({ "ok": true })).into_response()
        }
        Ok(false) => err(StatusCode::NOT_FOUND, "Bibbia non trovata"),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

async fn delete_bible(State(core): State<Shared>, Json(q): Json<BibleName>) -> Response {
    let r = core.db.lock().unwrap().delete_bible(&q.translation, true);
    match r {
        Ok(true) => {
            core.bible_changed();
            let _ = core.kick.send(false);
            Json(serde_json::json!({ "ok": true })).into_response()
        }
        Ok(false) => err(StatusCode::CONFLICT, "la Bibbia in uso non si può eliminare: scegline prima un'altra"),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

#[derive(Deserialize)]
struct SongFile {
    text: String,
    /// Songbook to put the songs in; "" = the name in the file.
    #[serde(default)]
    book: String,
}

#[derive(Deserialize)]
struct ImportSongs {
    files: Vec<SongFile>,
    /// false = only count what would happen (the preview).
    apply: bool,
}

/// VideoPsalm songbooks: per file, how many songs are new, already here, or possible duplicates; with `apply`, adds the
/// new ones. Songs already here are never touched, so an import can't undo edits or deletes made on any PC.
async fn import_songs(State(core): State<Shared>, Json(q): Json<ImportSongs>) -> Response {
    let mut out = vec![];
    let mut added = 0;
    for f in q.files {
        let mut songs = match import::videopsalm_songs(&f.text) {
            Ok(s) => s,
            Err(_) => {
                out.push(serde_json::json!({ "error": "non è un canzoniere VideoPsalm leggibile" }));
                continue;
            }
        };
        let name = songs.first().map(|s| s.book.clone()).unwrap_or_default();
        let book = f.book.trim();
        if !book.is_empty() {
            songs.iter_mut().for_each(|s| s.book = book.into());
        }
        let mut db = core.db.lock().unwrap();
        let fits = match songs.iter().map(|s| db.song_fit(s)).collect::<db::Result<Vec<_>>>() {
            Ok(f) => f,
            Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, e),
        };
        let count = |k| fits.iter().filter(|f| **f == k).count();
        out.push(serde_json::json!({ "name": name, "total": songs.len(), "new": count("new"), "present": count("present"), "duplicate": count("duplicate") }));
        if q.apply {
            let new: Vec<_> = songs.into_iter().zip(&fits).filter(|(_, f)| **f == "new").map(|(s, _)| s).collect();
            match db.import_songs(&new) {
                Ok(n) => added += n,
                Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, e),
            }
        }
    }
    if added > 0 {
        core.song_changed();
    }
    Json(serde_json::json!({ "files": out, "added": added })).into_response()
}

#[derive(Deserialize)]
struct LookupQuery {
    q: String,
}

async fn bible_lookup(State(core): State<Shared>, Query(q): Query<LookupQuery>) -> Response {
    let bible = core.bible.read().unwrap();
    let Some(b) = bible.as_ref() else { return err(StatusCode::NOT_FOUND, "nessuna Bibbia importata") };
    match b.lookup(&q.q) {
        Ok(r) => Json(serde_json::json!({ "book": r.book, "name": b.book_name(r.book), "chapter": r.chapter, "verse": r.verse, "to": r.to })).into_response(),
        // Not a reference: maybe words from a verse.
        Err(e) => {
            let verses: Vec<_> = b.search(&q.q, 20).iter().map(|v| serde_json::json!({ "book": v.0, "name": v.1, "chapter": v.2, "verse": v.3, "text": v.4 })).collect();
            (StatusCode::UNPROCESSABLE_ENTITY, Json(serde_json::json!({ "error": e, "verses": verses }))).into_response()
        }
    }
}

#[derive(Deserialize)]
struct PreviewQuery {
    song: Option<String>,
    book: Option<u8>,
    chapter: Option<u16>,
    verse: Option<u16>,
    doc: Option<String>,
}

/// A song, a Bible chapter or a PDF laid out as slides, like it would go on air, without touching what is on air
/// (the operator's preview, Settings → Generale).
async fn preview(State(core): State<Shared>, Query(q): Query<PreviewQuery>) -> Response {
    let mut l = Live::default();
    if let Some(id) = q.song {
        let Some(s) = core.db.lock().unwrap().song(&id).ok().flatten() else { return err(StatusCode::NOT_FOUND, "canto non trovato") };
        core.load_song(&mut l, s);
    } else if let (Some(book), Some(chapter)) = (q.book, q.chapter) {
        let at = (q.verse.unwrap_or(1) as usize).saturating_sub(1);
        if !core.load_chapter(&mut l, book, chapter, Some(at)) {
            return err(StatusCode::NOT_FOUND, "capitolo non trovato");
        }
    } else if let Some(hash) = &q.doc {
        let Some(d) = core.docs.lock().unwrap().get(hash).cloned() else { return err(StatusCode::NOT_FOUND, "documento non trovato") };
        core.load_doc(&mut l, &d);
    } else {
        return err(StatusCode::BAD_REQUEST, "manca il canto o il capitolo");
    }
    Json(serde_json::json!({ "kind": l.kind, "title": l.title, "subtitle": l.subtitle, "slides": l.slides, "index": l.index, "song_id": l.song_id, "book": q.book, "chapter": q.chapter, "hash": q.doc })).into_response()
}

async fn docs_list(State(core): State<Shared>) -> Json<Vec<docs::Doc>> {
    Json(core.docs.lock().unwrap().list())
}

/// Take note of files on this PC (from the dialog or a drop). Answers `{ files: [{ name, hash, doc } | { name, error }] }`.
fn link_docs(core: &Core, paths: Vec<std::path::PathBuf>) -> serde_json::Value {
    let files: Vec<_> = paths
        .iter()
        .map(|p| {
            let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
            match core.docs.lock().unwrap().link(p) {
                Ok((hash, doc)) => serde_json::json!({ "name": name, "hash": hash, "doc": doc.map(|mut d| { d.path.clear(); d }) }),
                Err(e) => serde_json::json!({ "name": name, "error": e.to_string() }),
            }
        })
        .collect();
    if files.iter().any(|f| f["doc"].is_object()) {
        core.docs_changed();
    }
    serde_json::json!({ "files": files })
}

/// Pick documents with the system's file dialog (on this PC's screen).
async fn doc_pick(State(core): State<Shared>) -> Response {
    use tauri_plugin_dialog::DialogExt;
    let app = core.app.clone();
    let picked = tokio::task::spawn_blocking(move || app.dialog().file().add_filter("PDF, MP4, WebM", &["pdf", "mp4", "m4v", "webm"]).blocking_pick_files()).await;
    let paths = picked.ok().flatten().unwrap_or_default().into_iter().filter_map(|p| p.into_path().ok()).collect();
    Json(link_docs(&core, paths)).into_response()
}

/// Files dragged onto the operator window. The webview never learns a dropped file's path, so the drop is taken here
/// and handed to the page as events.
fn drag_drop(w: &tauri::Window, e: &tauri::DragDropEvent) {
    use tauri::DragDropEvent as D;
    let (name, detail) = match e {
        D::Enter { paths, .. } if !paths.is_empty() => ("cd-drag", serde_json::json!(true)),
        D::Leave => ("cd-drag", serde_json::json!(false)),
        D::Drop { paths, .. } if !paths.is_empty() => ("cd-drop", link_docs(&w.state::<Shared>(), paths.clone())),
        _ => return,
    };
    if let Some(view) = w.app_handle().get_webview_window(w.label()) {
        if let Err(e) = view.eval(format!("dispatchEvent(new CustomEvent('{name}', {{ detail: {detail} }}))")) {
            eprintln!("drag and drop: {e}");
        }
    }
}

/// Add a stored file to the list with what pdf.js measured (page count, margins).
async fn doc_add(State(core): State<Shared>, Json(n): Json<docs::NewDoc>) -> Response {
    let r = core.docs.lock().unwrap().add(n);
    match r {
        Ok(d) => {
            core.docs_changed();
            Json(d).into_response()
        }
        Err(e) if e.kind() == std::io::ErrorKind::InvalidInput => err(StatusCode::UNPROCESSABLE_ENTITY, e),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

/// The stored file, streamed, with HTTP Range (videos can't seek without it). The type follows the extension.
async fn doc_file(State(core): State<Shared>, Path(hash): Path<String>, req: Request) -> Response {
    let Some(path) = core.docs.lock().unwrap().file(&hash) else { return StatusCode::NOT_FOUND.into_response() };
    match tower_http::services::ServeFile::new(path).try_call(req).await {
        Ok(mut res) => {
            if res.status().is_success() {
                res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=31536000, immutable"));
            }
            res.into_response()
        }
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

async fn doc_thumb(State(core): State<Shared>, Path((hash, page)): Path<(String, usize)>) -> Response {
    let path = core.docs.lock().unwrap().thumb(&hash, page);
    match path.map(std::fs::read) {
        // Not immutable: a thumbnail is rewritten when the same file is dropped again.
        Some(Ok(b)) => ([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "public, max-age=3600")], b).into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn doc_put_thumb(State(core): State<Shared>, Path((hash, page)): Path<(String, usize)>, body: Bytes) -> Response {
    let r = core.docs.lock().unwrap().put_thumb(&hash, page, &body);
    match r {
        Ok(()) => Json(serde_json::json!({ "ok": true })).into_response(),
        Err(e) if e.kind() == std::io::ErrorKind::InvalidInput => err(StatusCode::UNPROCESSABLE_ENTITY, e),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

/// Thumbnails are all in: clients reload the list (its first-page pictures).
async fn doc_ready(State(core): State<Shared>) -> Json<serde_json::Value> {
    core.docs_changed();
    Json(serde_json::json!({ "ok": true }))
}

/// Remove a document from this PC. If it is on air, the screen goes blank (its file is gone).
async fn doc_delete(State(core): State<Shared>, Path(hash): Path<String>) -> Response {
    let mut l = core.live.lock().unwrap();
    let r = core.docs.lock().unwrap().delete(&hash);
    match r {
        Ok(true) => {
            if l.pdf.as_ref().is_some_and(|v| v.hash == hash) || l.video.as_ref().is_some_and(|v| v.hash == hash) {
                l.kind.clear();
                l.title.clear();
                l.subtitle.clear();
                l.slides.clear();
                l.index = 0;
                l.pdf = None;
                l.video = None;
            }
            l.docs += 1;
            drop(l);
            core.broadcast();
            Json(serde_json::json!({ "ok": true })).into_response()
        }
        Ok(false) => Json(serde_json::json!({ "ok": true })).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

impl Core {
    /// The document list changed: clients reload it.
    fn docs_changed(&self) {
        self.live.lock().unwrap().docs += 1;
        self.broadcast();
    }
}

fn lan_ip() -> String {
    // UDP "connect" sends nothing; it just makes the OS pick the LAN interface.
    std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| s.connect("8.8.8.8:80").and_then(|_| s.local_addr()))
        .map(|a| a.ip().to_string())
        .unwrap_or_else(|_| "127.0.0.1".into())
}

/// Keeps `Live::ip` current; clients hear about it only when it changes.
/// ponytail: a cheap route lookup every 5 s; OS change notifications (if-watch) if that ever matters.
fn ip_loop(core: Shared) {
    loop {
        let ip = lan_ip();
        let changed = {
            let mut l = core.live.lock().unwrap();
            if l.ip == ip { false } else { l.ip = ip; true }
        };
        if changed {
            core.broadcast();
        }
        std::thread::sleep(std::time::Duration::from_secs(5));
    }
}

/// Dev tool, compiled out of release builds (it would expose window info to the whole LAN).
/// Debug snapshot: monitors and windows as the compositor actually placed them.
/// `curl localhost:7777/api/debug` lets us verify window placement without seeing the screen.
#[cfg(debug_assertions)]
async fn debug(State(core): State<Shared>) -> Json<serde_json::Value> {
    let app = &core.app;
    let monitors: Vec<_> = app
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| {
            serde_json::json!({
                "name": m.name(), "pos": [m.position().x, m.position().y],
                "size": [m.size().width, m.size().height], "scale": m.scale_factor(),
            })
        })
        .collect();
    let windows: Vec<_> = app
        .webview_windows()
        .iter()
        .map(|(label, w)| {
            let pos = w.outer_position().ok().map(|p| [p.x, p.y]);
            let size = w.outer_size().ok().map(|s| [s.width, s.height]);
            serde_json::json!({
                "label": label, "url": w.url().map(|u| u.to_string()).ok(), "pos": pos, "size": size,
                "monitor": w.current_monitor().ok().flatten().and_then(|m| m.name().cloned()),
                "fullscreen": w.is_fullscreen().ok(), "visible": w.is_visible().ok(),
                "scale": w.scale_factor().ok(),
            })
        })
        .collect();
    let primary = app.primary_monitor().ok().flatten().and_then(|m| m.name().cloned());
    Json(serde_json::json!({ "primary": primary, "monitors": monitors, "windows": windows }))
}

#[derive(Serialize)]
struct MonitorInfo {
    name: String,
    width: u32,
    height: u32,
    /// The operator window is on this monitor: projecting here would cover it.
    operator: bool,
}

/// Settings plus the monitors connected right now (for the output picker).
async fn get_settings(State(core): State<Shared>) -> Json<serde_json::Value> {
    let mine = operator_monitor(&core.app).map(|m| *m.position());
    let monitors: Vec<MonitorInfo> = core
        .app
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| MonitorInfo { name: m.name().cloned().unwrap_or_default(), width: m.size().width, height: m.size().height, operator: Some(*m.position()) == mine })
        .collect();
    let settings = core.settings.lock().unwrap().clone();
    let machine = core.db.lock().unwrap().machine().to_string();
    Json(serde_json::json!({ "settings": settings, "monitors": monitors, "machine": machine }))
}

/// The Settings screen's whole object, and `base`: the version it started from (its last save, or what it loaded).
#[derive(Deserialize)]
struct SaveSettings {
    settings: Settings,
    base: Settings,
}

/// Save what the Settings screen changed since `base`, on top of the current settings, so themes that sync brought
/// in while the screen was open are kept. Answers with the result. What is on air follows at once.
async fn save_settings(State(core): State<Shared>, Json(b): Json<SaveSettings>) -> Response {
    // One db lock for read, rebase and save, so a sync merge can't slip in between.
    let saved = {
        let mut db = core.db.lock().unwrap();
        match db.settings().map(|now| now.rebased(&b.base, &b.settings).validated()) {
            Ok(Ok(s)) => db.save_settings(&s).map(|_| s),
            Ok(Err(e)) => return (StatusCode::UNPROCESSABLE_ENTITY, Json(serde_json::json!({ "error": e }))).into_response(),
            Err(e) => Err(e),
        }
    };
    match saved {
        Ok(s) => Json(core.settings_changed(s)).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

/// Every version of a theme, newest first (`theme: null` = deleted). `mine` = changed on this PC.
async fn theme_history(State(core): State<Shared>, Path(id): Path<String>) -> Response {
    let db = core.db.lock().unwrap();
    match db.theme_history(&id) {
        Ok(h) => Json(h.into_iter().map(|(hlc, m, t)| serde_json::json!({ "hlc": hlc, "mine": m == db.machine(), "theme": t })).collect::<Vec<_>>()).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

async fn deleted_themes(State(core): State<Shared>) -> Response {
    match core.db.lock().unwrap().deleted_themes() {
        Ok(list) => Json(list.into_iter().map(|(hlc, t)| serde_json::json!({ "hlc": hlc, "theme": t })).collect::<Vec<_>>()).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

/// The Logo button's menu (operator window or phone): make a logo the active one (`""` = none).
#[derive(Deserialize)]
struct LogoBody {
    active: String,
}

async fn set_logo(State(core): State<Shared>, Json(b): Json<LogoBody>) -> Response {
    let saved = {
        let mut db = core.db.lock().unwrap();
        db.settings().and_then(|mut s| {
            s.active_logo = b.active;
            let s = s.validated().map_err(rusqlite::Error::InvalidParameterName)?;
            db.save_settings(&s).map(|_| s)
        })
    };
    match saved {
        Ok(s) => Json(core.settings_changed(s)).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

/// Bring back an old version of a theme (or a deleted theme) as a new change. Answers with the new settings.
async fn restore_theme(State(core): State<Shared>, Path(id): Path<String>, Json(b): Json<RestoreBody>) -> Response {
    let r = core.db.lock().unwrap().restore_theme(&id, &b.hlc);
    match r {
        Ok(Some(s)) => Json(core.settings_changed(s)).into_response(),
        Ok(None) => err(StatusCode::NOT_FOUND, "versione non trovata"),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

impl Core {
    /// Settings were saved on this PC: use them, put what is on air in its new theme, push soon, move the projector.
    fn settings_changed(&self, s: Settings) -> Settings {
        let old = std::mem::replace(&mut *self.settings.lock().unwrap(), s.clone());
        let moved = old.output_monitor != s.output_monitor;
        let mut l = self.live.lock().unwrap();
        // Songbook colours ride on the songbook list: make every client reload it.
        l.library += u64::from(old.book_colors != s.book_colors);
        self.retheme(&mut l);
        drop(l);
        self.broadcast();
        let _ = self.kick.send(false);
        if moved {
            if let Err(e) = place_output(&self.app, &s.output_monitor) {
                eprintln!("could not move the output window: {e}");
            }
        }
        s
    }
}

/// Pick the shared folder with the system's folder dialog (on this PC's screen), then sync at once.
async fn sync_pick(State(core): State<Shared>) -> Response {
    use tauri_plugin_dialog::DialogExt;
    let app = core.app.clone();
    let picked = tokio::task::spawn_blocking(move || app.dialog().file().set_title("Cartella condivisa per la sincronizzazione").blocking_pick_folder()).await;
    let Some(path) = picked.ok().flatten().and_then(|p| p.into_path().ok()) else { return Json(serde_json::json!({ "cancelled": true })).into_response() };
    let folder = path.to_string_lossy().to_string();
    if let Err(e) = set_folder(core.clone(), folder.clone()).await {
        return err(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    let _ = core.kick.send(true);
    Json(serde_json::json!({ "folder": folder })).into_response()
}

/// Recent sync rounds, newest first.
async fn sync_log(State(core): State<Shared>) -> Json<Vec<Round>> {
    Json(core.rounds())
}

async fn sync_now(State(core): State<Shared>) -> Json<serde_json::Value> {
    let _ = core.kick.send(true);
    Json(serde_json::json!({ "ok": true }))
}

/// The operator's answer after a long time offline: send the unsent edits (`keep`) or discard them and resync from the folder.
async fn sync_away(State(core): State<Shared>, Json(a): Json<AwayAnswer>) -> Response {
    // Off the async threads: the job lock may wait, and the backup copies the whole library.
    match tokio::task::spawn_blocking(move || answer_away(&core, a.keep)).await {
        Ok(Ok(())) => Json(serde_json::json!({ "ok": true })).into_response(),
        Ok(Err(e)) => err(StatusCode::CONFLICT, e),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

fn answer_away(core: &Core, keep: bool) -> Result<(), String> {
    let _job = core.job.lock().unwrap(); // never during a backup, restore or sync round
    if core.live.lock().unwrap().sync.state != "away" {
        return Ok(()); // already answered
    }
    if keep {
        core.db.lock().unwrap().set_sync_ok(docs::now_ms()).map_err(|e| e.to_string())?;
    } else {
        // Never wipe what can't be rebuilt: the folder must be there, and a backup comes first.
        let folder = core.db.lock().unwrap().sync_folder().map_err(|e| e.to_string())?;
        if !sync::has_changes(std::path::Path::new(&folder)) {
            return Err("cartella non raggiungibile".into());
        }
        backup::make(&core.db, &core.backups, "manual")?;
        core.db.lock().unwrap().reset_synced().map_err(|e| e.to_string())?;
        *core.bible.write().unwrap() = None;
        core.synced(sync::Outcome { touched: db::Touched { songs: true, settings: true, bible: true, ..Default::default() }, ..Default::default() });
    }
    core.set_sync(|s| (s.state, s.away) = ("ok".into(), vec![]));
    let _ = core.kick.send(true);
    Ok(())
}

#[derive(Deserialize)]
struct AwayAnswer {
    keep: bool,
}

/// Stop syncing on this PC. The folder and the library are left as they are.
async fn sync_stop(State(core): State<Shared>) -> Response {
    if let Err(e) = set_folder(core, String::new()).await {
        return err(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    Json(serde_json::json!({ "ok": true })).into_response()
}

/// Change the sync folder ("" = stop). Waits for a running round: one still writing to the old folder would mark its
/// push as done, so the new folder would never get this PC's library.
async fn set_folder(core: Shared, folder: String) -> Result<(), String> {
    let set = move || {
        let _job = core.job.lock().unwrap();
        core.db.lock().unwrap().set_sync_folder(&folder).map_err(|e| e.to_string())?;
        let state = if folder.is_empty() { "off" } else { "ok" };
        core.set_sync(|s| *s = SyncState { folder, state: state.into(), ..Default::default() });
        Ok(())
    };
    tokio::task::spawn_blocking(set).await.map_err(|e| e.to_string())?
}

const BACKUP_FAILED: &str = "Backup non riuscito: ";

/// Background sync: at startup, a few seconds after a local change, on "Sincronizza ora", and every 2 minutes.
/// Never on the live path: a slow or missing folder only shows up as the header dot.
fn sync_loop(core: Shared, rx: mpsc::Receiver<bool>) {
    use std::time::Duration;
    loop {
        let job = core.job.lock().unwrap();
        let folder = core.db.lock().unwrap().sync_folder().unwrap_or_default(); // after the lock: never a folder just changed
        // First thing of the day: a backup, even with sync off. If it fails, no sync until it works.
        core.set_sync(|s| s.busy = "backup".into());
        let backed_up = backup::daily(&core.db, &core.backups);
        core.set_sync(|s| s.busy.clear());
        match &backed_up {
            Ok(_) => core.set_sync(|s| {
                if !s.backup_error.is_empty() {
                    s.backup_error.clear();
                    if s.message.starts_with(BACKUP_FAILED) {
                        (s.state, s.message) = (if s.folder.is_empty() { "off" } else { "ok" }.into(), String::new());
                    }
                }
            }),
            Err(e) => {
                let msg = format!("{BACKUP_FAILED}{e}");
                eprintln!("{msg}");
                if core.rounds().first().is_none_or(|r| r.error != msg) {
                    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
                    core.log_round(Round { at: now, pushed: 0, applied: vec![], more: 0, error: msg.clone() });
                }
                core.set_sync(|s| {
                    s.backup_error = msg.clone();
                    if !s.folder.is_empty() {
                        (s.state, s.message) = ("error".into(), msg.clone());
                    }
                });
            }
        }
        let syncing = backed_up.is_ok() && !folder.is_empty();
        if syncing {
            core.set_sync(|s| (s.progress, s.busy) = (Some(0), "sync".into()));
            // Tell clients only when the whole percentage changes.
            let report = |p: u8| {
                if core.live.lock().unwrap().sync.progress != Some(p) {
                    core.set_sync(|s| s.progress = Some(p));
                }
            };
            let result = sync::run(&core.db, std::path::Path::new(&folder), &core.assets, &report);
            core.set_sync(|s| (s.progress, s.busy) = (None, String::new()));
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
            match result {
                Ok(sync::Outcome { away: Some(unsent), .. }) => {
                    let items = {
                        let db = core.db.lock().unwrap();
                        // One line per item, as it is now (a song created then deleted is one "deleted" line).
                        let mut seen = std::collections::HashSet::new();
                        let latest: Vec<_> = unsent.iter().rev().filter(|e| seen.insert((&e.kind, &e.id))).collect();
                        latest.into_iter().rev().map(|e| AwayItem { kind: e.kind.clone(), label: db.away_label(e).unwrap_or_default(), deleted: e.data.is_none() }).collect()
                    };
                    core.set_sync(|s| (s.state, s.away) = ("away".into(), items));
                }
                Ok(mut o) => {
                    let mut applied = std::mem::take(&mut o.touched.applied);
                    let more = applied.len().saturating_sub(LOG_ITEMS);
                    applied.truncate(LOG_ITEMS);
                    // Files held back are retried every round: log them when they change, not every 2 minutes.
                    let problems = std::mem::take(&mut o.problems).join("; ");
                    let news = !problems.is_empty() && core.rounds().first().is_none_or(|r| r.error != problems);
                    if o.pushed > 0 || !applied.is_empty() || news {
                        core.log_round(Round { at: now, pushed: o.pushed, applied, more, error: problems.clone() });
                    }
                    core.synced(o);
                    core.set_sync(|s| (s.state, s.message, s.last) = ("ok".into(), problems, now));
                }
                Err(e) => {
                    eprintln!("sync: {e}");
                    // A folder that stays offline fails every round: log it once, not every 2 minutes.
                    if core.rounds().first().is_none_or(|r| r.error != e.to_string()) {
                        core.log_round(Round { at: now, pushed: 0, applied: vec![], more: 0, error: e.to_string() });
                    }
                    core.set_sync(|s| (s.state, s.message) = ("error".into(), e.to_string()));
                }
            }
        }
        drop(job);
        match rx.recv_timeout(Duration::from_secs(120)) {
            // A local change: wait for the edits to settle, then push them together.
            // Stops early on "sync now"; a disconnect is caught on the next turn.
            Ok(false) => while let Ok(false) = rx.recv_timeout(Duration::from_secs(5)) {},
            Ok(true) | Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn backups_json(core: &Core) -> Response {
    let keep = core.db.lock().unwrap().backup_keep().unwrap_or(10);
    Json(serde_json::json!({ "keep": keep, "dir": core.backups.to_string_lossy(), "list": backup::list(&core.backups) })).into_response()
}

async fn backups_get(State(core): State<Shared>) -> Response {
    backups_json(&core)
}

/// Run `f` with the job lock, marking the core busy; refuses while a sync round or another backup is running.
#[allow(clippy::result_large_err)] // until the routes share a small error type
fn exclusive<T>(core: &Core, busy: &str, f: impl FnOnce() -> Result<T, String>) -> Result<T, Response> {
    let Ok(_job) = core.job.try_lock() else { return Err(err(StatusCode::CONFLICT, "Sincronizzazione o backup in corso")) };
    core.set_sync(|s| s.busy = busy.into());
    let r = f();
    core.set_sync(|s| s.busy.clear());
    r.map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e))
}

async fn backup_now(State(core): State<Shared>) -> Response {
    match exclusive(&core, "backup", || backup::make(&core.db, &core.backups, "manual")) {
        Ok(_) => backups_json(&core),
        Err(r) => r,
    }
}

#[derive(Deserialize)]
struct KeepBody {
    n: usize,
}

async fn backups_keep(State(core): State<Shared>, Json(b): Json<KeepBody>) -> Response {
    let n = b.n.clamp(1, 100);
    if let Err(e) = core.db.lock().unwrap().set_backup_keep(n) {
        return err(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    backup::trim(&core.backups, n);
    backups_json(&core)
}

/// Bring a backup's songs, themes, defaults and Bibles back as new edits (see backup.rs). Refused while sync is on.
async fn backup_restore(State(core): State<Shared>, Path(name): Path<String>) -> Response {
    let r = exclusive(&core, "restore", || {
        if !core.db.lock().unwrap().sync_folder().unwrap_or_default().is_empty() {
            return Err("Per ripristinare un backup spegni prima la sincronizzazione".into());
        }
        backup::make(&core.db, &core.backups, "restore")?;
        backup::restore(&mut core.db.lock().unwrap(), &core.backups, &name, &core.assets)
    });
    let counts = match r {
        Ok(c) => c,
        Err(r) => return r,
    };
    let (s, bible) = {
        let db = core.db.lock().unwrap();
        (db.settings().unwrap_or_default(), db.bible().ok().flatten())
    };
    *core.settings.lock().unwrap() = s;
    core.synced(sync::Outcome { touched: db::Touched { songs: true, settings: true, bible: true, applied: vec![], ..Default::default() }, bible, pushed: 0, ..Default::default() });
    core.broadcast();
    Json(counts).into_response()
}

const MAX_ASSET: usize = 25 * 1024 * 1024;

/// Image type from its first bytes. Only these are accepted (they end up in `<img>` / CSS on every screen).
fn image_type(b: &[u8]) -> Option<&'static str> {
    match b {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

/// Store an image by its SHA-256 (same name on every machine, so sync can share it as `assets/<sha256>`).
async fn upload_asset(State(core): State<Shared>, body: Bytes) -> Response {
    use sha2::{Digest, Sha256};
    if image_type(&body).is_none() {
        return err(StatusCode::UNSUPPORTED_MEDIA_TYPE, "usa un'immagine PNG, JPEG, WebP o GIF");
    }
    let hash: String = Sha256::digest(&body).iter().map(|b| format!("{b:02x}")).collect();
    let path = core.assets.join(&hash);
    if !path.exists() {
        let tmp = path.with_extension("part");
        if let Err(e) = std::fs::write(&tmp, &body).and_then(|_| std::fs::rename(&tmp, &path)) {
            return err(StatusCode::INTERNAL_SERVER_ERROR, e);
        }
    }
    Json(serde_json::json!({ "hash": hash })).into_response()
}

async fn get_asset(State(core): State<Shared>, Path(hash): Path<String>) -> Response {
    if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
        return StatusCode::NOT_FOUND.into_response();
    }
    match std::fs::read(core.assets.join(&hash)) {
        Ok(b) => {
            let mime = image_type(&b).unwrap_or("application/octet-stream");
            ([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, "public, max-age=31536000, immutable")], b).into_response()
        }
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Serves the built UI (embedded in the binary) to phones. In `tauri dev` use Vite on :1420 instead.
async fn asset(State(core): State<Shared>, uri: Uri) -> Response {
    let path = match uri.path() {
        "/" => "/index.html",
        p => p,
    };
    match core.app.asset_resolver().get(path.to_string()) {
        Some(a) => ([(header::CONTENT_TYPE, a.mime_type)], a.bytes).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

fn open_library(app: &tauri::App) -> Result<(Db, Option<BibleIndex>), Box<dyn std::error::Error>> {
    let dir = app.path().app_data_dir()?;
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("library.sqlite");
    let db = Db::open(&path)?;
    let bible = db.bible()?.map(BibleIndex::new);
    eprintln!("library {path:?}: {} songs, machine {}", db.song_count()?, db.machine());
    Ok((db, bible))
}

#[derive(Deserialize)]
struct AutoBody {
    on: bool,
}

async fn update_auto(State(core): State<Shared>, Json(b): Json<AutoBody>) -> Response {
    if let Err(e) = core.db.lock().unwrap().set_update_auto(b.on) {
        return err(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    {
        let mut l = core.live.lock().unwrap();
        l.update.auto = b.on;
        if !b.on {
            (l.update.version, l.update.notes) = Default::default();
        }
    }
    core.broadcast();
    if b.on {
        tauri::async_runtime::spawn(update::check_quietly(core));
    }
    Json(serde_json::json!({ "ok": true })).into_response()
}

async fn update_check(State(core): State<Shared>) -> Response {
    match update::check(&core).await {
        Ok(found) => Json(serde_json::json!({ "found": found })).into_response(),
        Err(e) => {
            eprintln!("update check: {e}");
            err(StatusCode::BAD_GATEWAY, "Controllo non riuscito: verifica la connessione")
        }
    }
}

#[allow(clippy::result_large_err)]
async fn update_install(State(core): State<Shared>) -> Response {
    match tokio::task::spawn_blocking(move || exclusive(&core, "update", || update::install(&core))).await {
        Ok(Ok(())) => Json(serde_json::json!({ "ok": true })).into_response(),
        Ok(Err(r)) => r,
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

/// POSTs that phones may not make: sync, backups and updates.
fn local_only(path: &str) -> bool {
    ["/api/sync/", "/api/backups", "/api/update/"].iter().any(|p| path.starts_with(p))
}

/// A POST from a web page open in a browser on this PC also comes from loopback, and a form POST needs no preflight.
/// So a request that names an origin must be the app's own pages or this server's (phones, the page it serves).
fn origin_ok(origin: Option<&[u8]>, host: Option<&[u8]>) -> bool {
    match origin {
        None => true, // not a browser page (curl, the app's own requests without Origin)
        Some(o) => matches!(o, b"http://tauri.localhost" | b"tauri://localhost") || host.is_some_and(|h| o.strip_prefix(b"http://") == Some(h)),
    }
}

/// Sync and backups change or wipe the whole library, an update restarts the app: only from this PC (its window talks to 127.0.0.1), never from a
/// phone on the Wi-Fi (no PIN). In `vite` dev every request comes through the proxy, so this doesn't apply there.
async fn pc_only(axum::extract::ConnectInfo(peer): axum::extract::ConnectInfo<std::net::SocketAddr>, req: Request, next: Next) -> Response {
    let p = req.uri().path();
    if req.method() == Method::POST && local_only(p) {
        let h = req.headers();
        let origin = h.get(header::ORIGIN).map(|v| v.as_bytes());
        if !peer.ip().is_loopback() || !origin_ok(origin, h.get(header::HOST).map(|v| v.as_bytes())) {
            return err(StatusCode::FORBIDDEN, "Si può fare solo dal PC");
        }
    }
    next.run(req).await
}

/// The packaged app's pages are served from `tauri.localhost` (Windows) or `tauri://` (Linux), so their calls to this
/// server are cross-origin and the webview drops the replies without these headers. Only those two origins are allowed,
/// so a website open in a browser can't read the library.
async fn app_cors(req: Request, next: Next) -> Response {
    let origin = req.headers().get(header::ORIGIN)
        .filter(|o| matches!(o.as_bytes(), b"http://tauri.localhost" | b"tauri://localhost")).cloned();
    let preflight = req.method() == Method::OPTIONS;
    let mut res = if preflight && origin.is_some() { StatusCode::NO_CONTENT.into_response() } else { next.run(req).await };
    if let Some(origin) = origin {
        let h = res.headers_mut();
        h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
        if preflight {
            h.insert(header::ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static("GET, POST"));
            h.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static("content-type"));
        }
    }
    res
}

/// Position of the monitor the operator window is on (falling back to the one at the origin).
/// Wayland/GNOME reports no primary monitor, so this is how we tell "the operator's screen" apart.
fn operator_monitor(app: &tauri::AppHandle) -> Option<tauri::Monitor> {
    app.get_webview_window("main").and_then(|w| w.current_monitor().ok().flatten())
}

/// Put the projector window on `wanted` (a monitor name; "" or not connected = automatic: the first monitor the
/// operator window isn't on). With no such monitor it becomes a small preview window.
fn place_output(app: &tauri::AppHandle, wanted: &str) -> tauri::Result<()> {
    let monitors = app.available_monitors()?;
    let mine = operator_monitor(app).map(|m| *m.position()).unwrap_or_default();
    let target = monitors
        .iter()
        .find(|m| !wanted.is_empty() && m.name().is_some_and(|n| n == wanted))
        .or_else(|| monitors.iter().find(|m| *m.position() != mine));
    let w = match app.get_webview_window("output") {
        Some(w) => w,
        None => WebviewWindowBuilder::new(app, "output", WebviewUrl::App("index.html#/output".into()))
            .title("ChurchDisplay — Output")
            .inner_size(960.0, 540.0)
            .build()?,
    };
    match target {
        Some(m) => {
            // Wayland ignores app-set positions, so ask the compositor for fullscreen on that monitor.
            // Leave fullscreen first: GNOME keeps a fullscreen window where it is otherwise.
            if w.is_fullscreen()? {
                w.set_fullscreen(false)?;
            }
            w.set_decorations(false)?;
            w.set_fullscreen_on_monitor(m.position().cast::<f64>())?;
        }
        None => {
            w.set_fullscreen(false)?;
            w.set_decorations(true)?;
            w.set_size(tauri::LogicalSize::new(960.0, 540.0))?;
        }
    }
    Ok(())
}

fn main() {
    // WebKitGTK's DMABUF renderer played video with sound but no picture (see kb/video.md). Set before any webview or
    // thread exists; a value already in the environment wins, so `=0` turns it back on.
    #[cfg(target_os = "linux")]
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
    // Debug builds get their own data folder (library, settings, sync folder), never the installed app's.
    let mut context = tauri::generate_context!();
    if cfg!(debug_assertions) {
        context.config_mut().identifier.push_str("-dev");
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let (tx, _) = broadcast::channel(16);
            let t = std::time::Instant::now();
            let (db, bible) = open_library(app)?;
            eprintln!("library ready in {:?}", t.elapsed());
            let settings = db.settings()?;
            let output_monitor = settings.output_monitor.clone();
            let assets = app.path().app_data_dir()?.join("assets");
            std::fs::create_dir_all(&assets)?;
            let folder = db.sync_folder()?;
            let docs = docs::Docs::open(app.path().app_data_dir()?.join("docs"))?;
            let (kick, kicked) = mpsc::channel();
            let core = Arc::new(Core {
                db: Mutex::new(db), bible: RwLock::new(bible), kick, live: Default::default(), settings: Mutex::new(settings), docs: Mutex::new(docs), assets,
                phones: AtomicUsize::new(0), tx, app: app.handle().clone(), job: Mutex::new(()), backups: app.path().app_data_dir()?.join("backups"),
            });
            {
                let mut l = core.live.lock().unwrap();
                core.retheme(&mut l);
                let start = core.settings.lock().unwrap().startup_screen.clone();
                (l.blank, l.logo) = (start == "blank", start == "logo");
            }
            core.live.lock().unwrap().sync = SyncState { state: if folder.is_empty() { "off" } else { "ok" }.into(), folder, ..Default::default() };
            core.live.lock().unwrap().update.auto = core.db.lock().unwrap().update_auto()?;
            // Libraries from before sync, or from before several Bibles: log their Bibles once, so other PCs get them.
            let (unlogged, active) = core.db.lock().unwrap().unlogged_bibles()?;
            for t in unlogged {
                let b = core.db.lock().unwrap().bible_named(&t)?;
                if let Some(Err(e)) = b.map(|b| sync::publish_bible(&core.db, &core.assets, &b)) {
                    eprintln!("could not prepare the Bible {t} for sync: {e}");
                }
            }
            if active {
                let mut db = core.db.lock().unwrap();
                if let Some(b) = db.bible()? {
                    db.use_bible(&b.translation, true)?;
                }
            }
            let c = core.clone();
            std::thread::spawn(move || sync_loop(c, kicked));
            let c = core.clone();
            std::thread::spawn(move || ip_loop(c));
            let c = core.clone();
            std::thread::spawn(move || update::check_loop(c));
            let router = Router::new().route("/ws", get(ws)).route("/api/songs", get(songs).post(save_song))
                .route("/api/songs/deleted", get(deleted_songs))
                .route("/api/songs/{id}", get(song_detail))
                .route("/api/songs/{id}/delete", post(delete_song))
                .route("/api/songs/{id}/restore", post(restore_song))
                .route("/api/themes/deleted", get(deleted_themes))
                .route("/api/themes/{id}/history", get(theme_history))
                .route("/api/themes/{id}/restore", post(restore_theme))
                .route("/api/songbooks", get(songbooks))
                .route("/api/bible", get(bible_books))
                .route("/api/bible/lookup", get(bible_lookup))
                .route("/api/preview", get(preview))
                .route("/api/bibles", get(bibles).post(add_bible).layer(DefaultBodyLimit::max(MAX_IMPORT)))
                .route("/api/bibles/use", post(use_bible))
                .route("/api/bibles/delete", post(delete_bible))
                .route("/api/import/songs", post(import_songs).layer(DefaultBodyLimit::max(MAX_IMPORT)))
                .route("/api/settings", get(get_settings).post(save_settings))
                .route("/api/logo", post(set_logo))
                .route("/api/assets", post(upload_asset).layer(DefaultBodyLimit::max(MAX_ASSET)))
                .route("/api/assets/{hash}", get(get_asset))
                .route("/api/docs", get(docs_list).post(doc_add))
                .route("/api/docs/pick", post(doc_pick))
                .route("/api/docs/ready", post(doc_ready))
                .route("/api/docs/{hash}/file", get(doc_file))
                .route("/api/docs/{hash}/delete", post(doc_delete))
                .route("/api/docs/{hash}/thumb/{page}", get(doc_thumb).post(doc_put_thumb).layer(DefaultBodyLimit::max(MAX_ASSET)))
                .route("/api/backups", get(backups_get).post(backup_now))
                .route("/api/backups/keep", post(backups_keep))
                .route("/api/backups/{name}/restore", post(backup_restore))
                .route("/api/update/auto", post(update_auto))
                .route("/api/update/check", post(update_check))
                .route("/api/update/install", post(update_install))
                .route("/api/sync/pick", post(sync_pick))
                .route("/api/sync/now", post(sync_now))
                .route("/api/sync/away", post(sync_away))
                .route("/api/sync/log", get(sync_log))
                .route("/api/sync/stop", post(sync_stop));
            #[cfg(debug_assertions)]
            let router = router.route("/api/debug", get(debug));
            let core_for_watch = core.clone();
            app.manage(core.clone());
            let router = router.fallback(asset).layer(middleware::from_fn(app_cors)).layer(middleware::from_fn(pc_only)).with_state(core);
            tauri::async_runtime::spawn(async move {
                let l = tokio::net::TcpListener::bind(("0.0.0.0", port())).await.unwrap_or_else(|e| panic!("port {}: {e}", port()));
                axum::serve(l, router.into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap();
            });
            if headless() {
                if let Some(w) = app.get_webview_window("main") {
                    w.hide()?;
                }
            } else {
                place_output(app.handle(), &output_monitor)?;
                // Tauri has no monitor-plugged event: watch the monitor list and re-place the projector when it changes.
                let c = core_for_watch;
                std::thread::spawn(move || {
                    let layout = |app: &tauri::AppHandle| -> Vec<(Option<String>, i32, i32)> {
                        app.available_monitors().unwrap_or_default().iter().map(|m| (m.name().cloned(), m.position().x, m.position().y)).collect()
                    };
                    let mut seen = layout(&c.app);
                    loop {
                        std::thread::sleep(std::time::Duration::from_secs(2));
                        let now = layout(&c.app);
                        if now != seen {
                            seen = now;
                            let wanted = c.settings.lock().unwrap().output_monitor.clone();
                            if let Err(e) = place_output(&c.app, &wanted) {
                                eprintln!("could not move the output window after a monitor change: {e}");
                            }
                        }
                    }
                });
            }
            Ok(())
        })
        .on_window_event(|w, e| {
            if let (true, WindowEvent::DragDrop(d)) = (w.label() == "main", e) {
                drag_drop(w, d);
            }
            if w.label() == "main" && matches!(e, WindowEvent::CloseRequested { .. }) {
                w.app_handle().exit(0);
            }
        })
        .run(context)
        .expect("error while running ChurchDisplay");
}

#[cfg(test)]
mod tests {
    #[test]
    fn phones_cannot_install_updates() {
        assert!(super::local_only("/api/update/install") && super::local_only("/api/update/auto"));
        assert!(!super::local_only("/api/songs"));
    }

    /// Every error the pages read is `{error}` JSON with its status.
    #[tokio::test]
    async fn errors_are_json() {
        use super::{header, StatusCode};
        let r = super::err(StatusCode::UNSUPPORTED_MEDIA_TYPE, "usa un'immagine");
        assert_eq!(r.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
        assert_eq!(r.headers()[header::CONTENT_TYPE], "application/json");
        let body = axum::body::to_bytes(r.into_body(), 1 << 16).await.unwrap();
        assert_eq!(serde_json::from_slice::<serde_json::Value>(&body).unwrap(), serde_json::json!({ "error": "usa un'immagine" }));
    }

    #[test]
    fn web_pages_cannot_post_to_the_pc_only_routes() {
        use super::origin_ok;
        assert!(origin_ok(None, Some(b"127.0.0.1:7777")));
        assert!(origin_ok(Some(b"http://127.0.0.1:7777"), Some(b"127.0.0.1:7777")));
        assert!(origin_ok(Some(b"http://tauri.localhost"), Some(b"127.0.0.1:7777")));
        assert!(!origin_ok(Some(b"https://evil.example"), Some(b"127.0.0.1:7777")));
        assert!(!origin_ok(Some(b"http://evil.example"), Some(b"127.0.0.1:7777")));
        assert!(!origin_ok(Some(b"null"), None));
    }
}
