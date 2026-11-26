# Usage: WEBKIT_DISABLE_DMABUF_RENDERER=1 GDK_BACKEND=wayland python3 -I tools/wk-shot.py <url|file> <out.png> [javascript run after load]
# Screenshot a page in WebKitGTK (the engine of the Linux app), to catch WebKit-only rendering bugs Chromium hides.
import sys, gi
gi.require_version('Gtk','3.0'); gi.require_version('WebKit2','4.1')
from gi.repository import Gtk, WebKit2, GLib
w=Gtk.OffscreenWindow(); v=WebKit2.WebView(); v.set_size_request(1440,900); w.add(v); w.show_all()
def done(view,res):
    s=view.get_snapshot_finish(res); s.write_to_png(sys.argv[2]); Gtk.main_quit()
def loaded(view,ev):
    if ev==WebKit2.LoadEvent.FINISHED:
        if len(sys.argv)>3: GLib.timeout_add(1500, lambda: view.evaluate_javascript(sys.argv[3],-1,None,None,None,None,None) and False)
        GLib.timeout_add(3000, lambda: view.get_snapshot(WebKit2.SnapshotRegion.FULL_DOCUMENT, WebKit2.SnapshotOptions.NONE, None, done) and False)
v.connect('load-changed',loaded); v.load_uri(sys.argv[1] if '://' in sys.argv[1] else 'file://'+sys.argv[1]); Gtk.main()
