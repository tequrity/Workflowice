#!/usr/bin/env bash
# Layout check in a real browser (unit tests cannot see CSS), at several window widths including a phone:
# - chat: a large paste in a message and in a process step stays within the feed;
# - planner cells and events, the notes tree and editor stay within the page;
# - contents of the top card, the section bar (with and without labels) and the right column stay in their cards;
# - the settings menu shows section names; the sync card (hosting from the PC) stays within its section;
# - a selected chat message or item glows with the accent (?lamp=1);
# - finally, section-switch speed in WebKitGTK (e2e/nav-budget.sh).
#
# Requires Chrome/Chromium; without it the check is skipped with a warning (exit 0).
set -euo pipefail
cd "$(dirname "$0")/.."
source e2e/demo-server.sh
if [[ -z "$chrome" ]]; then echo "⚠ Chrome/Chromium not found — layout check skipped"; exit 0; fi
demo_start
# A browser that cannot start (for example, no sandbox inside a container) is reported once instead of failing every check.
if ! timeout 60 "$chrome" --headless=new --user-data-dir="$tmp/probe" --dump-dom about:blank >/dev/null 2>"$tmp/probe.log"; then
  echo "✗ The browser does not start: $chrome" >&2
  tail -n 5 "$tmp/probe.log" >&2
  exit 1
fi
fail=0
# Layout check result for a window size and demo parameters. Chrome makes no window narrower than 500 px, so a phone is a
# frame of the exact size inside a larger window (see demo.html).
layout_of() {
  local size="$1" query="$2"
  if ((${size%,*} < 500)); then query="frame=${size/,/x}&$query"; size=1280,1000; fi
  "$chrome" --headless=new --user-data-dir="$tmp/profile" --window-size="$size" --virtual-time-budget=8000 \
    --dump-dom "http://127.0.0.1:$port/e2e/demo.html?$query" 2>/dev/null \
    | grep -o 'data-layout="[^"]*"' || echo 'data-layout="no result"'
}
for size in 1280,800 1920,1080 1100,800 1000,700 900,700; do
  for variant in "page=processes" "page=report&theme=dark" "page=report&theme=light&style=diesel" "page=planner&view=week" "page=planner&view=day&theme=dark" "page=notes&note=n6&style=cyber" "page=chat&theme=light" "page=chat&theme=dark" "page=chat&theme=light&side=0" "page=planner&view=month" "page=planner&view=week&theme=dark" "page=notes" "page=notes&theme=dark&note=n6" "page=flow" "page=flow&theme=dark&chan=2" "page=flow&nav=wide&style=diesel" "page=chat&nav=wide&style=glass&theme=dark" "page=flow&style=cyber&theme=dark" "page=flow&chan=5&theme=light" "page=flow&chan=5&style=cyber&theme=light" "page=flow&chan=5&style=glass&theme=light" "page=settings&style=cyber&theme=light" "page=settings&nav=wide" "page=stats&clock=18:05&statsPeriod=day" "page=stats&clock=18:05&statsPeriod=custom&statsFrom=2026-11-10&statsTo=2026-11-24&theme=dark" "page=stats&clock=18:05&statsView=agents&statsPeriod=day&style=matrix&theme=light" \
    "page=flow&style=cathedral&theme=dark" "page=chat&style=cathedral&theme=light" "page=settings&style=cathedral&theme=dark" \
    "page=notes&note=n6&style=cathedral&theme=dark" "page=planner&view=week&style=cathedral&theme=light" \
    "page=flow&style=heraldic&theme=dark" "page=flow&chan=5&style=heraldic&theme=light" "page=chat&style=heraldic&theme=light" "page=chat&style=heraldic&theme=dark" \
    "page=settings&style=heraldic&theme=dark" "page=settings&nav=wide&style=heraldic&theme=light" "page=notes&note=n6&style=heraldic&theme=light" \
    "page=planner&view=week&style=heraldic&theme=dark" "page=report&style=heraldic&theme=light" "page=stats&clock=18:05&statsPeriod=day&style=heraldic&theme=dark" \
    "page=processes&style=heraldic&theme=dark" "page=chat&nav=wide&style=heraldic&theme=dark&accent=b9c0cc" \
    "page=flow&style=grimoire&theme=dark" "page=flow&chan=5&style=grimoire&theme=light" "page=chat&style=grimoire&theme=light" "page=chat&style=grimoire&theme=dark" \
    "page=settings&style=grimoire&theme=dark" "page=settings&nav=wide&style=grimoire&theme=light" "page=notes&note=n6&style=grimoire&theme=light" \
    "page=planner&view=week&style=grimoire&theme=dark" "page=report&style=grimoire&theme=light" "page=stats&clock=18:05&statsPeriod=day&style=grimoire&theme=dark" \
    "page=processes&style=grimoire&theme=dark" "page=chat&nav=wide&style=grimoire&theme=dark&accent=c8cfe0" \
    "page=flow&style=citadel&theme=dark" "page=flow&chan=5&style=citadel&theme=light" "page=chat&style=citadel&theme=light" "page=chat&style=citadel&theme=dark" \
    "page=settings&style=citadel&theme=dark" "page=settings&nav=wide&style=citadel&theme=light" "page=notes&note=n6&style=citadel&theme=light" \
    "page=planner&view=week&style=citadel&theme=dark" "page=report&style=citadel&theme=light" "page=stats&clock=18:05&statsPeriod=day&style=citadel&theme=dark" \
    "page=processes&style=citadel&theme=dark" "page=chat&nav=wide&style=citadel&theme=dark&accent=d6e3ec" \
    "page=flow&style=winter&theme=dark" "page=flow&chan=5&style=winter&theme=light&mood=frost" "page=chat&style=winter&theme=light" "page=chat&style=winter&theme=dark&mood=dusk" \
    "page=chat&style=winter&theme=dark&mood=frost" "page=chat&style=winter&theme=light&mood=dusk" "page=settings&style=winter&theme=dark" \
    "page=settings&nav=wide&style=winter&theme=light&mood=frost" "page=notes&note=n6&style=winter&theme=light&mood=dusk" \
    "page=planner&view=week&style=winter&theme=dark&mood=frost" "page=report&style=winter&theme=light" "page=stats&clock=18:05&statsPeriod=day&style=winter&theme=dark&mood=dusk" \
    "page=processes&style=winter&theme=light&mood=frost" "page=chat&nav=wide&style=winter&theme=dark&mood=dusk&accent=a9b8e6"; do
    theme="$variant"
    res="$(layout_of "$size" "paste=1&layout=1&$variant")"
    if [[ "$res" == 'data-layout="ok"' ]]; then echo "  ✓ layout $size $theme"
    else echo "  ✗ layout $size $theme: $res"; fail=1; fi
  done
