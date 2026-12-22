//! The core's HTTP and WebSocket interface: what the operator window and the phones talk to.
use crate::live::{Kind, Live};
use crate::settings::Settings;
use crate::window::operator_monitor;
use crate::{answer_away, Busy, backup, db, docs, import, set_folder, sync, update, util, Core, Round, Shared};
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
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use tauri::Manager;
use tokio::sync::broadcast;

#[derive(Deserialize)]
pub(crate) struct WsQuery {
    role: Option<String>,
}

pub(crate) async fn ws(ws: WebSocketUpgrade, axum::extract::ConnectInfo(peer): axum::extract::ConnectInfo<std::net::SocketAddr>, Query(q): Query<WsQuery>, State(core): State<Shared>) -> Response {
    let phone = q.role.as_deref() == Some("remote");
    ws.on_upgrade(move |s| async move {
        if phone {
            core.set_phones(1);
        }
        client(s, core.clone(), !peer.ip().is_loopback()).await;
        if phone {
            core.set_phones(-1);
        }
    })
}

/// `lan`: a phone (not this PC's own windows): dropped as soon as the remote is switched off.
pub(crate) async fn client(mut socket: WebSocket, core: Shared, lan: bool) {
    let mut rx = core.tx.subscribe();
    let mut out = Some(core.state_json());
    loop {
        if lan && core.live.lock().unwrap().remote_off {
            return;
        }
        if let Some(s) = out.take() {
            if socket.send(Message::Text(s.into())).await.is_err() {
                return;
            }
        }
        tokio::select! {
            msg = socket.recv() => match msg {
                Some(Ok(Message::Text(t))) => match serde_json::from_str(&t) {
                    Ok(cmd) => core.apply(cmd),
                    Err(e) => log::error!("bad command {t}: {e}"),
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
pub(crate) struct SongQuery {
    q: Option<String>,
    book: Option<String>,
    /// Max results (default 100, capped at 2000): browsing a whole songbook needs more than a search.
    limit: Option<usize>,
}

/// Song search (see `Db::search`).
pub(crate) async fn songs(State(core): State<Shared>, Query(sq): Query<SongQuery>) -> Res<Vec<db::SongRef>> {
    let book = sq.book.filter(|b| !b.is_empty());
    Ok(Json(core.db.lock().unwrap().search(sq.q.as_deref().unwrap_or(""), book.as_deref(), sq.limit.unwrap_or(100).min(2000))?))
}

/// A failed request: the status and the message the page shows (`{ "error": … }`). Database, file and JSON errors
/// become a 500 on their own, so handlers use `?`.
pub(crate) struct ApiError(StatusCode, String);

impl ApiError {
    fn new(code: StatusCode, e: impl ToString) -> Self {
        ApiError(code, e.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut r = (self.0, Json(serde_json::json!({ "error": self.1 }))).into_response();
        r.extensions_mut().insert(Failed(self.1));
        r
    }
}

/// The message of an `ApiError`, carried on its response so `log_errors` can write it down.
#[derive(Clone)]
struct Failed(String);

/// Every error the operator sees (and any 5xx) also goes to the log, with its route: the screen forgets, the log
/// doesn't. Path only, never the query (search text). A plain 404 (a thumbnail not made yet) is routine: not logged.
pub(crate) async fn log_errors(req: Request, next: Next) -> Response {
    let (method, path) = (req.method().clone(), req.uri().path().to_owned());
    let r = next.run(req).await;
    let (status, msg) = (r.status(), r.extensions().get::<Failed>().map(|f| f.0.clone()));
    if status.is_server_error() {
        log::error!("{method} {path} → {}: {}", status.as_u16(), msg.unwrap_or_default());
    } else if let Some(m) = msg {
        log::warn!("{method} {path} → {}: {m}", status.as_u16());
    }
    r
}

impl<E: ToString> From<E> for ApiError {
    fn from(e: E) -> Self {
        ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
    }
}

/// What a handler answers: JSON, or an `ApiError`.
pub(crate) type Res<T = serde_json::Value> = Result<Json<T>, ApiError>;

pub(crate) fn ok() -> Res {
    Ok(Json(serde_json::json!({ "ok": true })))
}

/// One song with its whole history (newest first), for the editor. `mine` = changed on this PC.
pub(crate) async fn song_detail(State(core): State<Shared>, Path(id): Path<String>) -> Res {
    let db = core.db.lock().unwrap();
    let (song, history) = (db.song(&id)?, db.history(&id)?);
    if song.is_none() && history.is_empty() {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "canto non trovato"));
    }
    let history: Vec<_> = history.iter().map(|c| serde_json::json!({ "hlc": c.hlc, "mine": c.machine == db.machine(), "song": c.song })).collect();
    Ok(Json(serde_json::json!({ "song": song, "history": history })))
}

/// Save a song from the editor. An empty `id` creates a new song.
pub(crate) async fn save_song(State(core): State<Shared>, Json(song): Json<import::Song>) -> Res<import::Song> {
    let mut song = song.validated().map_err(|e| ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, e))?;
    {
        let mut db = core.db.lock().unwrap();
        if song.id.is_empty() {
            song.id = db.new_song_id()?;
        }
        db.save_song(&song)?;
    }
    core.song_changed();
    Ok(Json(song))
}

pub(crate) async fn delete_song(State(core): State<Shared>, Path(id): Path<String>) -> Res {
    core.db.lock().unwrap().delete_song(&id)?;
    core.song_changed();
    ok()
}

#[derive(Deserialize)]
pub(crate) struct RestoreBody {
    hlc: String,
}

/// Bring back an old version (or undo a deletion) as a new change.
pub(crate) async fn restore_song(State(core): State<Shared>, Path(id): Path<String>, Json(b): Json<RestoreBody>) -> Res {
    core.db.lock().unwrap().restore(&id, &b.hlc)?;
    core.song_changed();
    ok()
}

pub(crate) async fn deleted_songs(State(core): State<Shared>) -> Res<Vec<db::SongRef>> {
    Ok(Json(core.db.lock().unwrap().deleted_songs(200)?))
}

pub(crate) async fn songbooks(State(core): State<Shared>) -> Json<serde_json::Value> {
    let books = core.db.lock().unwrap().songbooks().unwrap_or_default();
    let settings = core.settings.lock().unwrap();
    Json(books.iter().map(|(name, count)| serde_json::json!({ "name": name, "count": count, "color": settings.book_colors.get(name) })).collect())
}

pub(crate) async fn bible_books(State(core): State<Shared>) -> Json<serde_json::Value> {
    match core.bible.read().unwrap().as_ref() {
        Some(b) => Json(serde_json::json!({ "translation": b.translation, "books": b.books })),
        None => Json(serde_json::json!({ "translation": "", "books": [] })),
    }
}

pub(crate) async fn bibles(State(core): State<Shared>) -> Res<Vec<serde_json::Value>> {
    let list = core.db.lock().unwrap().bibles()?;
    Ok(Json(list.into_iter().map(|(t, n, active)| serde_json::json!({ "translation": t, "verses": n, "active": active })).collect()))
}

/// Biggest Bible or songbook file the import screen sends (a whole Bible is ~5 MB of JSON).
pub(crate) const MAX_IMPORT: usize = 64 * 1024 * 1024;

/// Body: a Bible file as-is (JSON, Zefania XML or an OpenLP `.sqlite`). Added next to the others; a Bible with the same name
/// is updated.
pub(crate) async fn add_bible(State(core): State<Shared>, body: Bytes) -> Res {
    let b = import::any_bible(&body).map_err(|e| ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, e))?;
    let hash = sync::bible_asset(&core.assets, &b)?;
    core.db.lock().unwrap().add_bible(&b, &hash)?;
    core.bible_changed(false);
    let _ = core.kick.send(false);
    Ok(Json(serde_json::json!({ "translation": b.translation, "verses": b.verses.len() })))
}

#[derive(Deserialize)]
pub(crate) struct BibleName {
    translation: String,
    /// Operator with preview on: the verse on air keeps its translation until a slide is put on air again.
    #[serde(default)]
    keep_air: bool,
}

pub(crate) async fn use_bible(State(core): State<Shared>, Json(q): Json<BibleName>) -> Res {
    if !core.db.lock().unwrap().use_bible(&q.translation, true)? {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "Bibbia non trovata"));
    }
    // The chapter on air, for the operator to open in preview in the new translation.
    let air = {
        let l = core.live.lock().unwrap();
        l.chapter.filter(|_| l.kind == Kind::Bible).map(|(book, chapter)| serde_json::json!({ "book": book, "chapter": chapter, "verse": l.index + 1 }))
    };
    core.bible_changed(q.keep_air);
    let _ = core.kick.send(false);
    Ok(Json(serde_json::json!({ "ok": true, "air": air })))
}

