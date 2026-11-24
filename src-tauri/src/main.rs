#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod bible;
mod import;

use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Query, State,
    },
    http::{header, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use bible::{fold, BibleIndex};
use import::Song;
use serde::{Deserialize, Serialize};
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
}

struct Core {
    songs: Vec<Song>,
    /// Folded (title, lyrics) per song, same order as `songs`.
    hay: Vec<(String, String)>,
    bible: Option<BibleIndex>,
    live: Mutex<Live>,
    phones: AtomicUsize,
    tx: broadcast::Sender<String>,
    app: tauri::AppHandle,
}
type Shared = Arc<Core>;

impl Core {
    fn state_json(&self) -> String {
        serde_json::to_string(&*self.live.lock().unwrap()).unwrap()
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
                Cmd::ShowSong { id } => match self.songs.iter().find(|s| s.id == id) {
                    Some(s) => {
                        l.kind = "song".into();
                        l.title = s.title.clone();
                        l.subtitle = if s.number > 0 { format!("{} · {}", s.book, s.number) } else { s.book.clone() };
                        l.slides = s.sections.iter().map(|x| Slide { label: x.label.clone(), text: x.text.clone(), reference: String::new() }).collect();
                        l.index = 0;
                        l.chapter = None;
                        l.blank = false;
                        l.logo = false;
                    }
                    None => return,
                },
                Cmd::ShowVerse { book, chapter, verse } => {
                    let at = (verse as usize).saturating_sub(1);
                    if !self.load_chapter(&mut l, book, chapter, Some(at)) {
                        return;
                    }
                    l.blank = false;
                    l.logo = false;
                }
            }
        }
        let _ = self.tx.send(self.state_json());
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

#[derive(Serialize)]
struct SongRef<'a> {
    id: &'a str,
    title: &'a str,
    book: &'a str,
    number: u32,
}

#[derive(Deserialize)]
struct SongQuery {
    q: Option<String>,
    book: Option<String>,
    /// Max results (default 100, capped at 2000): browsing a whole songbook needs more than a search.
    limit: Option<usize>,
}

/// Song search: every word must appear in the title or the lyrics (accent-insensitive); title matches first.
async fn songs(State(core): State<Shared>, Query(sq): Query<SongQuery>) -> Response {
    let words: Vec<String> = fold(sq.q.as_deref().unwrap_or("")).split_whitespace().map(String::from).collect();
    let book = sq.book.filter(|b| !b.is_empty());
    let mut hits: Vec<(u8, usize)> = core
        .songs
        .iter()
        .zip(&core.hay)
        .enumerate()
        .filter(|(_, (s, _))| book.as_ref().is_none_or(|b| &s.book == b))
        .filter_map(|(i, (song, (title, body)))| {
            let num = if song.number > 0 { song.number.to_string() } else { String::new() };
            if words.iter().all(|w| title.contains(w) || *w == num) {
                Some((0, i))
            } else if words.iter().all(|w| title.contains(w) || body.contains(w) || *w == num) {
                Some((1, i))
            } else {
                None
            }
        })
        .collect();
    hits.sort(); // rank, then library order (songbook, then song number)
    let list: Vec<_> = hits.iter().take(sq.limit.unwrap_or(100).min(2000)).map(|&(_, i)| SongRef { id: &core.songs[i].id, title: &core.songs[i].title, book: &core.songs[i].book, number: core.songs[i].number }).collect();
    Json(list).into_response()
}

async fn songbooks(State(core): State<Shared>) -> Json<serde_json::Value> {
    let mut books: Vec<(&str, usize)> = vec![];
    for s in &core.songs {
        match books.iter_mut().find(|(n, _)| *n == s.book) {
            Some(b) => b.1 += 1,
            None => books.push((&s.book, 1)),
        }
    }
    books.sort();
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

// ponytail: spike loads every VideoPsalm *.json from $CHURCHDISPLAY_SONGS (default: ../samples).
// Real import into SQLite lands in M1.
fn library_dir() -> String {
    std::env::var("CHURCHDISPLAY_SONGS").unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../samples").into())
}

// ponytail: spike loads `bible.json` (plain JSON verse list) from the same folder. Real import lands in M1.
fn load_bible() -> Option<BibleIndex> {
    let path = std::path::Path::new(&library_dir()).join("bible.json");
    let b = import::json_bible(&std::fs::read_to_string(&path).ok()?).map_err(|e| eprintln!("bad bible {path:?}: {e}")).ok()?;
    eprintln!("loaded Bible {} ({} verses)", b.translation, b.verses.len());
    Some(BibleIndex::new(b))
}

fn load_songs() -> Vec<Song> {
    let dir = library_dir();
    let mut songs: Vec<Song> = std::fs::read_dir(&dir)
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
    // Songbook order = by song number; unnumbered songs last, alphabetical.
    songs.sort_by_key(|s| (s.book.clone(), s.number == 0, s.number, s.title.to_lowercase()));
    eprintln!("loaded {} songs from {dir}", songs.len());
    songs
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
            let library = load_songs();
            let hay = library.iter().map(|s| (fold(&s.title), fold(&s.sections.iter().map(|x| x.text.as_str()).collect::<Vec<_>>().join(" ")))).collect();
            let core = Arc::new(Core { songs: library, hay, bible: load_bible(), live: Default::default(), phones: AtomicUsize::new(0), tx, app: app.handle().clone() });
            let router = Router::new().route("/ws", get(ws)).route("/api/songs", get(songs))
                .route("/api/songbooks", get(songbooks))
                .route("/api/bible", get(bible_books))
                .route("/api/bible/lookup", get(bible_lookup))
                .route("/api/info", get(info));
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
