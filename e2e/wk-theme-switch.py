# Measures light/dark theme switching in WebKitGTK, the engine the app uses on Linux. Run: start the demo
# (e2e/demo-server.sh) and pass URLs:
#   python3 e2e/wk-theme-switch.py "http://127.0.0.1:5198/e2e/demo.html?page=flow" …
# Six toggles of the theme button, one per second; output per URL: longest frame (ms), frames longer than 34 ms across
# all toggles, and ms from click to the first frame in the new theme (median). The window is off-screen.
import sys, gi
gi.require_version("Gtk", "3.0"); gi.require_version("WebKit2", "4.1")
from gi.repository import Gtk, WebKit2, GLib
urls = sys.argv[1:]
win = Gtk.OffscreenWindow(); win.set_default_size(1440, 900)
wv = WebKit2.WebView(); wv.set_size_request(1440, 900); win.add(wv); win.show_all()
wv.get_settings().set_hardware_acceleration_policy(WebKit2.HardwareAccelerationPolicy.ALWAYS)
JS = """
return await (async () => {
  const btn = document.querySelector('.mode-toggle'); if (!btn) return 'no theme button';
  const frames = []; const firsts = []; let last = performance.now(), run = true;
  const f = (now) => { frames.push(now - last); last = now; if (run) requestAnimationFrame(f); }; requestAnimationFrame(f);
  for (let k = 0; k < 6; k++) {
    await new Promise((r) => setTimeout(r, 1000));
    const mode = document.documentElement.dataset.mode, t0 = performance.now();
    btn.click();
    await new Promise((r) => { const w = () => document.documentElement.dataset.mode !== mode ? requestAnimationFrame(() => { firsts.push(performance.now() - t0); r(); }) : requestAnimationFrame(w); w(); });
  }
  await new Promise((r) => setTimeout(r, 1000)); run = false; frames.shift();
  firsts.sort((a, b) => a - b);
  return JSON.stringify({ max: +Math.max(...frames).toFixed(1), long: frames.filter((x) => x > 34).length, first: +firsts[firsts.length >> 1].toFixed(1) });
})()
"""
def run(i):
    if i >= len(urls): Gtk.main_quit(); return
    wv.load_uri(urls[i])
    def measure():
        def done(obj, res):
            try: r = obj.call_async_javascript_function_finish(res); print(urls[i].split('?')[1], r.to_string(), flush=True)
            except Exception as e: print(urls[i], "ERR", e, flush=True)
            run(i + 1)
        wv.call_async_javascript_function(JS, -1, None, None, None, None, done)
        return False
    # WebKitGTK warms up for the first ~10 s after launch (up to 21 long frames in any theme) — the first
    # URL waits longer, otherwise the measurement shows the warm-up rather than the theme.
    GLib.timeout_add(12000 if i == 0 else 3500, measure)
run(0); Gtk.main()
