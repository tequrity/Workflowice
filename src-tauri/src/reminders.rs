//! Reminders: a background check every 5 seconds and custom popup windows stacked in the bottom-right corner of the
//! screen. On the phone, system notifications.

use std::time::Duration;

use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};
#[cfg(desktop)]
use tauri::{PhysicalPosition, WebviewUrl, WebviewWindowBuilder};

use crate::state::AppState;
use crate::store::{self, events, settings, tasks};

/// After how many hours of work to remind about a task, unless the user changed it.
pub const LONG_TASK_HOURS: f64 = 2.0;

/// `longTaskHours` from the settings → milliseconds; 0, `false` or anything below 15 min disables the reminder. Sounds
/// come from the profile settings (`notifySound`, `reminderSound`): with none chosen, the reminder window plays the
/// "theme sound" of the current style; an explicit choice is used as is.
pub fn sound_pref(
    prefs: &serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> serde_json::Value {
    prefs.get(key).cloned().unwrap_or(json!("theme"))
}

pub fn long_limit_ms(v: Option<&serde_json::Value>) -> i64 {
    let hours = match v {
        None => LONG_TASK_HOURS,
        Some(serde_json::Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(_) => 0.0,
    };
    let ms = (hours * 3_600_000.0) as i64;
    if ms >= 15 * 60_000 { ms } else { 0 }
}

#[cfg(desktop)]
const POPUP_W: f64 = 360.0;
#[cfg(desktop)]
const POPUP_H: f64 = 168.0;
#[cfg(desktop)]
const MARGIN: f64 = 16.0;
const PREFIX: &str = "reminder-";

pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        let mut n: u32 = 0;
        loop {
            std::thread::sleep(Duration::from_secs(5));
            // Once a minute, extend recurring events ahead of time.
            if n.is_multiple_of(12) {
                fill_series(&app);
                #[cfg(mobile)]
                phone::plan(&app);
            }
            n = n.wrapping_add(1);
            tick(&app);
            long_tasks(&app);
        }
    });
}

fn fill_series(app: &AppHandle) {
    let state = app.state::<AppState>();
    if let Ok(added) = state.with(|s| store::series::fill(&s.conn, store::now_ms()))
        && added > 0
    {
        let _ = app.emit("planner-changed", ());
    }
}

fn tick(app: &AppHandle) {
    let state = app.state::<AppState>();
    let due = state.with(|s| {
        let due = events::take_due(&s.conn, store::now_ms())?;
        let prefs = settings::all(&s.conn)?;
        Ok((due, prefs))
    });
    let Ok((due, prefs)) = due else { return };
    if due.is_empty() {
        return;
    }
    let _ = app.emit("planner-changed", ());
    for d in due {
        let label = format!("{PREFIX}{}", d.reminder_id);
        let payload = json!({
            "reminder": d,
            "day": store::day_of(d.start_at),
            // The end of a countdown is a "notification", a planner event is a "reminder" (separate sounds in the
            // settings). With none chosen, the reminder window plays the "theme sound" of the current style.
            "sound": if d.kind == "countdown" {
                sound_pref(&prefs, "notifySound")
            } else {
                sound_pref(&prefs, "reminderSound")
            },
            "volume": prefs.get("volume").cloned().unwrap_or(json!(0.7)),
            "lang": prefs.get("lang").cloned().unwrap_or(json!(crate::i18n::current().code())),
            "appearance": prefs.get("appearance").cloned().unwrap_or(json!({})),
        });
        #[cfg(mobile)]
        {
            // The app is open: show the detailed notification instead of the generic scheduled one.
            phone::unplan(app, d.reminder_id);
            phone_notify(app, &d.title, &store::hhmm(d.start_at));
        }
        if let Ok(mut m) = state.reminder_payloads.lock() {
            m.insert(label.clone(), payload);
        }
        open_popup(app, &label);
    }
}

/// Phone: no popup windows, so a system notification with the title and time.
#[cfg(mobile)]
fn phone_notify(app: &AppHandle, title: &str, body: &str) {
    use tauri_plugin_notification::NotificationExt;
    if let Err(e) = app.notification().builder().title(title).body(body).show() {
        log::warn!("notification not shown: {e}");
    }
}

/// Reminders while the app is closed: the reminders of the next 2 days are put into the Android schedule, and the
/// system shows them itself. The text is only the time, without the event title, because the Android schedule is stored
/// outside the encrypted database. The schedule is refreshed once a minute while the app runs, and only when something
/// changed.
#[cfg(mobile)]
mod phone {
    use std::sync::Mutex;

    use tauri::{AppHandle, Manager};
    use tauri_plugin_notification::{NotificationExt, Schedule};

