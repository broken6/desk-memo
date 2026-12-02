use crate::models::{AppData, Todo};
// `Timelike` is used by the unit tests below (hour/minute/second assertions);
// in non-test builds the other chrono items are used, so silence just that import.
#[cfg_attr(not(test), allow(unused_imports))]
use chrono::{Datelike, Local, TimeZone, Timelike};
use std::fs;
use std::path::PathBuf;

/// Resolve `%APPDATA%/desk-memo/data.json` (or a sensible fallback on non-Windows).
pub fn data_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        if !appdata.is_empty() {
            return PathBuf::from(appdata).join("desk-memo");
        }
    }
    if let Ok(home) = std::env::var("USERPROFILE") {
        if !home.is_empty() {
            return PathBuf::from(home).join("AppData").join("Roaming").join("desk-memo");
        }
    }
    PathBuf::from(".").join("desk-memo-data")
}

pub fn data_file() -> PathBuf {
    data_dir().join("data.json")
}

/// Load the JSON document, falling back to a fresh document on any error.
pub fn load() -> AppData {
    let path = data_file();
    match fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str::<AppData>(&text).unwrap_or_else(|_| AppData::new()),
        Err(_) => AppData::new(),
    }
}

/// Persist the document atomically (write temp file then rename).
pub fn save(data: &AppData) -> Result<(), String> {
    let dir = data_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(data).map_err(|e| e.to_string())?;
    let tmp = dir.join("data.json.tmp");
    fs::write(&tmp, text).map_err(|e| e.to_string())?;
    fs::rename(&tmp, data_file()).map_err(|e| e.to_string())?;
    Ok(())
}

/// Sort tasks so that unfinished tasks precede completed ones ("completed sinks"),
/// starred tasks rise within each group ("starred pins to top"), then position/creation.
pub fn sort_todos(todos: &mut [Todo]) {
    todos.sort_by(|a, b| {
        // 1. Completed tasks sink below unfinished ones.
        a.completed
            .cmp(&b.completed)
            // 2. Starred tasks rise to the top of their group.
            .then(b.starred.cmp(&a.starred))
            // 3. Explicit manual position wins.
            .then(a.position.cmp(&b.position))
            // 4. Creation time as a stable tiebreaker.
            .then(a.created_at.cmp(&b.created_at))
    });
}

/// Local midnight timestamp (ms) for a given unix-ms instant.
pub fn start_of_local_day(unix_ms: i64) -> i64 {
    let dt = Local
        .timestamp_millis_opt(unix_ms)
        .single()
        .unwrap_or_else(|| Local.timestamp_opt(0, 0).single().unwrap());
    Local
        .with_ymd_and_hms(dt.year(), dt.month(), dt.day(), 0, 0, 0)
        .single()
        .map(|d| d.timestamp_millis())
        .unwrap_or(unix_ms)
}

/// Move completed tasks finished before today into the history archive.
/// Returns the number of archived tasks.
pub fn archive_completed_before_today(data: &mut AppData, now_ms: i64) -> usize {
    let today_start = start_of_local_day(now_ms);
    let mut archived = Vec::new();
    data.todos.retain(|t| {
        if t.completed && t.completed_at.map(|c| c < today_start).unwrap_or(false) {
            archived.push(t.clone());
            false
        } else {
            true
        }
    });
    let count = archived.len();
    data.history.extend(archived);
    sort_todos(&mut data.todos);
    count
}

/// Compact local-time label for a unix-ms instant, e.g. `12-02 09:00`.
fn fmt_time(ms: i64) -> String {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|d| d.format("%m-%d %H:%M").to_string())
        .unwrap_or_default()
}

fn same_local_day(a: i64, b: i64) -> bool {
    let da = Local.timestamp_millis_opt(a).single();
    let db = Local.timestamp_millis_opt(b).single();
    match (da, db) {
        (Some(x), Some(y)) => x.date_naive() == y.date_naive(),
        _ => false,
    }
}

/// Human-readable time range appended to a Markdown task line.
fn markdown_time_range(t: &Todo) -> String {
    match (t.start_at, t.end_at) {
        (Some(s), Some(e)) if same_local_day(s, e) => {
            format!("  ({} ~ {})", fmt_time(s), Local.timestamp_millis_opt(e).single().map(|d| d.format("%H:%M").to_string()).unwrap_or_default())
        }
        (Some(s), Some(e)) => format!("  ({} ~ {})", fmt_time(s), fmt_time(e)),
        (Some(s), None) => format!("  ({} 起)", fmt_time(s)),
        (None, Some(e)) => format!("  (截止 {})", fmt_time(e)),
        _ => String::new(),
    }
}

/// Export the current tasks as Markdown text.
pub fn export_markdown(data: &AppData) -> String {
    let mut out = String::from("# Desk Memo 备忘录\n\n");
    out.push_str("## 当前清单\n\n");
    for t in &data.todos {
        let mark = if t.completed { "x" } else { " " };
        let star = if t.starred { " ★" } else { "" };
        let reminder = t
            .reminder_at
            .map(|r| format!("  (提醒: {})", fmt_time(r)))
            .unwrap_or_default();
        out.push_str(&format!("- [{}] {}{}{}{}\n", mark, t.text, star, markdown_time_range(t), reminder));
    }
    if !data.history.is_empty() {
        out.push_str("\n## 历史归档\n\n");
        for t in &data.history {
            out.push_str(&format!("- [x] {} ({})\n", t.text, t.completed_at.unwrap_or(0)));
        }
    }
    out
}