pub(crate) async fn delete_bible(State(core): State<Shared>, Json(q): Json<BibleName>) -> Res {
    if !core.db.lock().unwrap().delete_bible(&q.translation, true)? {
        return Err(ApiError::new(StatusCode::CONFLICT, "la Bibbia in uso non si può eliminare: scegline prima un'altra"));
    }
    core.bible_changed(false);
    let _ = core.kick.send(false);
    ok()
}

#[derive(Deserialize)]
pub(crate) struct SongFile {
    name: String,
    /// The file's bytes in base64: an OpenLP database is binary.
    data: String,
}

/// What the preview decided for one songbook of the files.
#[derive(Deserialize)]
pub(crate) struct BookChoice {
    /// Songbook to put its songs in; "" = the name in the files.
    #[serde(default)]
    name: String,
    #[serde(default = "yes", rename = "use")]
    wanted: bool,
}

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
pub(crate) struct ImportSongs {
    files: Vec<SongFile>,
    /// Keyed by the songbook name in the files ("" = none).
    #[serde(default)]
    books: HashMap<String, BookChoice>,
    /// false = only count what would happen (the preview).
    apply: bool,
}

/// Songbook for songs whose file names none. Content, like any songbook name: not translated.
const NO_BOOK: &str = "Importati";

/// Songs from VideoPsalm and other software: per songbook, how many are new, already here, or possible duplicates; with
/// `apply`, adds the new ones. Songs already here are never touched, so an import can't undo edits or deletes made on
/// any PC.
pub(crate) async fn import_songs(State(core): State<Shared>, Json(q): Json<ImportSongs>) -> Res {
    let mut books: Vec<(String, Vec<import::Song>)> = vec![];
    let mut seen = HashSet::new();
    let mut errors = vec![];
    for f in q.files {
        let parsed = BASE64.decode(&f.data).map_err(|_| "file non leggibile".to_string()).and_then(|d| import::song_file(&f.name, &d));
        match parsed {
            Ok(songs) => {
                for s in songs.into_iter().filter(|s| seen.insert(s.id.clone())) {
                    match books.iter_mut().find(|b| b.0 == s.book) {
                        Some(b) => b.1.push(s),
                        None => books.push((s.book.clone(), vec![s])),
                    }
                }
            }
            Err(e) => {
                log::warn!("import: {}: {e}", f.name);
                errors.push(serde_json::json!({ "file": f.name, "error": e }));
            }
        }
    }
    let mut out = vec![];
    let mut added = 0;
    for (key, mut songs) in books {
        let choice = q.books.get(&key);
        let name = choice.map(|c| c.name.trim()).filter(|n| !n.is_empty()).unwrap_or(if key.is_empty() { NO_BOOK } else { &key }).to_string();
        songs.iter_mut().for_each(|s| s.book = name.clone());
        let mut db = core.db.lock().unwrap();
        let fits = songs.iter().map(|s| db.song_fit(s)).collect::<db::Result<Vec<_>>>()?;
        let count = |k| fits.iter().filter(|f| **f == k).count();
        out.push(serde_json::json!({ "key": key, "name": name, "total": songs.len(), "new": count("new"), "present": count("present"), "duplicate": count("duplicate") }));
        if q.apply && choice.is_none_or(|c| c.wanted) {
            let new: Vec<_> = songs.into_iter().zip(&fits).filter(|(_, f)| **f == "new").map(|(s, _)| s).collect();
            added += db.import_songs(&new)?;
        }
    }
    if added > 0 {
        core.song_changed();
    }
    Ok(Json(serde_json::json!({ "books": out, "errors": errors, "added": added })))
}