    use super::{id_of, planned_text as text};
    use crate::state::AppState;
    use crate::store::{self, events, settings};

    const AHEAD_MS: i64 = 48 * 3600 * 1000;
    const MAX: usize = 40;
    static PLANNED: Mutex<Vec<(i32, i64)>> = Mutex::new(Vec::new());

    pub fn plan(app: &AppHandle) {
        let now = store::now_ms();
        let Ok((up, lang)) = app.state::<AppState>().with(|s| {
            let lang = settings::all(&s.conn)?
                .get("lang")
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_else(|| crate::i18n::current().code().into());
            Ok((events::upcoming(&s.conn, now, now + AHEAD_MS, MAX)?, lang))
        }) else {
            return; // profile locked: keep the existing schedule
        };
        let want: Vec<(i32, i64)> = up
            .iter()
            .map(|u| (id_of(u.reminder_id), u.fire_at))
            .collect();
        let Ok(mut planned) = PLANNED.lock() else {
            return;
        };
        if *planned == want {
            return;
        }
        let n = app.notification();
        let _ = n.cancel_all();
        for u in &up {
            let Ok(date) =
                time::OffsetDateTime::from_unix_timestamp_nanos(u.fire_at as i128 * 1_000_000)
            else {
                continue;
            };
            let body = text(&lang, u.countdown, &store::hhmm(u.start_at));
            let r = n
                .builder()
                .id(id_of(u.reminder_id))
                .title("Workflowice")
                .body(body)
                .schedule(Schedule::At {
                    date,
                    repeating: false,
                    allow_while_idle: true,
                })
                .show();
            if let Err(e) = r {
                log::warn!("reminder not scheduled: {e}");
            }
        }
        *planned = want;
    }

    /// A reminder shown by the open app is removed from the schedule, so it doesn't appear twice.
    pub fn unplan(app: &AppHandle, reminder_id: i64) {
        let id = id_of(reminder_id);
        let _ = app.notification().cancel(vec![id]);
        if let Ok(mut p) = PLANNED.lock() {
            p.retain(|(i, _)| *i != id);
        }
    }
}

/// Android notification number derived from the reminder number (positive i32 only).
#[cfg_attr(desktop, allow(dead_code))]
fn id_of(reminder_id: i64) -> i32 {
    (reminder_id.rem_euclid(i32::MAX as i64 - 1) + 1) as i32
}

/// Reminder text for the Android schedule: only the time, without the event title.
#[cfg_attr(desktop, allow(dead_code))]
fn planned_text(lang: &str, countdown: bool, hhmm: &str) -> String {
    use crate::i18n::{Lang, Msg, fmt, t};
    let l = Lang::parse(lang);
    if countdown {
        t(l, Msg::ReminderTimeUp).into()
    } else {
        fmt(l, Msg::ReminderAt, &[("time", hhmm)])
    }
}

/// "Task X has been running for N hours": for the user's tasks, not agents'.
fn long_tasks(app: &AppHandle) {
    let state = app.state::<AppState>();
    let found = state.with(|s| {
        let prefs = settings::all(&s.conn)?;
        let long = tasks::take_long(
            &s.conn,
            store::now_ms(),
            long_limit_ms(prefs.get("longTaskHours")),
        )?;
        Ok((long, prefs))
    });
    let Ok((long, prefs)) = found else { return };
    for l in long {
        let label = format!("{PREFIX}long-{}-{}", l.id, l.times);
        let payload = json!({
            "long": l,
            "day": l.day,
            "sound": sound_pref(&prefs, "reminderSound"),
            "volume": prefs.get("volume").cloned().unwrap_or(json!(0.7)),
            "lang": prefs.get("lang").cloned().unwrap_or(json!(crate::i18n::current().code())),
            "appearance": prefs.get("appearance").cloned().unwrap_or(json!({})),
        });
        #[cfg(mobile)]
        phone_notify(
            app,
            &l.title,
            &format!(
                "⏱ {}:{:02}",
                l.total_ms / 3_600_000,
                l.total_ms / 60_000 % 60
            ),
        );
        if let Ok(mut m) = state.reminder_payloads.lock() {
            m.insert(label.clone(), payload);
        }
        open_popup(app, &label);
    }
}

#[cfg(mobile)]
fn open_popup(_app: &AppHandle, _label: &str) {}

#[cfg(desktop)]
fn open_popup(app: &AppHandle, label: &str) {
    let url = WebviewUrl::App(format!("index.html#/reminder/{label}").into());
    let built = WebviewWindowBuilder::new(app, label, url)
        .title("Workflowice")
        .inner_size(POPUP_W, POPUP_H)
        .resizable(false)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .build();
    if built.is_ok() {
        restack(app);
        if let Some(w) = app.get_webview_window(label) {
            let _ = w.show();
        }
    }
}

