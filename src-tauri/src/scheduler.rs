//! Background reminder checker: periodically scans tasks whose reminder time has
//! arrived, emits a Windows native notification, and marks them as fired.

use crate::models::AppData;
use chrono::{Datelike, TimeZone};
use serde::Serialize;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{
    plugin::{Builder, TauriPlugin},
    AppHandle, Emitter, Manager, Runtime,
};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderPayload {
    pub id: String,
    /// Notification body text (already prefixed with the reminder kind).
    pub text: String,
}

pub type FiredSet = Arc<Mutex<HashSet<String>>>;

const END_SOON_MS: i64 = 15 * 60 * 1000;

/// Composite dedup key so a single todo can fire several distinct reminders,
/// and editing a time produces a fresh key that can fire again.
fn fired_key(todo_id: &str, kind: &str, at_ms: i64) -> String {
    format!("{}:{}:{}", todo_id, kind, at_ms)
}

/// Tracks the local day last seen by the periodic ticker so completed tasks are
/// archived automatically when the app stays open across local midnight.
pub struct LastDay(pub Mutex<i32>);

fn local_day_number(now_ms: i64) -> i32 {
    let dt = chrono::Local
        .timestamp_millis_opt(now_ms)
        .single()
        .map(|d| d.date_naive())
        .unwrap_or_default();
    dt.num_days_from_ce()
}

/// Check for due reminders. `fired` guards against duplicate notifications via
/// composite keys (`{id}:{kind}:{timestamp}`), so one todo can notify at start,
/// 15-min-before-end, AND via a legacy `reminder_at`, and re-arming after a time
/// edit works. Only unfinished tasks are considered.
pub fn due_reminders(data: &AppData, now_ms: i64, fired: &FiredSet) -> Vec<ReminderPayload> {
    let mut seen = match fired.lock() {
        Ok(g) => g,
        Err(_) => return Vec::new(),
    };
    let mut due = Vec::new();
    for t in data.todos.iter().chain(data.history.iter()) {
        if t.completed {
            continue;
        }
        // 1. New "notify at start" reminder.
        if t.notify_on_start {
            if let Some(start) = t.start_at {
                if start <= now_ms {
                    let key = fired_key(&t.id, "start", start);
                    if seen.insert(key) {
                        due.push(ReminderPayload {
                            id: t.id.clone(),
                            text: format!("任务开始：{}", t.text),
                        });
                    }
                }
            }
        }
        // 2. New "15 minutes before end" reminder (only within the last 15 min).
        if t.notify_before_end {
            if let Some(end) = t.end_at {
                if end - END_SOON_MS <= now_ms && now_ms <= end {
                    let key = fired_key(&t.id, "end15", end);
                    if seen.insert(key) {
                        due.push(ReminderPayload {
                            id: t.id.clone(),
                            text: format!("即将到期（15分钟内）：{}", t.text),
                        });
                    }
                }
            }
        }
        // 3. Legacy single reminder_at (backwards compatible).
        if let Some(at) = t.reminder_at {
            if at <= now_ms {
                let key = fired_key(&t.id, "legacy", at);
                if seen.insert(key) {
                    due.push(ReminderPayload {
                        id: t.id.clone(),
                        text: t.text.clone(),
                    });
                }
            }
        }
    }
    due
}

/// Tauri plugin that runs a background ticker on the main thread.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("scheduler")
        .setup(|app, _| {
            let handle = app.app_handle().clone();
            let fired: FiredSet = Arc::new(Mutex::new(HashSet::new()));
            let last_day = LastDay(Mutex::new(local_day_number(chrono::Utc::now().timestamp_millis())));
            app.manage(fired);
            app.manage(last_day);
            tauri::async_runtime::spawn(async move {
                let mut interval = tokio_time_interval();
                loop {
                    interval.tick().await;
                    check_once(&handle);
                }
            });
            Ok(())
        })
        .build()
}

#[cfg(test)]
mod scheduler_tests {
    use super::*;
    use crate::models::Todo;

    fn task(id: &str, at: Option<i64>, completed: bool) -> Todo {
        Todo {
            id: id.into(),
            text: format!("task {}", id),
            completed,
            starred: false,
            reminder_at: at,
            completed_at: None,
            created_at: 0,
            position: 0,
            start_at: None,
            end_at: None,
            notify_on_start: false,
            notify_before_end: false,
        }
    }

