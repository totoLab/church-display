#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod api;
mod backup;
mod bible;
mod db;
mod docs;
mod import;
mod live;
mod settings;
mod sync;
mod update;
mod util;
mod window;

use bible::BibleIndex;
use db::Db;
use live::Live;
use serde::{Deserialize, Serialize};
use settings::Settings;
use std::sync::{mpsc, Arc, Mutex, RwLock};
use tauri::{Manager, WindowEvent};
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

/// Sent to the pages as "off" | "ok" | "error" | "away".
#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum SyncStatus {
    #[default]
    Off,
    Ok,
    Error,
    /// Waiting for the operator (see `SyncState::away`).
    Away,
}

/// What the core is busy with. Only one thing at a time (see `Core::job`). Sent as "backup" | "sync" | "restore" |
/// "update" | "" (nothing).
#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Busy {
    #[default]
    #[serde(rename = "")]
    Nothing,
    Backup,
    Sync,
    Restore,
    Update,
}

/// Folder sync as the operator sees it (header dot, Settings).
#[derive(Clone, Serialize, Default)]
struct SyncState {
    /// Shared folder; "" = sync off.
    folder: String,
    state: SyncStatus,
    /// Error shown to the operator; with "ok", what the last round couldn't do (some files held back).
    message: String,
    /// Last successful round (Unix ms).
    last: u64,
    /// Percentage of the round in progress; `None` between rounds.
    progress: Option<u8>,
    busy: Busy,
    /// Why the last backup failed ("" = fine). Sync does not run until a backup succeeds.
    backup_error: String,
    /// With state "away": this PC's unsent edits, waiting for the operator to send or discard them.
    /// Only the first `AWAY_SHOWN` go to clients (the dialog lists that many); `away_count` is the real number.
    away: Vec<AwayItem>,
    away_count: usize,
}

const AWAY_SHOWN: usize = 30;

#[derive(Clone, Serialize)]
struct AwayItem {
    kind: String,
    label: String,
    deleted: bool,
}

/// Lock order, outermost first: `job`, then `live`, then any one of `db`, `bible`, `settings`, `docs`. Never take `live`
/// (or `job`) while holding one of those; the four inner ones are only nested where a comment says so.
struct Core {
    db: Mutex<Db>,
    /// Lock order: `live` before `bible`. Replaced when sync brings in another Bible.
    bible: RwLock<ActiveBible>,
    /// Wakes the sync thread: `false` = a local change (pushed after a short pause), `true` = sync now.
    kick: mpsc::Sender<bool>,
    live: Mutex<Live>,
    /// Lock order: `live` before `settings`, never the other way round.
    settings: Mutex<Settings>,
    /// PDFs on this PC (never synced). Lock order: `live` before `docs`.
    docs: Mutex<docs::Docs>,
    assets: std::path::PathBuf,
    tx: broadcast::Sender<String>,
    /// `None` only in tests, which have no windows.
    app: Option<tauri::AppHandle>,
    /// Held for a whole backup, restore or sync round: they never run together.
    job: Mutex<()>,
    backups: std::path::PathBuf,
    /// Read-only connection for what an operator waits on (open a song, search), so a sync merge holding `db` doesn't
    /// stall it. `None` (tests): reads go through `db`. Same lock order as `db`.
    read: Option<Mutex<Db>>,
}

impl Core {
    fn reader(&self) -> std::sync::MutexGuard<'_, Db> {
        self.read.as_ref().unwrap_or(&self.db).lock().unwrap()
    }

    fn app(&self) -> &tauri::AppHandle {
        self.app.as_ref().expect("no app handle (tests only)")
    }
}

type Shared = Arc<Core>;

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