#[cfg(mobile)]
pub fn restack(_app: &AppHandle) {}

/// Popup order in the stack: regular reminders by number (not as text, where "10" < "9"), then long-task ones.
#[cfg(any(desktop, test))]
fn popup_order(label: &str) -> (bool, Vec<u64>) {
    let rest = label.strip_prefix(PREFIX).unwrap_or(label);
    let nums = rest
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|p| p.parse().ok())
        .collect();
    (rest.starts_with("long-"), nums)
}

/// Arranges open popups as a stack from the bottom-right corner of the screen's work area.
#[cfg(desktop)]
pub fn restack(app: &AppHandle) {
    let mut popups: Vec<_> = app
        .webview_windows()
        .into_iter()
        .filter(|(l, _)| l.starts_with(PREFIX))
        .collect();
    popups.sort_by_key(|(l, _)| popup_order(l));
    let monitor = app
        .get_webview_window("main")
        .and_then(|w| w.current_monitor().ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());
    let Some(m) = monitor else { return };
    let scale = m.scale_factor();
    let area = m.work_area();
    let (w, h, margin) = (POPUP_W * scale, POPUP_H * scale, MARGIN * scale);
    for (i, (_, win)) in popups.iter().enumerate() {
        let x = area.position.x as f64 + area.size.width as f64 - w - margin;
        let y = area.position.y as f64 + area.size.height as f64 - (h + margin) * (i as f64 + 1.0);
        let _ = win.set_position(PhysicalPosition::new(x.max(0.0), y.max(0.0)));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn unset_sound_is_theme_sound_and_explicit_choice_stays() {
        use serde_json::json;
        let mut prefs = serde_json::Map::new();
        assert_eq!(super::sound_pref(&prefs, "reminderSound"), json!("theme"));
        prefs.insert("reminderSound".into(), json!("chime"));
        prefs.insert("notifySound".into(), json!("custom:abc"));
        assert_eq!(super::sound_pref(&prefs, "reminderSound"), json!("chime"));
        assert_eq!(
            super::sound_pref(&prefs, "notifySound"),
            json!("custom:abc")
        );
    }

    #[test]
    fn popups_stack_by_number_not_by_text() {
        let mut v = vec![
            "reminder-long-3-2",
            "reminder-10",
            "reminder-9",
            "reminder-long-3-10",
            "reminder-100",
        ];
        v.sort_by_key(|l| super::popup_order(l));
        assert_eq!(
            v,
            vec![
                "reminder-9",
                "reminder-10",
                "reminder-100",
                "reminder-long-3-2",
                "reminder-long-3-10"
            ]
        );
    }

    use super::*;

    #[test]
    fn planned_reminders_get_stable_positive_android_ids() {
        assert_eq!(id_of(1), id_of(1));
        assert_ne!(id_of(1), id_of(2));
        for r in [0, 1, -5, i64::MAX, i64::MIN, i32::MAX as i64] {
            assert!(id_of(r) > 0, "{r}");
        }
    }

    #[test]
    fn planned_reminder_text_has_the_time_but_never_the_event_title() {
        assert_eq!(
            planned_text("uk", false, "14:30"),
            "Нагадування на 14:30 — відкрийте Workflowice"
        );
        assert_eq!(
            planned_text("en", false, "14:30"),
            "Reminder for 14:30 — open Workflowice"
        );
        assert!(planned_text("uk", true, "14:30").starts_with("Час вийшов"));
        // New languages; an unknown language falls back to Ukrainian.
        assert_eq!(
            planned_text("fr", false, "14:30"),
            "Rappel pour 14:30 — ouvrez Workflowice"
        );
        assert_eq!(
            planned_text("ru", true, "14:30"),
            planned_text("en", true, "14:30")
        );
    }

    #[test]
    fn long_task_limit_has_default_and_can_be_turned_off() {
        assert_eq!(long_limit_ms(None), 2 * 3_600_000, "default — 2 hours");
        assert_eq!(long_limit_ms(Some(&json!(3))), 3 * 3_600_000);
        assert_eq!(long_limit_ms(Some(&json!(1.5))), 90 * 60_000);
        assert_eq!(long_limit_ms(Some(&json!(0))), 0, "0 — disabled");
        assert_eq!(long_limit_ms(Some(&json!(false))), 0);
        assert_eq!(
            long_limit_ms(Some(&json!(0.01))),
            0,
            "under 15 min — a settings mistake, don't spam"
        );
    }
}