done
# Phone: the report has the most buttons in the top card; all of them, "Edit" included, are fully visible in every style
# and theme, in the Ukrainian interface (the longest labels) and in other languages.
for size in 360,780 390,844; do
  for variant in {a,b,c,cyber,diesel,matrix,glass,cathedral,heraldic,grimoire,citadel,winter}"&theme="{light,dark} \
    "heraldic&theme=light&lang="{en,id,de,es,fr,pt-BR,hi,bn,ar,ja,zh-CN}; do
    res="$(layout_of "$size" "layout=1&page=report&style=$variant")"
    if [[ "$res" == 'data-layout="ok"' ]]; then echo "  ✓ report on a phone $size $variant"
    else echo "  ✗ report on a phone $size $variant: $res"; fail=1; fi
  done
done
# Settings → Sync: hosting from the PC (all expanded), two connection paths, "PC unavailable", the "Enable hosting" flow
# → tray offer → hosting card, in light and several themed styles, at desktop and phone width (≤ 640 px).
for size in 1280,800 600,1000 390,844; do
  for variant in "page=settings&tab=10&upd=1&theme=light" "page=settings&tab=10&upd=1&style=cyber&theme=dark" \
    "page=settings&tab=7&theme=light" "page=settings&tab=7&theme=dark" \
    "page=settings&tab=4&hub=1&syncOpen=1&theme=light" "page=settings&tab=4&hub=1&syncOpen=1&theme=dark" \
    "page=settings&tab=4&hub=1&syncOpen=1&style=cyber&theme=light" "page=settings&tab=4&hub=port&syncOpen=1&style=glass&theme=dark" \
    "page=settings&tab=4&hub=noaddr&style=matrix&theme=light" "page=settings&tab=4&sync=off&style=diesel&theme=light" \
    "page=settings&tab=4&syncSource=pc&syncState=offline&syncWhy=1&theme=dark" "page=settings&tab=4&syncSource=pc&syncState=offline&syncWhy=1&theme=light" "page=settings&tab=4&sync=off&syncShare=1&theme=light" \
    "page=settings&tab=10&upd=1&style=cathedral&theme=light" "page=settings&tab=4&hub=1&syncOpen=1&style=cathedral&theme=dark" \
    "page=settings&tab=10&upd=1&style=heraldic&theme=dark" "page=settings&tab=4&hub=1&syncOpen=1&style=heraldic&theme=light" \
    "page=settings&tab=10&upd=1&style=grimoire&theme=light" "page=settings&tab=4&hub=1&syncOpen=1&style=grimoire&theme=dark" \
    "page=settings&tab=10&upd=1&style=citadel&theme=dark" "page=settings&tab=4&hub=1&syncOpen=1&style=citadel&theme=light" \
    "page=settings&tab=10&upd=1&style=winter&theme=dark&mood=dusk" "page=settings&tab=4&hub=1&syncOpen=1&style=winter&theme=light" \
    "page=settings&tab=4&syncCopied=1&theme=light" "page=settings&tab=4&syncCopied=1&style=cyber&theme=dark"; do
    res="$(layout_of "$size" "layout=1&$variant")"
    if [[ "$res" == 'data-layout="ok"' ]]; then echo "  ✓ layout $size $variant"
    else echo "  ✗ layout $size $variant: $res"; fail=1; fi
  done
