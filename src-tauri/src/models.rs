use serde::{Deserialize, Serialize};

/// A single task on the memo list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Todo {
    pub id: String,
    pub text: String,
    pub completed: bool,
    pub starred: bool,
    /// Unix timestamp in milliseconds. Legacy single reminder time (kept for
    /// backwards compatibility with old `data.json` files).
    pub reminder_at: Option<i64>,
    /// Unix timestamp in milliseconds, set when the task is completed.
    pub completed_at: Option<i64>,
    pub created_at: i64,
    /// Manually maintained ordering key; lower means higher priority.
    pub position: i64,
    /// Optional time-range start (year/month/day hour:minute). `#[serde(default)]`
    /// keeps old `data.json` files without these fields deserializing cleanly.
    #[serde(default)]
    pub start_at: Option<i64>,
    /// Optional time-range end.
    #[serde(default)]
    pub end_at: Option<i64>,
    /// Notify (Windows native notification) when the start time arrives.
    #[serde(default)]
    pub notify_on_start: bool,
    /// Notify 15 minutes before the end time.
    #[serde(default)]
    pub notify_before_end: bool,
}

/// User preferences persisted alongside the tasks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// Background opacity in the range 0.15 - 1.0.
    pub opacity: f64,
    pub locked: bool,
    pub desktop_embedded: bool,
    pub autostart: bool,
    pub window_x: Option<i32>,
    pub window_y: Option<i32>,
    pub window_width: u32,
    pub window_height: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            opacity: 0.72,
            locked: false,
            desktop_embedded: true,
            autostart: false,
            window_x: None,
            window_y: None,
            window_width: 340,
            window_height: 460,
        }
    }
}

/// The single JSON document stored on disk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AppData {
    pub todos: Vec<Todo>,
    pub history: Vec<Todo>,
    #[serde(default)]
    pub settings: Settings,
}

impl AppData {
    pub fn new() -> Self {
        Self {
            todos: Vec::new(),
            history: Vec::new(),
            settings: Settings::default(),
        }
    }
}