/// Body: a whole song as text. Its slides, split by the same rules as a `.txt` import (the editor's «Incolla tutto il
/// testo»).
pub(crate) async fn split_text(body: String) -> Json<Vec<import::Section>> {
    Json(import::split_text(&body))
}

#[derive(Deserialize)]
pub(crate) struct LookupQuery {
    q: String,
}

pub(crate) async fn bible_lookup(State(core): State<Shared>, Query(q): Query<LookupQuery>) -> Result<Response, ApiError> {
    let bible = core.bible.read().unwrap();
    let Some(b) = bible.as_ref() else { return Err(ApiError::new(StatusCode::NOT_FOUND, "nessuna Bibbia importata")) };
    Ok(match b.lookup(&q.q) {
        Ok(r) => Json(serde_json::json!({ "book": r.book, "name": b.book_name(r.book), "chapter": r.chapter, "verse": r.verse, "to": r.to })).into_response(),
        // Not a reference: maybe words from a verse.
        Err(e) => {
            let verses: Vec<_> = b.search(&q.q, 20).iter().map(|v| serde_json::json!({ "book": v.0, "name": v.1, "chapter": v.2, "verse": v.3, "text": v.4 })).collect();
            (StatusCode::UNPROCESSABLE_ENTITY, Json(serde_json::json!({ "error": e, "verses": verses }))).into_response()
        }
    })
}

#[derive(Deserialize)]
pub(crate) struct PreviewQuery {
    song: Option<String>,
    book: Option<u8>,
    chapter: Option<u16>,
    verse: Option<u16>,
    doc: Option<String>,
}

/// A song, a Bible chapter or a PDF laid out as slides, like it would go on air, without touching what is on air
/// (the operator's preview, Settings → Generale).
pub(crate) async fn preview(State(core): State<Shared>, Query(q): Query<PreviewQuery>) -> Res {
    let not_found = |what| ApiError::new(StatusCode::NOT_FOUND, what);
    let mut l = Live::default();
    if let Some(id) = q.song {
        let Some(s) = core.db.lock().unwrap().song(&id)? else { return Err(not_found("canto non trovato")) };
        core.load_song(&mut l, s);
    } else if let (Some(book), Some(chapter)) = (q.book, q.chapter) {
        let at = (q.verse.unwrap_or(1) as usize).saturating_sub(1);
        if !core.load_chapter(&mut l, book, chapter, Some(at)) {
            return Err(not_found("capitolo non trovato"));
        }
    } else if let Some(hash) = &q.doc {
        let Some(d) = core.docs.lock().unwrap().get(hash).cloned() else { return Err(not_found("documento non trovato")) };
        core.load_doc(&mut l, &d);
    } else {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, "manca il canto o il capitolo"));
    }
    Ok(Json(serde_json::json!({ "kind": l.kind, "title": l.title, "subtitle": l.subtitle, "slides": l.slides, "index": l.index, "song_id": l.song_id, "book": q.book, "chapter": q.chapter, "hash": q.doc })))
}

pub(crate) async fn docs_list(State(core): State<Shared>) -> Json<Vec<docs::Doc>> {
    Json(core.docs.lock().unwrap().list())
}

