# Projector window on the right monitor (Linux / GNOME Wayland)

Code: `open_output` in `src-tauri/src/main.rs`.

## Symptoms seen

"Wrong screens" and "impossible to read the interface": the fullscreen projector window opened on the laptop panel,
on top of the operator window.

## Root causes

1. **Wayland ignores window positions set by the app.** `WebviewWindowBuilder::position(x, y)` then `.fullscreen(true)`
   lands wherever the compositor likes. Fix: build the window, then `set_fullscreen_on_monitor(monitor.position())`,
   which asks the compositor for fullscreen on that output.
2. **GNOME on Wayland reports no primary monitor** (`app.primary_monitor()` → `None`). The original rule
   "first monitor that isn't the primary" therefore picked the laptop panel. Fix: choose the first monitor that is not
   the one the operator window (`main`) is on, falling back to the monitor at the origin.

Verified with `/api/debug` (see [debugging.md](debugging.md)) on a laptop panel (1920×1080 at 0,0) plus an external
2560×1440 at 1920,0: `output` fullscreen on the external monitor, `main` on the panel.

## Still open

- Windows behaviour is untested (needs the church PC). PLAN.md M0.
- Monitor picker in Settings (built 2026-11-25): `place_output` leaves fullscreen first, then `set_fullscreen_on_monitor`.
  Moving between two real monitors at runtime is not yet verified (one monitor connected at the time).

## Useful facts

- `xrandr` works against Xwayland and lists both monitors, but positions/primary there don't drive Tauri on Wayland.
- `GDK_BACKEND=wayland` is what the app runs with on this machine; `wmctrl` only sees Xwayland windows, so it can't inspect ours.
- GNOME refuses screenshots requested from outside the session (`gnome-screenshot` → AccessDenied), so we can't
  screenshot the real windows from a terminal tool. Hence `/api/debug`.