done
# Clicking the timer above the feed selects the process: the timer glows like a selected entry, layout does not shift.
for size in 1280,800 390,844; do
  for variant in "theme=light" "theme=dark" "style=cathedral&theme=dark" "style=heraldic&theme=light" "style=grimoire&theme=dark" \
    "style=citadel&theme=light" "style=winter&theme=dark&mood=dusk" "style=winter&theme=light&mood=frost" "lang=ar&theme=dark"; do
    res="$(layout_of "$size" "layout=1&timerPick=1&side=0&page=chat&$variant")"
    if [[ "$res" == 'data-layout="ok"' ]]; then echo "  ✓ timer selection $size $variant"
    else echo "  ✗ timer selection $size $variant: $res"; fail=1; fi
  done
done
# Selected message and item: outline + "dim lamp" (accent fill and glow) in light and dark
# themes, themed styles, at desktop and phone width; layout does not shift.
for size in 1280,800 390,844; do
  for variant in "theme=light" "theme=dark" "style=c&theme=light" "style=cyber&theme=dark" "style=glass&theme=light" \
    "style=diesel&theme=dark" "style=matrix&theme=light" "style=cathedral&theme=dark" "style=cathedral&theme=light" \
    "style=heraldic&theme=dark" "style=heraldic&theme=light" "style=grimoire&theme=dark" "style=grimoire&theme=light" \
    "style=citadel&theme=dark" "style=citadel&theme=light" \
    "style=winter&theme=dark" "style=winter&theme=light&mood=frost" "style=winter&theme=dark&mood=dusk" "style=winter&theme=light&mood=dusk"; do
    res="$(layout_of "$size" "layout=1&lamp=1&page=chat&$variant")"
    if [[ "$res" == 'data-layout="ok"' ]]; then echo "  ✓ selection glows $size $variant"
    else echo "  ✗ selection glows $size $variant: $res"; fail=1; fi
  done
done
# Profile menu dialogs: "Manage profiles" and "Add profile" are opaque, not see-through, in every style, dark and light
# theme, desktop and phone.
for size in 1280,800 390,844; do
  for style in a b c cyber diesel matrix glass cathedral heraldic grimoire citadel winter; do
    for variant in "prof=manage&theme=dark" "prof=add&theme=light" "prof=manage&theme=light" "prof=add&theme=dark"; do
      res="$(layout_of "$size" "layout=1&page=chat&style=$style&$variant")"
      if [[ "$res" == 'data-layout="ok"' ]]; then echo "  ✓ profile dialog $size $style $variant"
      else echo "  ✗ profile dialog $size $style $variant: $res"; fail=1; fi
    done
  done
