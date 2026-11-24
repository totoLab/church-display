#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod import;

use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        State,
    },
    http::{header, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use import::Song;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tokio::sync::broadcast;

const PORT: u16 = 7777; // ponytail: fixed port; make it a setting if it ever clashes

/// The one live state. Operator, projector and phones are all views of it.
#[derive(Clone, Serialize, Default)]
struct Live {
    title: String,
    slides: Vec<String>,
    index: usize,
    blank: bool,
}

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum Cmd {
    Next,
    Prev,
    Goto { index: usize },
    Blank,
    ShowSong { id: String },
}

struct Core {
    songs: Vec<Song>,
    live: Mutex<Live>,
    tx: broadcast::Sender<String>,
    app: tauri::AppHandle,
}
type Shared = Arc<Core>;

impl Core {
    fn state_json(&self) -> String {
        serde_json::to_string(&*self.live.lock().unwrap()).unwrap()
    }

    fn apply(&self, cmd: Cmd) {
        {
            let mut l = self.live.lock().unwrap();
            match cmd {
                Cmd::Next => l.index = (l.index + 1).min(l.slides.len().saturating_sub(1)),
                Cmd::Prev => l.index = l.index.saturating_sub(1),
                Cmd::Goto { index } if index < l.slides.len() => {
                    l.index = index;
                    l.blank = false;
                }
                Cmd::Goto { .. } => return,
                Cmd::Blank => l.blank = !l.blank,
                Cmd::ShowSong { id } => match self.songs.iter().find(|s| s.id == id) {
                    Some(s) => {
                        *l = Live {
                            title: s.title.clone(),
                            slides: s.sections.iter().map(|x| x.text.clone()).collect(),
                            index: 0,
                            blank: false,
                        }
                    }
                    None => return,
                },
            }
        }
        let _ = self.tx.send(self.state_json());
    }
}

async fn ws(ws: WebSocketUpgrade, State(core): State<Shared>) -> Response {
    ws.on_upgrade(move |s| client(s, core))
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
}

async fn songs(State(core): State<Shared>) -> Response {
    let list: Vec<_> = core.songs.iter().map(|s| SongRef { id: &s.id, title: &s.title }).collect();
    Json(list).into_response()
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
fn load_songs() -> Vec<Song> {
    let dir = std::env::var("CHURCHDISPLAY_SONGS")
        .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../samples").into());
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
    songs.sort_by_key(|s| s.title.to_lowercase());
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
            let core = Arc::new(Core { songs: load_songs(), live: Default::default(), tx, app: app.handle().clone() });
            let router = Router::new().route("/ws", get(ws)).route("/api/songs", get(songs)).route("/api/info", get(info));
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
