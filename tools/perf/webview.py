# Usage: webview.py <url> <script.js>. A full-screen WebKitGTK window (the Linux app's engine, at the size a projector
# would get) that runs the script after load. It has to be on screen: an offscreen window never plays video.
# webview.py webkit://gpu: prints the page's text (renderer, GL, compositing) and exits.
import os, sys, gi
gi.require_version('Gtk', '3.0'); gi.require_version('WebKit2', '4.1')
from gi.repository import Gtk, WebKit2, GLib
w = Gtk.Window(); w.set_default_size(1280, 720); w.fullscreen()
v = WebKit2.WebView(); w.add(v); w.show_all()
url = sys.argv[1]
js = open(sys.argv[2]).read() if len(sys.argv) > 2 else 'document.body.innerText'
def printed(view, res, _=None):
    print(view.evaluate_javascript_finish(res).to_string()); Gtk.main_quit()
def loaded(view, ev):
    if ev != WebKit2.LoadEvent.FINISHED: return
    done = printed if url.startswith('webkit://') else None
    GLib.timeout_add(1500, lambda: view.evaluate_javascript(js, -1, None, None, None, done, None) and False)
v.connect('load-changed', loaded); v.load_uri(url); GLib.timeout_add(int(os.environ.get('PERF_WEBVIEW_S', '100')) * 1000, Gtk.main_quit); Gtk.main()