done
# Flow "Channel text": the whole history as plain text in a dialog that fits the screen; an agent in tmux and a channel
# without tmux (text from the app's terminal); desktop and narrow window, light and dark theme.
for size in 1280,800 900,700; do
  for variant in "chanText=1&theme=light" "chanText=1&theme=dark&style=cyber" "chanText=xterm&theme=dark" "chanText=1&style=winter&theme=light"; do
    res="$(layout_of "$size" "layout=1&page=flow&$variant")"
    if [[ "$res" == 'data-layout="ok"' ]]; then echo "  ✓ channel text $size $variant"
    else echo "  ✗ channel text $size $variant: $res"; fail=1; fi
  done
done
# Pasted table: sent with tabs it is rendered as a table within the feed; pasted from the clipboard it becomes a
# markdown table in the input; phone and desktop, light and dark theme, several styles.
for size in 1280,800 390,844; do
  for variant in "theme=light" "theme=dark" "style=cyber&theme=dark" "style=winter&theme=light" "style=grimoire&theme=dark"; do
    res="$(layout_of "$size" "layout=1&page=chat&paste=table&$variant")"
    if [[ "$res" == 'data-layout="ok"' ]]; then echo "  ✓ pasted table $size $variant"
    else echo "  ✗ pasted table $size $variant: $res"; fail=1; fi
  done
done
# Profile menu: items are fully visible and a glass page panel does not cover the menu; desktop, in every style, narrow
# and wide bar, with and without effects.
for style in a b c cyber diesel matrix glass cathedral heraldic grimoire citadel winter; do
  for variant in "theme=dark" "theme=light&nav=wide" "theme=light&effects=0" "theme=dark&mood=dusk"; do
    res="$(layout_of "1280,800" "layout=1&page=chat&style=$style&prof=menu&$variant")"
    if [[ "$res" == 'data-layout="ok"' ]]; then echo "  ✓ profile menu $style $variant"
    else echo "  ✗ profile menu $style $variant: $res"; fail=1; fi
  done
done
for variant in "mood=frost&theme=light" "mood=frost&theme=dark" "mood=dusk&theme=light" "mood=dusk&theme=dark"; do
  res="$(layout_of "1280,800" "layout=1&page=chat&style=winter&prof=manage&$variant")"
  if [[ "$res" == 'data-layout="ok"' ]]; then echo "  ✓ profile dialog winter $variant"
  else echo "  ✗ profile dialog winter $variant: $res"; fail=1; fi
done
# Profile photo crop dialog: frame, slider and buttons inside the dialog, dialog inside the screen; desktop and phone,
# right-to-left, both themes.
for size in 1280,800 390,844; do
  for variant in "theme=light" "theme=dark&style=winter" "theme=light&style=winter&mood=frost" "theme=dark&style=glass" "theme=light&style=cathedral" \
    "theme=dark&style=heraldic" "theme=light&style=grimoire" "theme=dark&style=citadel" "theme=light&style=cyber" "lang=ar&theme=dark&style=matrix" "lang=de&theme=light&style=diesel"; do
    res="$(layout_of "$size" "layout=1&page=settings&tab=2&avatarCrop=1&$variant")"
    if [[ "$res" == 'data-layout="ok"' ]]; then echo "  ✓ photo crop $size $variant"
    else echo "  ✗ photo crop $size $variant: $res"; fail=1; fi
  done
done
# A long error in a notification wraps and stays within the screen; on a phone it is at the top, not over the dialog and
# section buttons. The photo crop dialog is open and "Save" fails.
for size in 1280,800 390,844 360,640; do
  for variant in "theme=light" "theme=dark&style=winter" "theme=light&style=winter&mood=frost" "theme=dark&style=cyber" "theme=light&style=citadel" "lang=ar&theme=dark&style=grimoire"; do
    res="$(layout_of "$size" "layout=1&page=settings&tab=2&avatarCrop=1&toast=long&$variant")"
    if [[ "$res" == 'data-layout="ok"' ]]; then echo "  ✓ notification $size $variant"
    else echo "  ✗ notification $size $variant: $res"; fail=1; fi
  done
