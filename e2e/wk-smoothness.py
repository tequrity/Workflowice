# Theme smoothness measurement in WebKitGTK, the engine the app uses on Linux (Chrome does not show the stutter in the
# demo). Run: start the demo (e2e/demo-server.sh) and pass URLs:
#   python3 e2e/wk-smoothness.py "http://127.0.0.1:5198/e2e/demo.html?page=flow&style=matrix&theme=dark" …
# Output per URL: fps, p50/p95 frame duration (ms), long (frames longer than 34 ms), free (how many times an empty
# handler managed to run in 6 s; fewer means the main thread is busy with style and layout recalculation). The window is
# off-screen.
import sys, json, gi
gi.require_version("Gtk", "3.0"); gi.require_version("WebKit2", "4.1")
from gi.repository import Gtk, WebKit2, GLib
urls = sys.argv[1:]
win = Gtk.OffscreenWindow(); win.set_default_size(1440, 900)
wv = WebKit2.WebView(); wv.set_size_request(1440, 900); win.add(wv); win.show_all()
s = wv.get_settings(); s.set_hardware_acceleration_policy(WebKit2.HardwareAccelerationPolicy.ALWAYS)
JS = """
return await (async () => { document.documentElement.dataset.active = "1"; await new Promise((r) => setTimeout(r, 500));
  let spins = 0, stop = false; const mc = new MessageChannel(); mc.port1.onmessage = () => { spins++; const x = performance.now(); while (performance.now() - x < 0.5); if (!stop) mc.port2.postMessage(0); }; mc.port2.postMessage(0);
  const t = []; let last = performance.now(); const end = last + 6000; let i = 0;
  await new Promise((done) => { const f = (now) => { t.push(now - last); last = now;
    if (i++ % 3 === 0) window.dispatchEvent(new PointerEvent('pointermove', { clientX: 200 + (i * 7) % 900, clientY: 150 + (i * 5) % 600 }));
    if (now < end) requestAnimationFrame(f); else done(); }; requestAnimationFrame(f); });
  stop = true; t.shift(); t.sort((a, b) => a - b);
  return JSON.stringify({ frames: t.length, fps: +(t.length / 6).toFixed(1), p50: +t[t.length >> 1].toFixed(1), p95: +t[Math.floor(t.length * .95)].toFixed(1), long: t.filter((x) => x > 34).length, free: spins });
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