/// Take note of files on this PC (from the dialog or a drop). Answers `{ files: [{ name, hash, doc } | { name, error }] }`.
pub(crate) fn link_docs(core: &Core, paths: Vec<std::path::PathBuf>) -> serde_json::Value {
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
pub(crate) async fn doc_pick(State(core): State<Shared>) -> Res {
    use tauri_plugin_dialog::DialogExt;
    let app = core.app().clone();
    let picked = tokio::task::spawn_blocking(move || app.dialog().file().add_filter("PDF, MP4, WebM", &["pdf", "mp4", "m4v", "webm"]).blocking_pick_files()).await;
    let paths = picked.ok().flatten().unwrap_or_default().into_iter().filter_map(|p| p.into_path().ok()).collect();
    Ok(Json(link_docs(&core, paths)))
}

/// Add a stored file to the list with what pdf.js measured (page count, margins).
pub(crate) async fn doc_add(State(core): State<Shared>, Json(n): Json<docs::NewDoc>) -> Res<docs::Doc> {
    let d = core.docs.lock().unwrap().add(n).map_err(doc_error)?;
    core.docs_changed();
    Ok(Json(d))
}

/// A file the store refused (not a PDF or video, too many pages…) is the client's mistake; anything else is ours.
pub(crate) fn doc_error(e: std::io::Error) -> ApiError {
    let code = if e.kind() == std::io::ErrorKind::InvalidInput { StatusCode::UNPROCESSABLE_ENTITY } else { StatusCode::INTERNAL_SERVER_ERROR };
    ApiError::new(code, e)
}

/// The stored file, streamed, with HTTP Range (videos can't seek without it). The type follows the extension.
pub(crate) async fn doc_file(State(core): State<Shared>, Path(hash): Path<String>, req: Request) -> Response {
    let Some(path) = core.docs.lock().unwrap().file(&hash) else { return StatusCode::NOT_FOUND.into_response() };
    match tower_http::services::ServeFile::new(path).try_call(req).await {
        Ok(mut res) => {
            if res.status().is_success() {
                res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=31536000, immutable"));
            }
            res.into_response()
        }
        Err(e) => ApiError::from(e).into_response(),
    }
}

pub(crate) async fn doc_thumb(State(core): State<Shared>, Path((hash, page)): Path<(String, usize)>) -> Response {
    let path = core.docs.lock().unwrap().thumb(&hash, page);
    match path.map(std::fs::read) {
        // Not immutable: a thumbnail is rewritten when the same file is dropped again.
        Some(Ok(b)) => ([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "public, max-age=3600")], b).into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

pub(crate) async fn doc_put_thumb(State(core): State<Shared>, Path((hash, page)): Path<(String, usize)>, body: Bytes) -> Res {
    core.docs.lock().unwrap().put_thumb(&hash, page, &body).map_err(doc_error)?;
    ok()
}

/// Thumbnails are all in: clients reload the list (its first-page pictures).
pub(crate) async fn doc_ready(State(core): State<Shared>) -> Json<serde_json::Value> {
    core.docs_changed();
    Json(serde_json::json!({ "ok": true }))
}

/// Remove a document from this PC. If it is on air, the screen goes blank (its file is gone).
pub(crate) async fn doc_delete(State(core): State<Shared>, Path(hash): Path<String>) -> Res {
    let mut l = core.live.lock().unwrap();
    if !core.docs.lock().unwrap().delete(&hash)? {
        return ok();
    }
    if l.pdf.as_ref().is_some_and(|v| v.hash == hash) || l.video.as_ref().is_some_and(|v| v.hash == hash) {
        l.kind = Kind::None;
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
    ok()
}

/// Test tool, compiled out of release builds: link files by path, as a drop or the file picker would (the UI checks
/// can't drive a native dialog). Body: `["/abs/path.pdf", …]`; answers like `/api/docs/pick`.
#[cfg(debug_assertions)]
pub(crate) async fn debug_link(State(core): State<Shared>, Json(paths): Json<Vec<std::path::PathBuf>>) -> Json<serde_json::Value> {
    Json(link_docs(&core, paths))
}

/// Dev tool, compiled out of release builds (it would expose window info to the whole LAN).
/// Debug snapshot: monitors and windows as the compositor actually placed them.
/// `curl localhost:7777/api/debug` lets us verify window placement without seeing the screen.
#[cfg(debug_assertions)]
pub(crate) async fn debug(State(core): State<Shared>) -> Json<serde_json::Value> {
    let app = core.app();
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
pub(crate) struct MonitorInfo {
    name: String,
    width: u32,
    height: u32,
    /// The operator window is on this monitor: projecting here would cover it.
    operator: bool,
}

/// Settings plus the monitors connected right now (for the output picker).
pub(crate) async fn get_settings(State(core): State<Shared>) -> Json<serde_json::Value> {
    let mine = operator_monitor(core.app()).map(|m| *m.position());
    let monitors: Vec<MonitorInfo> = core
        .app()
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
pub(crate) struct SaveSettings {
    settings: Settings,
    base: Settings,
}

/// Save what the Settings screen changed since `base`, on top of the current settings, so themes that sync brought
/// in while the screen was open are kept. Answers with the result. What is on air follows at once.
pub(crate) async fn save_settings(State(core): State<Shared>, Json(b): Json<SaveSettings>) -> Res<Settings> {
    // One db lock for read, rebase and save, so a sync merge can't slip in between.
    let (s, check_now) = {
        let mut db = core.db.lock().unwrap();
        let old = db.settings()?;
        let s = old.rebased(&b.base, &b.settings).validated().map_err(|e| ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, e))?;
        db.save_settings(&s)?;
        let check_now = s.update_auto && !old.update_auto;
        (s, check_now)
    };
    let s = core.settings_changed(s);
    if check_now {
        tauri::async_runtime::spawn(update::check_quietly(core));
    }
    Ok(Json(s))
}

/// Every version of a theme, newest first (`theme: null` = deleted). `mine` = changed on this PC.
pub(crate) async fn theme_history(State(core): State<Shared>, Path(id): Path<String>) -> Res<Vec<serde_json::Value>> {
    let db = core.db.lock().unwrap();
    let h = db.theme_history(&id)?;
    Ok(Json(h.into_iter().map(|(hlc, m, t)| serde_json::json!({ "hlc": hlc, "mine": m == db.machine(), "theme": t })).collect()))
}

pub(crate) async fn deleted_themes(State(core): State<Shared>) -> Res<Vec<serde_json::Value>> {
    let list = core.db.lock().unwrap().deleted_themes()?;
    Ok(Json(list.into_iter().map(|(hlc, t)| serde_json::json!({ "hlc": hlc, "theme": t })).collect()))
}

/// The Logo button's menu (operator window or phone): make a logo the active one (`""` = none).
#[derive(Deserialize)]
pub(crate) struct LogoBody {
    active: String,
}

pub(crate) async fn set_logo(State(core): State<Shared>, Json(b): Json<LogoBody>) -> Res<Settings> {
    let s = {
        let mut db = core.db.lock().unwrap();
        let mut s = db.settings()?;
        s.active_logo = b.active;
        let s = s.validated().map_err(|e| ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, e))?;
        db.save_settings(&s)?;
        s
    };
    Ok(Json(core.settings_changed(s)))
}

/// Bring back an old version of a theme (or a deleted theme) as a new change. Answers with the new settings.
pub(crate) async fn restore_theme(State(core): State<Shared>, Path(id): Path<String>, Json(b): Json<RestoreBody>) -> Res<Settings> {
    let s = core.db.lock().unwrap().restore_theme(&id, &b.hlc)?.ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "versione non trovata"))?;
    Ok(Json(core.settings_changed(s)))
}

/// What changed in the last 30 days (Settings → Cronologia), newest first. `mine` = changed on this PC.
pub(crate) async fn recent_changes(State(core): State<Shared>) -> Res<Vec<serde_json::Value>> {
    let db = core.db.lock().unwrap();
    let rows = db.recent(util::now_ms())?;
    rows.into_iter()
        .map(|r| {
            let mut v = serde_json::to_value(&r)?;
            v["mine"] = (r.machine == db.machine()).into();
            Ok(v)
        })
        .collect::<Result<_, ApiError>>()
        .map(Json)
}

#[derive(Deserialize)]
/// A row of the list, by what identifies it.
pub(crate) struct RevertBody {
    kind: String,
    id: String,
    hlc: String,
    to: String,
}

/// One of those changes in full: the item before and after it (`null` = not there).
pub(crate) async fn change_diff(State(core): State<Shared>, Query(q): Query<RevertBody>) -> Res {
    let sides = core.db.lock().unwrap().change_sides(&q.kind, &q.id, &q.hlc, &q.to)?;
    let (before, after) = sides.ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "versione non trovata"))?;
    Ok(Json(serde_json::json!({ "before": before, "after": after })))
}

