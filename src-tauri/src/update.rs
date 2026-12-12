//! New versions from GitHub Releases (signed, see PLAN.md "Auto-update"). Checks by itself, installs only on a click.
use crate::{backup, Shared};
use serde::Serialize;
use std::time::Duration;
use tauri_plugin_updater::{Update, UpdaterExt};

/// Part of the live state, so the operator window follows it like everything else.
#[derive(Clone, Serialize, Default)]
pub struct UpdateState {
    /// This PC checks by itself (Settings → Generale).
    pub auto: bool,
    /// Version waiting to be installed; "" = none.
    pub version: String,
    pub notes: String,
    /// Download percentage while installing.
    pub progress: Option<u8>,
}

fn set(core: &Shared, f: impl FnOnce(&mut UpdateState)) {
    f(&mut core.live.lock().unwrap().update);
    core.broadcast();
}

async fn find(core: &Shared) -> Result<Option<Update>, String> {
    let mut b = core.app().updater_builder();
    // Debug builds only: try a whole update against a local latest.json (see kb/updates.md).
    if let Some(url) = cfg!(debug_assertions).then(|| std::env::var("CD_UPDATE_URL").ok()).flatten() {
        b = b.endpoints(vec![url.parse().map_err(|_| "CD_UPDATE_URL")?]).map_err(|e| e.to_string())?;
    }
    b.build().map_err(|e| e.to_string())?.check().await.map_err(|e| e.to_string())
}

/// Ask GitHub and show what it says. `true` = a newer version is waiting.
pub async fn check(core: &Shared) -> Result<bool, String> {
    let u = find(core).await?;
    let found = u.is_some();
    set(core, |s| (s.version, s.notes) = u.map(|u| (u.version, u.body.unwrap_or_default())).unwrap_or_default());
    Ok(found)
}

/// The check nobody asked for: offline or GitHub down = no news, silently.
pub async fn check_quietly(core: Shared) {
    if let Err(e) = check(&core).await {
        log::warn!("update check: {e}");
    }
}

/// At startup, then once a day, on its own thread: never in the way of sync or the screen.
pub fn check_loop(core: Shared) {
    loop {
        if core.live.lock().unwrap().update.auto {
            tauri::async_runtime::block_on(check_quietly(core.clone()));
        }
        std::thread::sleep(Duration::from_secs(24 * 3600));
    }
}

/// Backup, download, install, restart. Blocking; the caller holds the job lock.
pub fn install(core: &Shared) -> Result<(), String> {
    let update = tauri::async_runtime::block_on(find(core))?.ok_or("Nessun aggiornamento disponibile")?;
    backup::make(&core.db, &core.backups, "update")?;
    set(core, |s| s.progress = Some(0));
    let (mut got, mut shown) = (0u64, 0);
    let bytes = tauri::async_runtime::block_on(update.download(
        |chunk, total| {
            got += chunk as u64;
            let p = (got * 100 / total.unwrap_or(u64::MAX).max(1)).min(100) as u8;
            if p != shown {
                shown = p;
                set(core, |s| s.progress = Some(p));
            }
        },
        || {},
    ));
    // On Windows `install` closes the app itself and the installer opens the new one.
    let done = bytes.and_then(|b| update.install(b));
    set(core, |s| s.progress = None);
    done.map_err(|e| e.to_string())?;
    core.app().restart()
}