done
# UI languages: Arabic right-to-left (rtl document, section bar on the right, terminal and code left-to-right; also in
# Grimoire and Ice Citadel; a task title with a timer is truncated at the end) and long labels (German, French,
# Portuguese…) on narrow windows and phones. Nothing overflows.
for size in 1280,800 1000,700 390,844; do
  for variant in "lang=ar&page=chat&theme=light" "lang=ar&page=chat&theme=dark&style=cyber" "lang=ar&page=planner&view=week" \
    "lang=ar&page=notes&note=n6&theme=dark" "lang=ar&page=flow&chan=5&theme=light" "lang=ar&page=settings&nav=wide&style=glass" \
    "lang=ar&page=stats&clock=18:05&statsPeriod=day&theme=dark" "lang=ar&page=report&style=heraldic&theme=dark" "lang=ar&page=processes&style=cathedral&theme=light" \
    "lang=ar&page=settings&tab=4&hub=1&syncOpen=1&theme=light" \
    "lang=ar&page=settings&tab=7&theme=light" "lang=de&page=settings&tab=7&theme=dark" \
    "lang=de&page=chat&theme=light" "lang=de&page=flow&chan=5&style=diesel&theme=dark" "lang=de&page=planner&view=week" \
    "lang=de&page=settings&tab=4&hub=1&syncOpen=1&theme=dark" "lang=de&page=stats&clock=18:05&statsPeriod=day" "lang=fr&page=settings&tab=10&upd=1" \
    "lang=fr&page=chat&nav=wide&style=heraldic&theme=light" "lang=pt-BR&page=flow&chan=5&style=glass&theme=light" "lang=es&page=report" \
    "lang=id&page=settings&nav=wide" "lang=hi&page=stats&clock=18:05&statsPeriod=day&theme=dark" "lang=bn&page=chat&theme=dark" \
    "lang=ja&page=planner&view=month" "lang=zh-CN&page=notes&note=n6" \
    "lang=ar&page=chat&style=grimoire&theme=dark" "lang=ar&page=chat&style=grimoire&theme=light" "lang=ar&page=flow&chan=5&style=grimoire&theme=dark" \
    "lang=ar&page=settings&nav=wide&style=grimoire&theme=light" "lang=ar&page=stats&clock=18:05&statsPeriod=day&style=grimoire&theme=dark" \
    "lang=ar&page=chat&style=citadel&theme=dark" "lang=ar&page=chat&style=citadel&theme=light" "lang=ar&page=flow&chan=5&style=citadel&theme=light" \
    "lang=ar&page=settings&nav=wide&style=citadel&theme=dark" "lang=ar&page=stats&clock=18:05&statsPeriod=day&style=citadel&theme=light" \
    "lang=de&page=settings&style=grimoire&theme=dark" "lang=de&page=chat&style=citadel&theme=light" \
    "lang=ar&page=chat&style=winter&theme=dark&mood=frost" "lang=ar&page=settings&nav=wide&style=winter&theme=light&mood=dusk" \
    "lang=ja&page=chat&style=winter&theme=light"; do
    # The first loop does not check the planner grid on phones either: the layout there has no event blocks.
    [[ "$size" == 390,* && "$variant" == *page=planner* ]] && continue
    res="$(layout_of "$size" "layout=1&$variant")"
    if [[ "$res" == 'data-layout="ok"' ]]; then echo "  ✓ language $size $variant"
    else echo "  ✗ language $size $variant: $res"; fail=1; fi
  done
done
# Flow on a wide window in every language: the search label next to its shortcut and the label inside the token ring fit;
# processes with the control buttons, one of them cancelled; the direct connection switch with its status line.
for lang in uk en id de es fr pt-BR hi bn ar ja zh-CN; do
  for variant in "1920,1080 page=flow&style=winter&theme=dark" "1440,900 page=flow&style=cyber&theme=light" \
    "1920,1080 page=flow&nav=wide&style=heraldic&theme=light" "1280,800 page=processes&item=4&cancelled=1" \
    "390,844 page=processes&item=4&style=winter" "390,844 page=chat&cancelled=1" \
    "1280,800 page=settings&tab=4&direct=relay&theme=light" "390,844 page=settings&tab=4&direct=unsupported&theme=dark"; do
    size="${variant%% *}"; variant="lang=$lang&${variant#* }"
    res="$(layout_of "$size" "layout=1&$variant")"
    if [[ "$res" == 'data-layout="ok"' ]]; then echo "  ✓ labels $size $variant"
    else echo "  ✗ labels $size $variant: $res"; fail=1; fi
  done
done
# Section-switch speed in WebKitGTK (regression guard).
bash e2e/nav-budget.sh || fail=1
exit $fail