/// Put one of those changes back as it was; answers the new version's `hlc`, so it can be undone in turn.
pub(crate) async fn revert_change(State(core): State<Shared>, Json(b): Json<RevertBody>) -> Res {
    let (hlc, settings) = {
        let mut db = core.db.lock().unwrap();
        let hlc = db.revert(&b.kind, &b.id, &b.hlc, &b.to)?.map_err(|e| ApiError::new(StatusCode::CONFLICT, e))?;
        (hlc, db.settings()?)
    };
    if b.kind != "song" {
        core.settings_changed(settings);
    }
    core.song_changed(); // bumps `library`: every open list and the Settings screen reload
    Ok(Json(serde_json::json!({ "hlc": hlc })))
}

/// Pick the shared folder with the system's folder dialog (on this PC's screen), then sync at once.
pub(crate) async fn sync_pick(State(core): State<Shared>) -> Res {
    use tauri_plugin_dialog::DialogExt;
    let app = core.app().clone();
    let picked = tokio::task::spawn_blocking(move || app.dialog().file().set_title("Cartella condivisa per la sincronizzazione").blocking_pick_folder()).await;
    let Some(path) = picked.ok().flatten().and_then(|p| p.into_path().ok()) else { return Ok(Json(serde_json::json!({ "cancelled": true }))) };
    let folder = path.to_string_lossy().to_string();
    set_folder(core.clone(), folder.clone()).await?;
    let _ = core.kick.send(true);
    Ok(Json(serde_json::json!({ "folder": folder })))
}

/// Recent sync rounds, newest first.
pub(crate) async fn sync_log(State(core): State<Shared>) -> Json<Vec<Round>> {
    Json(core.rounds())
}

pub(crate) async fn sync_now(State(core): State<Shared>) -> Json<serde_json::Value> {
    let _ = core.kick.send(true);
    Json(serde_json::json!({ "ok": true }))
}

/// The operator's answer after a long time offline: send the unsent edits (`keep`) or discard them and resync from the folder.
pub(crate) async fn sync_away(State(core): State<Shared>, Json(a): Json<AwayAnswer>) -> Res {
    // Off the async threads: the job lock may wait, and the backup copies the whole library.
    tokio::task::spawn_blocking(move || answer_away(&core, a.keep)).await?.map_err(|e| ApiError::new(StatusCode::CONFLICT, e))?;
    ok()
}

