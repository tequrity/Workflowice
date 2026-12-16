# Section-switch measurement in WebKitGTK — the same engine the app uses on Linux.
# Run: GDK_BACKEND=x11 python3 e2e/wk-nav-switch.py [--size 1440x900] [--rounds 3] [--budget <ms>] [--page-budget <ms>] [--css <experiment>] <demo URL> …
#   URL — e2e/demo.html with parameters (?style=winter&mood=fog&theme=dark); prefer the production demo build (e2e/vite.demo.config.mjs),
#   since the React dev build is several times slower. The measurement itself is e2e/nav-switch.js (shared with cdp-nav-switch.mjs).
# For each URL: all sections in a loop (the first round is cold, with page code lazy-loading), per section:
#   commit — click to first DOM change (React render); layout — style and layout recalculation after it;
#   ready — until the frame showing the new page; settled — two more frames after that; gap — longest frame within 1 s;
#   drop — dropped frames within 1 s (16.7 ms frame). Output: one JSON line per URL: medians of the "warm" rounds and the worst.
# --budget: exit code 1 if the settled median of any URL exceeds the budget (regression guard, e2e/nav-budget.sh);
# --page-budget — the same for each section's own median (one slow section gets lost in the URL median).
# The window is off-screen.
import sys, json, gi
gi.require_version("Gtk", "3.0"); gi.require_version("WebKit2", "4.1")
from gi.repository import Gtk, WebKit2, GLib

args = sys.argv[1:]
size, rounds, budget, page_budget, css, urls = (1440, 900), 3, None, None, "", []
while args:
    a = args.pop(0)
    if a == "--size": w, h = args.pop(0).split("x"); size = (int(w), int(h))
    elif a == "--rounds": rounds = int(args.pop(0))
    elif a == "--budget": budget = float(args.pop(0))
    elif a == "--page-budget": page_budget = float(args.pop(0))
    elif a == "--css": css = args.pop(0)  # for experiments: extra CSS injected before measuring
    else: urls.append(a)

win = Gtk.OffscreenWindow(); win.set_default_size(*size)
wv = WebKit2.WebView(); wv.set_size_request(*size); win.add(wv); win.show_all()
s = wv.get_settings(); s.set_hardware_acceleration_policy(WebKit2.HardwareAccelerationPolicy.ALWAYS)

import os
JS = "const rounds = %d;\n" % rounds + ("{ const st = document.createElement('style'); st.textContent = %s; document.head.appendChild(st); }\n" % json.dumps(css) if css else "") + open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "nav-switch.js"), encoding="utf-8").read()

def med(xs):
    xs = sorted(xs); return xs[len(xs) // 2] if xs else -1

failed = []
def summarize(url, rows):
    warm = [x for x in rows if x["r"] > 0] or rows
    cold = [x for x in rows if x["r"] == 0]
    pages = {}
    for x in warm: pages.setdefault(x["page"], []).append(x)
    res = {
        "url": url.split("?")[1] if "?" in url else url,
        "settled": med([x["settled"] for x in warm]), "ready": med([x["ready"] for x in warm]),
        "commit": med([x["commit"] for x in warm]), "layout": med([x["layout"] for x in warm]),
        "gap": med([x["gap"] for x in warm]), "drop": med([x["drop"] for x in warm]),
        "worst": max((x["settled"] for x in warm), default=-1),
        "coldSettled": med([x["settled"] for x in cold]),
        "pages": {k: {"settled": med([x["settled"] for x in v]), "commit": med([x["commit"] for x in v]), "layout": med([x["layout"] for x in v]), "drop": med([x["drop"] for x in v])} for k, v in pages.items()},
    }
    print(json.dumps(res, ensure_ascii=False), flush=True)
    if budget is not None and res["settled"] > budget: failed.append(res["url"])
    if page_budget is not None:
        failed.extend("%s → %s (%s ms)" % (res["url"], k, v["settled"]) for k, v in res["pages"].items() if v["settled"] > page_budget)

def run(i):
    if i >= len(urls): Gtk.main_quit(); return
    wv.load_uri(urls[i])
    def measure():
        def done(obj, res):
            try:
                r = obj.call_async_javascript_function_finish(res); summarize(urls[i], json.loads(r.to_string()))
            except Exception as e: print(urls[i], "ERR", e, flush=True); failed.append(urls[i])
            run(i + 1)
        wv.call_async_javascript_function(JS, -1, None, None, None, None, done)
        return False
    # WebKitGTK warms up for the first ~10 s — the first URL waits longer.
    GLib.timeout_add(12000 if i == 0 else 4000, measure)

run(0); Gtk.main()
if failed:
    print("✗ over budget (%s / %s ms per section): %s" % (budget, page_budget, ", ".join(failed)), file=sys.stderr); sys.exit(1)
