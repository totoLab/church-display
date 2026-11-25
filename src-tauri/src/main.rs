#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod bible;
mod db;
mod import;
mod settings;

use axum::{
    body::Bytes,
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        DefaultBodyLimit, Path, Query, State,
    },
    http::{header, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use bible::BibleIndex;
use db::Db;
use serde::{Deserialize, Serialize};
use settings::{Settings, Theme};
use std::sync::{atomic::{AtomicUsize, Ordering}, Arc, Mutex};
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tokio::sync::broadcast;

const PORT: u16 = 7777; // ponytail: fixed port; make it a setting if it ever clashes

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
    /// "song" | "bible" | "" (nothing yet).
    kind: String,
    title: String,
    subtitle: String,
    slides: Vec<Slide>,
    index: usize,
    blank: bool,
    logo: bool,
    /// Phones currently connected to the remote.
    phones: usize,
    /// Bible only: the chapter on screen, so Next/Prev can roll into the next/previous one.
    #[serde(skip)]
    chapter: Option<(u8, u16)>,
    /// The theme on air: the operator's live choice, else the content's default (see `Settings::theme_for`).
    theme: Theme,
    /// Songbook of the song on air (picks its default theme).
    #[serde(skip)]
    book: String,
    /// Theme picked live by the operator; cleared when new content goes on air.
    #[serde(skip)]
    chosen: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum Cmd {
    Next,
    Prev,
    Goto { index: usize },
    Blank,
    Logo,
    ShowSong { id: String },
    ShowVerse { book: u8, chapter: u16, verse: u16 },
    /// Switch the theme on air (`None` = back to the content's default). Defaults are not changed.
    SetTheme { id: Option<String> },
}

struct Core {
    db: Mutex<Db>,
    bible: Option<BibleIndex>,
    live: Mutex<Live>,
    /// Lock order: `live` before `settings`, never the other way round.
    settings: Mutex<Settings>,
    assets: std::path::PathBuf,
    phones: AtomicUsize,
    tx: broadcast::Sender<String>,
    app: tauri::AppHandle,
}
type Shared = Arc<Core>;

impl Core {
    fn state_json(&self) -> String {
        serde_json::to_string(&*self.live.lock().unwrap()).unwrap()
    }

    fn retheme(&self, l: &mut Live) {
        l.theme = self.settings.lock().unwrap().theme_for(&l.kind, &l.book, l.chosen.as_deref());
    }

    fn broadcast(&self) {
        let _ = self.tx.send(self.state_json());
    }

    /// Put a Bible chapter on the live state, pointing at `index`.
    fn load_chapter(&self, l: &mut Live, book: u8, chapter: u16, index: Option<usize>) -> bool {
        let Some(b) = &self.bible else { return false };
        let Some(verses) = b.chapter(book, chapter) else { return false };
        let name = b.book_name(book);
        l.kind = "bible".into();
        l.title = format!("{name} {chapter}");
        l.subtitle = b.translation.clone();
        l.slides = verses
            .iter()
            .map(|v| Slide { label: format!("{}:{}", v.2, v.3), text: v.4.clone(), reference: format!("{name} {}:{}", v.2, v.3) })
            .collect();
        l.index = index.unwrap_or(l.slides.len() - 1).min(l.slides.len() - 1);
        l.chapter = Some((book, chapter));
        true
    }

    fn apply(&self, cmd: Cmd) {
        {
            let mut l = self.live.lock().unwrap();
            match cmd {
                Cmd::Next if l.index + 1 < l.slides.len() => l.index += 1,
                Cmd::Next => {
                    // Past the last verse: continue into the next chapter (or book).
                    let next = l.chapter.and_then(|(b, c)| self.bible.as_ref()?.next_chapter(b, c));
                    if let Some((b, c)) = next {
                        self.load_chapter(&mut l, b, c, Some(0));
                    }
                }
                Cmd::Prev if l.index > 0 => l.index -= 1,
                Cmd::Prev => {
                    let prev = l.chapter.and_then(|(b, c)| self.bible.as_ref()?.prev_chapter(b, c));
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
                }
                Cmd::Logo => {
                    l.logo = !l.logo;
                    l.blank = false;
                }
                Cmd::ShowSong { id } => match self.db.lock().unwrap().song(&id).ok().flatten() {
                    Some(s) => {
                        l.kind = "song".into();
                        l.title = s.title.clone();
                        l.subtitle = if s.number > 0 { format!("{} · {}", s.book, s.number) } else { s.book.clone() };
                        l.slides = s.sections.iter().map(|x| Slide { label: x.label.clone(), text: x.text.clone(), reference: String::new() }).collect();
                        l.index = 0;
                        l.chapter = None;
                        l.book = s.book;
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
                    l.chosen = None;
                    l.blank = false;
                    l.logo = false;
                    self.retheme(&mut l);
                }
                Cmd::SetTheme { id } => {
                    l.chosen = id;
                    self.retheme(&mut l);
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
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn songbooks(State(core): State<Shared>) -> Json<serde_json::Value> {
    let books = core.db.lock().unwrap().songbooks().unwrap_or_default();
    Json(books.iter().map(|(name, count)| serde_json::json!({ "name": name, "count": count })).collect())
}

async fn bible_books(State(core): State<Shared>) -> Json<serde_json::Value> {
    match &core.bible {
        Some(b) => Json(serde_json::json!({ "translation": b.translation, "books": b.books })),
        None => Json(serde_json::json!({ "translation": "", "books": [] })),
    }
}

#[derive(Deserialize)]
struct LookupQuery {
    q: String,
}

async fn bible_lookup(State(core): State<Shared>, Query(q): Query<LookupQuery>) -> Response {
    let Some(b) = &core.bible else { return (StatusCode::NOT_FOUND, Json(serde_json::json!({ "error": "nessuna Bibbia importata" }))).into_response() };
    match b.lookup(&q.q) {
        Ok(r) => Json(serde_json::json!({ "book": r.book, "name": b.book_name(r.book), "chapter": r.chapter, "verse": r.verse, "to": r.to })).into_response(),
        Err(e) => (StatusCode::UNPROCESSABLE_ENTITY, Json(serde_json::json!({ "error": e }))).into_response(),
    }
}

async fn info() -> Json<serde_json::Value> {
    // UDP "connect" sends nothing; it just makes the OS pick the LAN interface.
    let ip = std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| s.connect("8.8.8.8:80").and_then(|_| s.local_addr()))
        .map(|a| a.ip().to_string())
        .unwrap_or_else(|_| "127.0.0.1".into());
    Json(serde_json::json!({ "ip": ip, "port": PORT }))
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

async fn get_settings(State(core): State<Shared>) -> Json<serde_json::Value> {
    let settings = core.settings.lock().unwrap().clone();
    Json(serde_json::json!({ "settings": settings }))
}

/// Replace all settings (the Settings screen sends the whole object). What is on air follows at once.
async fn save_settings(State(core): State<Shared>, Json(s): Json<Settings>) -> Response {
    let s = match s.validated() {
        Ok(s) => s,
        Err(e) => return (StatusCode::UNPROCESSABLE_ENTITY, Json(serde_json::json!({ "error": e }))).into_response(),
    };
    if let Err(e) = core.db.lock().unwrap().save_settings(&s) {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))).into_response();
    }
    *core.settings.lock().unwrap() = s.clone();
    core.retheme(&mut core.live.lock().unwrap());
    core.broadcast();
    Json(s).into_response()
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
        return (StatusCode::UNSUPPORTED_MEDIA_TYPE, Json(serde_json::json!({ "error": "usa un'immagine PNG, JPEG, WebP o GIF" }))).into_response();
    }
    let hash: String = Sha256::digest(&body).iter().map(|b| format!("{b:02x}")).collect();
    let path = core.assets.join(&hash);
    if !path.exists() {
        let tmp = path.with_extension("part");
        if let Err(e) = std::fs::write(&tmp, &body).and_then(|_| std::fs::rename(&tmp, &path)) {
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))).into_response();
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

// ponytail: until there is an import screen, an empty library is filled on first run from the VideoPsalm *.json
// and `bible.json` in $CHURCHDISPLAY_SONGS (default: ../samples). Only when empty, so edits survive restarts.
fn library_dir() -> String {
    std::env::var("CHURCHDISPLAY_SONGS").unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../samples").into())
}

fn first_run_import(db: &mut Db) -> db::Result<()> {
    let dir = std::path::PathBuf::from(library_dir());
    if db.song_count()? == 0 {
        let songs: Vec<_> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "json") && !p.ends_with("bible.json"))
            .flat_map(|p| match std::fs::read_to_string(&p).map(|s| import::videopsalm_songs(&s)) {
                Ok(Ok(s)) => s,
                e => {
                    eprintln!("skipping {p:?}: {e:?}");
                    vec![]
                }
            })
            .collect();
        eprintln!("imported {} songs from {dir:?}", db.import_songs(&songs)?);
    }
    if db.bible()?.is_none() {
        let path = dir.join("bible.json");
        if let Ok(src) = std::fs::read_to_string(&path) {
            match import::json_bible(&src) {
                Ok(b) => {
                    db.import_bible(&b)?;
                    eprintln!("imported Bible {} ({} verses)", b.translation, b.verses.len());
                }
                Err(e) => eprintln!("bad bible {path:?}: {e}"),
            }
        }
    }
    Ok(())
}

fn open_library(app: &tauri::App) -> Result<(Db, Option<BibleIndex>), Box<dyn std::error::Error>> {
    let dir = app.path().app_data_dir()?;
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("library.sqlite");
    let mut db = Db::open(&path)?;
    first_run_import(&mut db)?;
    let bible = db.bible()?.map(BibleIndex::new);
    eprintln!("library {path:?}: {} songs, machine {}", db.song_count()?, db.machine());
    Ok((db, bible))
}

/// Projector window: fullscreen on a monitor other than the operator's, else a small preview window.
fn open_output(app: &tauri::App) -> tauri::Result<()> {
    // Wayland/GNOME reports no primary monitor, so compare against the monitor the operator window is on
    // (falling back to the one at the origin).
    let mine = app
        .get_webview_window("main")
        .and_then(|w| w.current_monitor().ok().flatten())
        .map(|m| *m.position())
        .unwrap_or_default();
    let second = app.available_monitors()?.into_iter().find(|m| *m.position() != mine);
    let b = WebviewWindowBuilder::new(app, "output", WebviewUrl::App("index.html#/output".into()))
        .title("ChurchDisplay — Output");
    match second {
        Some(m) => {
            // Wayland ignores app-set positions, so ask the compositor for fullscreen on that monitor.
            let w = b.decorations(false).build()?;
            w.set_fullscreen_on_monitor(m.position().cast::<f64>())?;
        }
        None => {
            b.inner_size(960.0, 540.0).build()?;
        }
    };
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let (tx, _) = broadcast::channel(16);
            let t = std::time::Instant::now();
            let (db, bible) = open_library(app)?;
            eprintln!("library ready in {:?}", t.elapsed());
            let settings = db.settings()?;
            let assets = app.path().app_data_dir()?.join("assets");
            std::fs::create_dir_all(&assets)?;
            let core = Arc::new(Core {
                db: Mutex::new(db), bible, live: Default::default(), settings: Mutex::new(settings), assets,
                phones: AtomicUsize::new(0), tx, app: app.handle().clone(),
            });
            core.retheme(&mut core.live.lock().unwrap());
            let router = Router::new().route("/ws", get(ws)).route("/api/songs", get(songs))
                .route("/api/songbooks", get(songbooks))
                .route("/api/bible", get(bible_books))
                .route("/api/bible/lookup", get(bible_lookup))
                .route("/api/info", get(info))
                .route("/api/settings", get(get_settings).post(save_settings))
                .route("/api/assets", post(upload_asset).layer(DefaultBodyLimit::max(MAX_ASSET)))
                .route("/api/assets/{hash}", get(get_asset));
            #[cfg(debug_assertions)]
            let router = router.route("/api/debug", get(debug));
            let router = router.fallback(asset).with_state(core);
            tauri::async_runtime::spawn(async move {
                let l = tokio::net::TcpListener::bind(("0.0.0.0", PORT)).await.expect("port 7777 is busy");
                axum::serve(l, router).await.unwrap();
            });
            open_output(app)?;
            Ok(())
        })
        .on_window_event(|w, e| {
            if w.label() == "main" && matches!(e, WindowEvent::CloseRequested { .. }) {
                w.app_handle().exit(0);
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running ChurchDisplay");
}