fn answer_away(core: &Core, keep: bool) -> Result<(), String> {
    let _job = core.job.lock().unwrap(); // never during a backup, restore or sync round
    if core.live.lock().unwrap().sync.state != SyncStatus::Away {
        return Ok(()); // already answered
    }
    if keep {
        core.db.lock().unwrap().set_sync_ok(util::now_ms()).map_err(|e| e.to_string())?;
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
    core.set_sync(|s| (s.state, s.away, s.away_count) = (SyncStatus::Ok, vec![], 0));
    let _ = core.kick.send(true);
    Ok(())
}

/// Change the sync folder ("" = stop). Waits for a running round: one still writing to the old folder would mark its
/// push as done, so the new folder would never get this PC's library.
async fn set_folder(core: Shared, folder: String) -> Result<(), String> {
    let set = move || {
        let _job = core.job.lock().unwrap();
        core.db.lock().unwrap().set_sync_folder(&folder).map_err(|e| e.to_string())?;
        let state = if folder.is_empty() { SyncStatus::Off } else { SyncStatus::Ok };
        core.set_sync(|s| *s = SyncState { folder, state, ..Default::default() });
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
        let mut busy = false;
        let backed_up = backup::daily(&core.db, &core.backups, || {
            busy = true;
            core.set_sync(|s| s.busy = Busy::Backup);
        });
        if busy {
            core.set_sync(|s| s.busy = Busy::Nothing);
        }
        match &backed_up {
            Ok(_) => core.set_sync(|s| {
                if !s.backup_error.is_empty() {
                    s.backup_error.clear();
                    if s.message.starts_with(BACKUP_FAILED) {
                        (s.state, s.message) = (if s.folder.is_empty() { SyncStatus::Off } else { SyncStatus::Ok }, String::new());
                    }
                }
            }),
            Err(e) => {
                let msg = format!("{BACKUP_FAILED}{e}");
                log::error!("{msg}");
                core.log_error_once(&msg);
                core.set_sync(|s| {
                    s.backup_error = msg.clone();
                    if !s.folder.is_empty() {
                        (s.state, s.message) = (SyncStatus::Error, msg.clone());
                    }
                });
            }
        }
        let syncing = backed_up.is_ok() && !folder.is_empty();
        if syncing {
            core.set_sync(|s| (s.progress, s.busy) = (Some(0), Busy::Sync));
            // Tell clients only when the whole percentage changes.
            let report = |p: u8| {
                if core.live.lock().unwrap().sync.progress != Some(p) {
                    core.set_sync(|s| s.progress = Some(p));
                }
            };
            let result = sync::run(&core.db, std::path::Path::new(&folder), &core.assets, &report);
            core.set_sync(|s| (s.progress, s.busy) = (None, Busy::Nothing));
            let now = util::now_ms();
            match result {
                Ok(sync::Outcome { away: Some(unsent), .. }) => {
                    let (items, count) = {
                        let db = core.db.lock().unwrap();
                        // One line per item, as it is now (a song created then deleted is one "deleted" line).
                        let mut seen = std::collections::HashSet::new();
                        let latest: Vec<_> = unsent.iter().rev().filter(|e| seen.insert((&e.kind, &e.id))).collect();
                        let count = latest.len();
                        let items: Vec<_> = latest.into_iter().rev().take(AWAY_SHOWN).map(|e| AwayItem { kind: e.kind.clone(), label: db.away_label(e).unwrap_or_default(), deleted: e.data.is_none() }).collect();
                        (items, count)
                    };
                    core.set_sync(|s| (s.state, s.away, s.away_count) = (SyncStatus::Away, items, count));
                }
                Ok(mut o) => {
                    let mut applied = std::mem::take(&mut o.touched.applied);
                    let more = applied.len().saturating_sub(LOG_ITEMS);
                    applied.truncate(LOG_ITEMS);
                    // Files held back are retried every round: log them when they change, not every 2 minutes.
                    let problems = std::mem::take(&mut o.problems).join("; ");
                    let news = !problems.is_empty() && core.is_new_error(&problems);
                    if o.pushed > 0 || !applied.is_empty() || news {
                        core.log_round(Round { at: now, pushed: o.pushed, applied, more, error: problems.clone() });
                    }
                    core.synced(o);
                    core.set_sync(|s| (s.state, s.message, s.last) = (SyncStatus::Ok, problems, now));
                }
                Err(e) => {
                    log::error!("sync: {e}");
                    // A folder that stays offline fails every round: log it once, not every 2 minutes.
                    core.log_error_once(&e.to_string());
                    core.set_sync(|s| (s.state, s.message) = (SyncStatus::Error, e.to_string()));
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

/// The active Bible, shared with the chapter on air (which keeps its own after a switch).
type ActiveBible = Option<std::sync::Arc<BibleIndex>>;

fn open_library(app: &tauri::App) -> Result<(Db, Db, ActiveBible), Box<dyn std::error::Error>> {
    let dir = app.path().app_data_dir()?;
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("library.sqlite");
    let db = Db::open(&path)?;
    let bible = db.bible()?.map(|b| std::sync::Arc::new(BibleIndex::new(b)));
    log::info!("library {path:?}: {} songs, machine {}", db.song_count()?, db.machine());
    let read = Db::reader(&path)?;
    Ok((db, read, bible))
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
        // A file in the app's log folder: a release build on Windows has no console. One file, capped (see kb/debugging.md).
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .targets([
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Stdout),
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::LogDir { file_name: Some("churchdisplay".into()) }),
                ])
                .max_file_size(1_000_000)
                .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepOne)
                .build(),
        )
        .setup(|app| {
            std::panic::set_hook(Box::new(|i| log::error!("panic: {i}")));
            let (tx, _) = broadcast::channel(16);
            let t = std::time::Instant::now();
            let (db, read, bible) = open_library(app)?;
            log::info!("library ready in {:?}", t.elapsed());
            let settings = db.settings()?;
            let output_monitor = settings.output_monitor.clone();
            let assets = app.path().app_data_dir()?.join("assets");
            std::fs::create_dir_all(&assets)?;
            let folder = db.sync_folder()?;
            let docs = docs::Docs::open(app.path().app_data_dir()?.join("docs"))?;
            let (kick, kicked) = mpsc::channel();
            let core = Arc::new(Core {
                db: Mutex::new(db), bible: RwLock::new(bible), kick, live: Default::default(), settings: Mutex::new(settings), docs: Mutex::new(docs), assets,
                tx, app: Some(app.handle().clone()), job: Mutex::new(()), backups: app.path().app_data_dir()?.join("backups"),
                read: Some(Mutex::new(read)),
            });
            {
                let mut l = core.live.lock().unwrap();
                core.retheme(&mut l);
                let start = core.settings.lock().unwrap().startup_screen.clone();
                (l.blank, l.logo) = (start == "blank", start == "logo");
            }
            core.live.lock().unwrap().sync = SyncState { state: if folder.is_empty() { SyncStatus::Off } else { SyncStatus::Ok }, folder, ..Default::default() };
            core.live.lock().unwrap().update.auto = core.db.lock().unwrap().update_auto()?;
            core.live.lock().unwrap().remote_off = !core.db.lock().unwrap().remote_on()?;
            // Libraries from before sync, or from before several Bibles: log their Bibles once, so other PCs get them.
            let (unlogged, active) = core.db.lock().unwrap().unlogged_bibles()?;
            for t in unlogged {
                let b = core.db.lock().unwrap().bible_named(&t)?;
                if let Some(Err(e)) = b.map(|b| sync::publish_bible(&core.db, &core.assets, &b)) {
                    log::error!("could not prepare the Bible {t} for sync: {e}");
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
            let router = api::router(core.clone());
            app.manage(core.clone());
            tauri::async_runtime::spawn(async move {
                let l = tokio::net::TcpListener::bind(("0.0.0.0", port())).await.unwrap_or_else(|e| panic!("port {}: {e}", port()));
                axum::serve(l, router.into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap();
            });
            if headless() {
                if let Some(w) = app.get_webview_window("main") {
                    w.hide()?;
                }
            } else {
                window::place_output(app.handle(), &output_monitor)?;
                window::watch_monitors(core);
            }
            Ok(())
        })
        .on_window_event(|w, e| {
            if let (true, WindowEvent::DragDrop(d)) = (w.label() == "main", e) {
                window::drag_drop(w, d);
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
    use super::*;

    /// The pages compare these strings: they must not change with the enums.
    #[test]
    fn status_enums_keep_their_json_names() {
        fn j(v: &impl Serialize) -> String {
            serde_json::to_string(v).unwrap()
        }
        assert_eq!([j(&SyncStatus::Off), j(&SyncStatus::Ok), j(&SyncStatus::Error), j(&SyncStatus::Away)], [r#""off""#, r#""ok""#, r#""error""#, r#""away""#]);
        assert_eq!([j(&Busy::Nothing), j(&Busy::Backup), j(&Busy::Sync), j(&Busy::Restore), j(&Busy::Update)], [r#""""#, r#""backup""#, r#""sync""#, r#""restore""#, r#""update""#]);
        assert_eq!([j(&live::Kind::None), j(&live::Kind::Song), j(&live::Kind::Bible), j(&live::Kind::Pdf), j(&live::Kind::Video)], [r#""""#, r#""song""#, r#""bible""#, r#""pdf""#, r#""video""#]);
    }
}