#[derive(Deserialize)]
pub(crate) struct AwayAnswer {
    keep: bool,
}

/// Stop syncing on this PC. The folder and the library are left as they are.
pub(crate) async fn sync_stop(State(core): State<Shared>) -> Res {
    set_folder(core, String::new()).await?;
    ok()
}

pub(crate) fn backups_json(core: &Core) -> Res {
    let keep = core.db.lock().unwrap().backup_keep().unwrap_or(10);
    Ok(Json(serde_json::json!({ "keep": keep, "dir": core.backups.to_string_lossy(), "list": backup::list(&core.backups) })))
}

/// The end of this PC's log file (last ~200 KB), for the Settings button that copies it.
pub(crate) async fn log_get(State(core): State<Shared>) -> Res {
    let dir = core.app.as_ref().and_then(|a| a.path().app_log_dir().ok()).unwrap_or_default();
    let bytes = std::fs::read(dir.join("churchdisplay.log")).unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes[bytes.len().saturating_sub(200_000)..]).into_owned();
    Ok(Json(serde_json::json!({ "dir": dir.to_string_lossy(), "text": text })))
}

#[derive(Deserialize)]
pub(crate) struct ClientLog {
    view: String,
    level: String,
    msg: String,
}

/// An error from one of this PC's windows (operator, projector): `src/log.js` sends it here.
pub(crate) async fn log_client(Json(c): Json<ClientLog>) -> Res {
    let view: String = c.view.chars().filter(char::is_ascii_alphanumeric).take(20).collect();
    let mut msg: String = c.msg.chars().take(2000).collect(); // a runaway message (a whole stack, a data URL) stays short
    if msg.len() < c.msg.len() {
        msg.push('…');
    }
    let level = if c.level == "error" { log::Level::Error } else { log::Level::Warn };
    log::log!(target: "churchdisplay::window", level, "{view}: {msg}");
    ok()
}

/// Open the log folder in the system file manager.
pub(crate) async fn log_open(State(core): State<Shared>) -> Res {
    let dir = core.app.as_ref().and_then(|a| a.path().app_log_dir().ok()).unwrap_or_default();
    let _ = std::fs::create_dir_all(&dir);
    let opener = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    // explorer exits 1 even when it worked: don't wait for the status
    std::process::Command::new(opener).arg(&dir).spawn().map_err(|e| {
        log::error!("{opener} {dir:?}: {e}");
        ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, format!("{opener}: {e}"))
    })?;
    ok()
}

pub(crate) async fn backups_get(State(core): State<Shared>) -> Res {
    backups_json(&core)
}

/// Run `f` with the job lock, marking the core busy; refuses while a sync round or another backup is running.
pub(crate) fn exclusive<T>(core: &Core, busy: Busy, f: impl FnOnce() -> Result<T, ApiError>) -> Result<T, ApiError> {
    let Ok(_job) = core.job.try_lock() else { return Err(ApiError::new(StatusCode::CONFLICT, "Sincronizzazione o backup in corso")) };
    core.set_sync(|s| s.busy = busy);
    let r = f();
    core.set_sync(|s| s.busy = Busy::Nothing);
    r
}

pub(crate) async fn backup_now(State(core): State<Shared>) -> Res {
    exclusive(&core, Busy::Backup, || Ok(backup::make(&core.db, &core.backups, "manual")?))?;
    backups_json(&core)
}

#[derive(Deserialize)]
pub(crate) struct KeepBody {
    n: usize,
}

pub(crate) async fn backups_keep(State(core): State<Shared>, Json(b): Json<KeepBody>) -> Res {
    let n = b.n.clamp(1, 100);
    core.db.lock().unwrap().set_backup_keep(n)?;
    backup::trim(&core.backups, n);
    backups_json(&core)
}

/// Bring a backup's songs, themes, defaults and Bibles back as new edits (see backup.rs). Refused while sync is on.
pub(crate) async fn backup_restore(State(core): State<Shared>, Path(name): Path<String>) -> Res<backup::Counts> {
    let counts = exclusive(&core, Busy::Restore, || {
        if !core.db.lock().unwrap().sync_folder().unwrap_or_default().is_empty() {
            return Err(ApiError::new(StatusCode::CONFLICT, "Per ripristinare un backup spegni prima la sincronizzazione"));
        }
        backup::make(&core.db, &core.backups, "restore")?;
        Ok(backup::restore(&mut core.db.lock().unwrap(), &core.backups, &name, &core.assets)?)
    })?;
    let (s, bible) = {
        let db = core.db.lock().unwrap();
        (db.settings().unwrap_or_default(), db.bible().ok().flatten())
    };
    *core.settings.lock().unwrap() = s;
    core.synced(sync::Outcome { touched: db::Touched { songs: true, settings: true, bible: true, applied: vec![], ..Default::default() }, bible, pushed: 0, ..Default::default() });
    core.broadcast();
    Ok(Json(counts))
}

pub(crate) const MAX_ASSET: usize = 25 * 1024 * 1024;