    #[test]
    fn fires_due_incomplete_legacy_reminder_once() {
        let mut data = AppData::new();
        data.todos.push(task("a", Some(1000), false));
        let fired: FiredSet = Arc::new(Mutex::new(HashSet::new()));
        let first = due_reminders(&data, 2000, &fired);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].text, "task a");
        let second = due_reminders(&data, 3000, &fired);
        assert!(second.is_empty());
    }

    #[test]
    fn skips_completed_and_future_reminders() {
        let mut data = AppData::new();
        data.todos.push(task("done", Some(500), true));
        data.todos.push(task("future", Some(9999), false));
        let fired: FiredSet = Arc::new(Mutex::new(HashSet::new()));
        assert!(due_reminders(&data, 2000, &fired).is_empty());
    }

    #[test]
    fn start_reminder_fires_and_message_is_prefixed() {
        let mut t = task("s", None, false);
        t.start_at = Some(1000);
        t.notify_on_start = true;
        let mut data = AppData::new();
        data.todos.push(t);
        let fired: FiredSet = Arc::new(Mutex::new(HashSet::new()));
        let due = due_reminders(&data, 1500, &fired);
        assert_eq!(due.len(), 1);
        assert!(due[0].text.contains("任务开始"));
        // Fires only once.
        assert!(due_reminders(&data, 2500, &fired).is_empty());
    }

    #[test]
    fn end15_reminder_only_within_last_15_minutes() {
        let end = 100_000;
        let mut t = task("e", None, false);
        t.end_at = Some(end);
        t.notify_before_end = true;
        let mut data = AppData::new();
        data.todos.push(t);
        let fired: FiredSet = Arc::new(Mutex::new(HashSet::new()));
        // Too early (more than 15 min before end): no fire.
        assert!(due_reminders(&data, end - END_SOON_MS - 1, &fired).is_empty());
        // Inside the 15-minute window: fires once with the right prefix.
        let due = due_reminders(&data, end - 1000, &fired);
        assert_eq!(due.len(), 1);
        assert!(due[0].text.contains("即将到期"));
        assert!(due_reminders(&data, end - 500, &fired).is_empty());
        // After the end time: no fire.
        let fired2: FiredSet = Arc::new(Mutex::new(HashSet::new()));
        assert!(due_reminders(&data, end + 1, &fired2).is_empty());
    }

    #[test]
    fn one_todo_can_fire_start_end15_and_legacy_independently() {
        let mut t = task("multi", Some(500), false);
        t.start_at = Some(1000);
        t.end_at = Some(100_000);
        t.notify_on_start = true;
        t.notify_before_end = true;
        let mut data = AppData::new();
        data.todos.push(t);
        let fired: FiredSet = Arc::new(Mutex::new(HashSet::new()));
        // At now = 100_000 - 1000 all three conditions hold.
        let due = due_reminders(&data, 100_000 - 1000, &fired);
        assert_eq!(due.len(), 3, "start, end15 and legacy should all fire");
        // A second tick fires nothing (composite keys already recorded).
        assert!(due_reminders(&data, 100_000 - 500, &fired).is_empty());
    }

    #[test]
    fn editing_a_time_re_arms_the_reminder() {
        let mut t = task("edit", None, false);
        t.start_at = Some(1000);
        t.notify_on_start = true;
        let mut data = AppData::new();
        data.todos.push(t);
        let fired: FiredSet = Arc::new(Mutex::new(HashSet::new()));
        assert_eq!(due_reminders(&data, 1500, &fired).len(), 1);
        // User edits the start time -> new composite key -> fires again.
        data.todos[0].start_at = Some(2000);
        assert_eq!(due_reminders(&data, 2500, &fired).len(), 1);
    }

    #[test]
    fn old_json_without_new_fields_deserializes() {
        // Simulates a legacy `data.json` that has none of the new fields.
        let old = r#"{
            "todos": [{
                "id": "old", "text": "legacy task", "completed": false,
                "starred": false, "reminderAt": 1000, "completedAt": null,
                "createdAt": 1, "position": 0
            }],
            "history": [],
            "settings": {
                "opacity": 0.72, "locked": false, "desktopEmbedded": true,
                "autostart": false, "windowX": null, "windowY": null,
                "windowWidth": 340, "windowHeight": 460
            }
        }"#;
        let data: AppData = serde_json::from_str(old).expect("old json must deserialize");
        assert_eq!(data.todos.len(), 1);
        let t = &data.todos[0];
        assert_eq!(t.reminder_at, Some(1000));
        assert_eq!(t.start_at, None);
        assert_eq!(t.end_at, None);
        assert!(!t.notify_on_start);
        assert!(!t.notify_before_end);
    }
}

// Small helpers kept out of the tests module for production use.
fn tokio_time_interval() -> tokio::time::Interval {
    let start = tokio::time::Instant::now() + Duration::from_secs(5);
    let mut interval = tokio::time::interval_at(start, Duration::from_secs(30));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    interval
}

fn check_once<R: Runtime>(app: &AppHandle<R>) {
    let now = chrono::Utc::now().timestamp_millis();
    let today = local_day_number(now);
    let fired: FiredSet = match app.try_state::<FiredSet>() {
        Some(s) => (*s).clone(),
        None => return,
    };

    // AppState is the single source of truth: read from memory, never from disk.
    let state = match app.try_state::<crate::commands::AppState>() {
        Some(s) => s,
        None => return,
    };

    // Cross-day rollover: archive yesterday's completed tasks while running.
    if let Some(last_day) = app.try_state::<LastDay>() {
        let changed = match last_day.0.lock() {
            Ok(mut guard) => {
                let changed = *guard != today;
                *guard = today;
                changed
            }
            Err(_) => false,
        };
        if changed {
            // Lock AppState once, archive in-memory, persist, then release before any emit.
            let archived = match state.0.lock() {
                Ok(mut guard) => {
                    let n = crate::storage::archive_completed_before_today(&mut guard, now);
                    if n > 0 {
                        let _ = crate::storage::save(&guard);
                    }
                    n
                }
                Err(_) => 0,
            };
            if archived > 0 {
                let _ = app.emit("memo://archive-updated", ());
            }
        }
    }

    // Take a snapshot of due reminders under a short lock, then release before notifying.
    let due = match state.0.lock() {
        Ok(guard) => due_reminders(&guard, now, &fired),
        Err(_) => Vec::new(),
    };
    for reminder in due {
        use tauri_plugin_notification::NotificationExt;
        let _ = app
            .notification()
            .builder()
            .title("Desk Memo 提醒")
            .body(&reminder.text)
            .show();
        let _ = app.emit("memo://reminder-fired", &reminder);
    }
}
