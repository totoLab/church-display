//! The projector window and the monitors.
use crate::api::link_docs;
use crate::Shared;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

/// Files dragged onto the operator window. The webview never learns a dropped file's path, so the drop is taken here
/// and handed to the page as events.
pub(crate) fn drag_drop(w: &tauri::Window, e: &tauri::DragDropEvent) {
    use tauri::DragDropEvent as D;
    let (name, detail) = match e {
        D::Enter { paths, .. } if !paths.is_empty() => ("cd-drag", serde_json::json!(true)),
        D::Leave => ("cd-drag", serde_json::json!(false)),
        D::Drop { paths, .. } if !paths.is_empty() => ("cd-drop", link_docs(&w.state::<Shared>(), paths.clone())),
        _ => return,
    };
    if let Some(view) = w.app_handle().get_webview_window(w.label()) {
        if let Err(e) = view.eval(format!("dispatchEvent(new CustomEvent('{name}', {{ detail: {detail} }}))")) {
            log::error!("drag and drop: {e}");
        }
    }
}

/// Position of the monitor the operator window is on (falling back to the one at the origin).
/// Wayland/GNOME reports no primary monitor, so this is how we tell "the operator's screen" apart.
pub(crate) fn operator_monitor(app: &tauri::AppHandle) -> Option<tauri::Monitor> {
    app.get_webview_window("main").and_then(|w| w.current_monitor().ok().flatten())
}

/// Put the projector window on `wanted` (a monitor name; "" or not connected = automatic: the first monitor the
/// operator window isn't on). With no such monitor it becomes a small preview window.
pub(crate) fn place_output(app: &tauri::AppHandle, wanted: &str) -> tauri::Result<()> {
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

/// Tauri has no monitor-plugged event: watch the monitor list and re-place the projector when it changes.
pub(crate) fn watch_monitors(c: Shared) {
    std::thread::spawn(move || {
        let layout = |app: &tauri::AppHandle| -> Vec<(Option<String>, i32, i32)> {
            app.available_monitors().unwrap_or_default().iter().map(|m| (m.name().cloned(), m.position().x, m.position().y)).collect()
        };
        let mut seen = layout(c.app());
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let now = layout(c.app());
            if now != seen {
                seen = now;
                let wanted = c.settings.lock().unwrap().output_monitor.clone();
                if let Err(e) = place_output(c.app(), &wanted) {
                    log::error!("could not move the output window after a monitor change: {e}");
                }
            }
        }
    });
}