/// Image type from its first bytes. Only these are accepted (they end up in `<img>` / CSS on every screen).
pub(crate) fn image_type(b: &[u8]) -> Option<&'static str> {
    match b {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

/// Store an image by its SHA-256 (same name on every machine, so sync can share it as `assets/<sha256>`).
pub(crate) async fn upload_asset(State(core): State<Shared>, body: Bytes) -> Res {
    if image_type(&body).is_none() {
        return Err(ApiError::new(StatusCode::UNSUPPORTED_MEDIA_TYPE, "usa un'immagine PNG, JPEG, WebP o GIF"));
    }
    let hash = util::sha256(&body);
    if !core.assets.join(&hash).exists() {
        util::write_atomic(&core.assets, &hash, &body)?;
    }
    Ok(Json(serde_json::json!({ "hash": hash })))
}

pub(crate) async fn get_asset(State(core): State<Shared>, Path(hash): Path<String>) -> Response {
    if !util::is_hash(&hash) {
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
pub(crate) async fn asset(State(core): State<Shared>, uri: Uri) -> Response {
    let path = match uri.path() {
        "/" => "/index.html",
        p => p,
    };
    match core.app().asset_resolver().get(path.to_string()) {
        Some(a) => ([(header::CONTENT_TYPE, a.mime_type)], a.bytes).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

pub(crate) async fn update_check(State(core): State<Shared>) -> Res {
    let found = update::check(&core).await.map_err(|e| {
        log::warn!("update check: {e}");
        ApiError::new(StatusCode::BAD_GATEWAY, "Controllo non riuscito: verifica la connessione")
    })?;
    Ok(Json(serde_json::json!({ "found": found })))
}

pub(crate) async fn update_install(State(core): State<Shared>) -> Res {
    tokio::task::spawn_blocking(move || exclusive(&core, Busy::Update, || Ok(update::install(&core)?))).await??;
    ok()
}

/// POSTs that phones may not make: sync, backups, updates and the settings (which include switching the remote off). (`/api/log`, GET included, is PC-only too: see `pc_only`.)
pub(crate) fn local_only(path: &str) -> bool {
    ["/api/sync/", "/api/backups", "/api/update/", "/api/settings", "/api/changes"].iter().any(|p| path.starts_with(p))
}

/// A POST from a web page open in a browser on this PC also comes from loopback, and a form POST needs no preflight.
/// So a request that names an origin must be the app's own pages or this server's (phones, the page it serves).
pub(crate) fn origin_ok(origin: Option<&[u8]>, host: Option<&[u8]>) -> bool {
    match origin {
        None => true, // not a browser page (curl, the app's own requests without Origin)
        Some(o) => matches!(o, b"http://tauri.localhost" | b"tauri://localhost") || host.is_some_and(|h| o.strip_prefix(b"http://") == Some(h)),
    }
}

/// Sync and backups change or wipe the whole library, an update restarts the app: only from this PC (its window talks to 127.0.0.1), never from a
/// phone on the Wi-Fi (no PIN). With the remote switched off, nothing at all is served to the LAN.
/// In `vite` dev every request comes through the proxy, so this doesn't apply there.
pub(crate) async fn pc_only(State(core): State<Shared>, axum::extract::ConnectInfo(peer): axum::extract::ConnectInfo<std::net::SocketAddr>, req: Request, next: Next) -> Response {
    if !peer.ip().is_loopback() && core.live.lock().unwrap().remote_off {
        return ApiError::new(StatusCode::FORBIDDEN, "Telecomando disattivato sul PC (Impostazioni → Generale)").into_response();
    }
    let p = req.uri().path();
    if req.method() == Method::POST && local_only(p) || p == "/api/log" || p.starts_with("/api/log/") {
        let h = req.headers();
        let origin = h.get(header::ORIGIN).map(|v| v.as_bytes());
        if !peer.ip().is_loopback() || !origin_ok(origin, h.get(header::HOST).map(|v| v.as_bytes())) {
            return ApiError::new(StatusCode::FORBIDDEN, "Si può fare solo dal PC").into_response();
        }
    }
    next.run(req).await
}

/// The packaged app's pages are served from `tauri.localhost` (Windows) or `tauri://` (Linux), so their calls to this
/// server are cross-origin and the webview drops the replies without these headers. Only those two origins are allowed,
/// so a website open in a browser can't read the library.
pub(crate) async fn app_cors(req: Request, next: Next) -> Response {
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

/// Every route, and the middleware (the PC-only check and CORS for the packaged app).
pub(crate) fn router(core: Shared) -> Router {
    let router = Router::new().route("/ws", get(ws)).route("/api/songs", get(songs).post(save_song))
        .route("/api/songs/deleted", get(deleted_songs))
        .route("/api/split", post(split_text))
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
        .route("/api/log", get(log_get))
        .route("/api/log/open", post(log_open))
        .route("/api/log/client", post(log_client))
        .route("/api/backups", get(backups_get).post(backup_now))
        .route("/api/backups/keep", post(backups_keep))
        .route("/api/backups/{name}/restore", post(backup_restore))
        .route("/api/update/check", post(update_check))
        .route("/api/update/install", post(update_install))
        .route("/api/sync/pick", post(sync_pick))
        .route("/api/sync/now", post(sync_now))
        .route("/api/sync/away", post(sync_away))
        .route("/api/sync/log", get(sync_log))
        .route("/api/sync/stop", post(sync_stop))
        .route("/api/changes", get(recent_changes))
        .route("/api/changes/diff", get(change_diff))
        .route("/api/changes/revert", post(revert_change));
    #[cfg(debug_assertions)]
    let router = router.route("/api/debug", get(debug)).route("/api/debug/link", post(debug_link));
    router.fallback(asset).layer(middleware::from_fn(app_cors)).layer(middleware::from_fn_with_state(core.clone(), pc_only)).layer(middleware::from_fn(log_errors)).with_state(core)
}

#[cfg(test)]
mod tests {
    /// Backup, restore and update take the job lock without waiting: while a sync round (or another job) holds it,
    /// they are refused, so two of them never run at once. Sync rounds, the folder change and the "away" answer wait
    /// for the lock instead.
    #[test]
    fn one_job_at_a_time() {
        let core = crate::live::tests::core();
        let round = core.job.lock().unwrap();
        for busy in [crate::Busy::Backup, crate::Busy::Restore, crate::Busy::Update] {
            let refused = super::exclusive(&core, busy, || Ok(()));
            assert!(matches!(refused, Err(super::ApiError(axum::http::StatusCode::CONFLICT, _))), "refused while the lock is held");
        }
        drop(round);
        assert!(super::exclusive(&core, crate::Busy::Backup, || Ok(())).is_ok());
        assert!(core.job.try_lock().is_ok(), "released afterwards");
    }

    /// The routes, not just the helper: a manual backup or a restore asked while a round holds the job lock gets 409,
    /// and leaves nothing half-done (no new backup file, the library untouched, the round's busy state left alone).
    #[tokio::test]
    #[allow(clippy::await_holding_lock)] // on purpose: the guard stands for the round; the handlers never yield while it's held
    async fn backup_and_restore_refused_during_a_round() {
        use axum::extract::{Path, State};
        let core = std::sync::Arc::new(crate::live::tests::core());
        let _ = std::fs::remove_dir_all(&core.backups);
        let name = crate::backup::make(&core.db, &core.backups, "manual").unwrap();
        let mut song = core.db.lock().unwrap().song("a").unwrap().unwrap();
        song.title = "Modificato".into();
        core.db.lock().unwrap().save_song(&song).unwrap();

        let round = core.job.lock().unwrap();
        core.set_sync(|s| s.busy = crate::Busy::Sync); // what the round shows: a refused request must not change it
        let conflict = |r: Result<_, super::ApiError>| matches!(r, Err(super::ApiError(axum::http::StatusCode::CONFLICT, _)));
        assert!(conflict(super::backup_now(State(core.clone())).await.map(|_| ())), "backup refused");
        assert!(conflict(super::backup_restore(State(core.clone()), Path(name.clone())).await.map(|_| ())), "restore refused");
        assert!(core.live.lock().unwrap().sync.busy == crate::Busy::Sync, "the round still shows as running");
        drop(round);

        assert_eq!(crate::backup::list(&core.backups).len(), 1, "no backup taken");
        assert_eq!(core.db.lock().unwrap().song("a").unwrap().unwrap().title, "Modificato", "nothing restored");
        let _ = std::fs::remove_dir_all(&core.backups);
    }

    #[test]
    fn phones_cannot_install_updates() {
        assert!(super::local_only("/api/update/install") && super::local_only("/api/settings") && super::local_only("/api/changes/revert"));
        assert!(!super::local_only("/api/songs"));
    }

    /// Every error the pages read is `{error}` JSON with its status.
    #[tokio::test]
    async fn errors_are_json() {
        use super::{header, ApiError, IntoResponse, StatusCode};
        async fn check(e: ApiError, code: StatusCode, msg: &str) {
            let r = e.into_response();
            assert_eq!(r.status(), code);
            assert_eq!(r.headers()[header::CONTENT_TYPE], "application/json");
            let body = axum::body::to_bytes(r.into_body(), 1 << 16).await.unwrap();
            assert_eq!(serde_json::from_slice::<serde_json::Value>(&body).unwrap(), serde_json::json!({ "error": msg }));
        }
        check(ApiError::new(StatusCode::UNSUPPORTED_MEDIA_TYPE, "usa un'immagine"), StatusCode::UNSUPPORTED_MEDIA_TYPE, "usa un'immagine").await;
        check(ApiError::from("rotto"), StatusCode::INTERNAL_SERVER_ERROR, "rotto").await; // `?` on any error: 500
    }

    #[tokio::test]
    async fn songbook_colours_come_from_the_settings_in_use() {
        let core = crate::live::tests::core();
        core.settings.lock().unwrap().book_colors.insert("Libro".into(), "#112233".into()); // not saved in the library
        let got = super::songbooks(axum::extract::State(std::sync::Arc::new(core))).await.0;
        assert_eq!(got, serde_json::json!([{ "name": "Libro", "count": 2, "color": "#112233" }]));
    }

    #[tokio::test]
    async fn restore_is_refused_while_sync_is_on() {
        use super::{IntoResponse, StatusCode};
        let core = crate::live::tests::core();
        core.db.lock().unwrap().set_sync_folder("/somewhere").unwrap();
        let backups = core.backups.clone();
        let r = super::backup_restore(axum::extract::State(std::sync::Arc::new(core)), axum::extract::Path("x".into())).await;
        assert_eq!(r.err().unwrap().into_response().status(), StatusCode::CONFLICT); // was 500
        assert!(crate::backup::list(&backups).is_empty()); // refused before the "restore" backup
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