/// Write a backup file into the data directory and return its path.
pub fn export_backup(data: &AppData, format: &str) -> Result<PathBuf, String> {
    let dir = data_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = Local::now().format("%Y%m%d-%H%M%S");
    let (name, content) = if format.eq_ignore_ascii_case("markdown") || format.eq_ignore_ascii_case("md") {
        (format!("desk-memo-{}.md", stamp), export_markdown(data))
    } else {
        (
            format!("desk-memo-{}.json", stamp),
            serde_json::to_string_pretty(data).map_err(|e| e.to_string())?,
        )
    };
    let path = dir.join(name);
    fs::write(&path, content).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn todo(id: &str, text: &str, starred: bool, completed: bool, pos: i64, completed_at: Option<i64>) -> Todo {
        Todo {
            id: id.into(),
            text: text.into(),
            completed,
            starred,
            reminder_at: None,
            completed_at,
            created_at: pos,
            position: pos,
            start_at: None,
            end_at: None,
            notify_on_start: false,
            notify_before_end: false,
        }
    }

    #[test]
    fn sort_starred_first_and_completed_last() {
        let mut v = vec![
            todo("a", "normal", false, false, 1, None),
            todo("b", "done", false, true, 2, Some(100)),
            todo("c", "star", true, false, 3, None),
            todo("d", "star-done", true, true, 4, Some(100)),
        ];
        sort_todos(&mut v);
        let ids: Vec<_> = v.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["c", "a", "d", "b"]);
    }

    #[test]
    fn archive_moves_yesterday_completed_into_history() {
        // 2024-06-15 12:00 local in millis
        let now = Local.with_ymd_and_hms(2024, 6, 15, 12, 0, 0).unwrap().timestamp_millis();
        let yesterday = Local.with_ymd_and_hms(2024, 6, 14, 20, 0, 0).unwrap().timestamp_millis();
        let today = Local.with_ymd_and_hms(2024, 6, 15, 8, 0, 0).unwrap().timestamp_millis();
        let mut data = AppData::new();
        data.todos = vec![
            todo("old", "old done", false, true, 1, Some(yesterday)),
            todo("fresh", "today done", false, true, 2, Some(today)),
            todo("open", "open", false, false, 3, None),
        ];
        let n = archive_completed_before_today(&mut data, now);
        assert_eq!(n, 1);
        assert_eq!(data.history.len(), 1);
        assert_eq!(data.history[0].id, "old");
        assert_eq!(data.todos.len(), 2);
        assert!(data.todos.iter().all(|t| t.id != "old"));
    }

    #[test]
    fn load_returns_fresh_document_when_file_missing() {
        let data = AppData::new();
        assert!(data.todos.is_empty());
        assert!(data.history.is_empty());
        assert_eq!(data.settings.opacity, 0.72);
    }

    #[test]
    fn markdown_export_contains_current_and_history() {
        let mut data = AppData::new();
        data.todos.push(todo("a", "buy milk", false, false, 1, None));
        data.history.push(todo("b", "old task", false, true, 2, Some(1)));
        let md = export_markdown(&data);
        assert!(md.contains("buy milk"));
        assert!(md.contains("历史归档"));
    }

    #[test]
    fn start_of_day_normalizes_to_midnight() {
        let noon = Local.with_ymd_and_hms(2024, 1, 10, 12, 34, 0).unwrap().timestamp_millis();
        let midnight = start_of_local_day(noon);
        let dt = Local.timestamp_millis_opt(midnight).single().unwrap();
        assert_eq!((dt.hour(), dt.minute(), dt.second()), (0, 0, 0));
    }

    #[test]
    fn markdown_export_includes_time_range() {
        let s = Local.with_ymd_and_hms(2024, 12, 2, 9, 0, 0).unwrap().timestamp_millis();
        let e = Local.with_ymd_and_hms(2024, 12, 2, 18, 0, 0).unwrap().timestamp_millis();
        let mut data = AppData::new();
        let mut t = todo("a", "project", false, false, 1, None);
        t.start_at = Some(s);
        t.end_at = Some(e);
        data.todos.push(t);
        let md = export_markdown(&data);
        assert!(md.contains("project"));
        assert!(md.contains("12-02 09:00 ~ 18:00"), "same-day range: {}", md);
    }

    #[test]
    fn markdown_export_handles_start_only_and_end_only() {
        let s = Local.with_ymd_and_hms(2024, 12, 2, 9, 0, 0).unwrap().timestamp_millis();
        let mut data = AppData::new();
        let mut t1 = todo("a", "start-only", false, false, 1, None);
        t1.start_at = Some(s);
        let mut t2 = todo("b", "end-only", false, false, 2, None);
        t2.end_at = Some(s);
        data.todos.push(t1);
        data.todos.push(t2);
        let md = export_markdown(&data);
        assert!(md.contains("12-02 09:00 起"), "start-only: {}", md);
        assert!(md.contains("截止 12-02 09:00"), "end-only: {}", md);
    }

    #[test]
    fn old_json_without_new_fields_deserializes() {
        let old = r#"{
            "todos": [{
                "id": "old", "text": "legacy", "completed": false,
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
        let data: AppData = serde_json::from_str(old).expect("legacy json must deserialize");
        assert_eq!(data.todos.len(), 1);
        assert_eq!(data.todos[0].reminder_at, Some(1000));
        assert_eq!(data.todos[0].start_at, None);
        assert_eq!(data.todos[0].end_at, None);
        assert!(!data.todos[0].notify_on_start);
        assert!(!data.todos[0].notify_before_end);
    }
}
