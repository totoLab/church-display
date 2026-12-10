# Projector window on the right monitor (Linux / GNOME Wayland)

Code: `place_output` in `src-tauri/src/window.rs`.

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

- Windows: startup placement and live switching verified with two monitors on a Windows 10 PC (see [windows.md](windows.md)).
- Monitor picker in Settings (built 2026-11-25): `place_output` leaves fullscreen first, then `set_fullscreen_on_monitor`.
  Verified on Windows with two monitors. On Linux/Wayland it does **not** work, see below.
- Hot-plug: a thread polls `available_monitors()` every 2 s and re-runs `place_output` when the list changes.
  Verified on Windows (unplug → preview window, replug → fullscreen). On GNOME, replugging the monitor the projector
  was on brings it back there by itself; only choosing another monitor in Settings needs Super+Shift+arrow.

## GNOME ignores the chosen monitor (Mutter 51.1, GTK 3.24.52, 2026-11-28)

With LC27G5xT (2560×1440 at 0,0) and Mi TV (1920×1080 at 2560,0), choosing Mi TV leaves the projector fullscreen on
the LC27G5xT (confirmed by looking at the screens, not just `/api/debug`). Not our bug: a bare Python GTK3 window
and a GTK4 window calling `fullscreen_on_monitor(1)` also always go fullscreen on the LC27G5xT. Tauri passes the right
monitor down (`find_monitor_for_position` → tao → `gtk_window_fullscreen_on_monitor`); the compositor drops it.
A 300 ms pause between leaving and re-entering fullscreen didn't help.
Workaround on GNOME: focus the projector window and press Super+Shift+← / →. The church PC runs Windows, where it works.
Repro scripts are not kept; the test is about 15 lines of PyGObject: `fullscreen_on_monitor(screen, i)` for each i, then
print `display.get_monitor_at_window(...)`.

## Useful facts

- `xrandr` works against Xwayland and lists both monitors, but positions/primary there don't drive Tauri on Wayland.
- `GDK_BACKEND=wayland` is what the app runs with on this machine; `wmctrl` only sees Xwayland windows, so it can't inspect ours.
- GNOME refuses screenshots requested from outside the session (`gnome-screenshot` → AccessDenied), so we can't
  screenshot the real windows from a terminal tool. Hence `/api/debug`.
