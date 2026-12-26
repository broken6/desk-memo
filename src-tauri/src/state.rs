//! Serialize document mutations and publish only successfully persisted revisions.

use crate::{models::AppData, storage};
use std::sync::Mutex;

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub revision: u64,
    pub data: AppData,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveResult {
    pub applied: bool,
    pub snapshot: Snapshot,
}

pub struct AppState {
    current: Mutex<Snapshot>,
    persist: fn(&AppData) -> Result<(), String>,
}

impl AppState {
    pub fn new(data: AppData) -> Self {
        Self {
            current: Mutex::new(Snapshot { revision: 0, data }),
            persist: storage::save,
        }
    }

    pub fn snapshot(&self) -> Result<Snapshot, String> {
        Ok(self.current.lock().map_err(|e| e.to_string())?.clone())
    }

    fn commit(&self, current: &mut Snapshot, next: AppData) -> Result<(), String> {
        if next != current.data {
            (self.persist)(&next)?;
            current.data = next;
            current.revision += 1;
        }
        Ok(())
    }

    /// Native writers only alter the fields they own, under the same lock as IPC.
    pub fn update<T>(&self, edit: impl FnOnce(&mut AppData) -> T) -> Result<T, String> {
        let mut current = self.current.lock().map_err(|e| e.to_string())?;
        let mut next = current.data.clone();
        let result = edit(&mut next);
        self.commit(&mut current, next)?;
        Ok(result)
    }

    /// Reject stale webview copies so the front end can replay its pending edit.
    pub fn compare_and_save(&self, revision: u64, data: AppData) -> Result<SaveResult, String> {
        let mut current = self.current.lock().map_err(|e| e.to_string())?;
        let applied = current.revision == revision;
        if applied {
            self.commit(&mut current, data)?;
        }
        Ok(SaveResult { applied, snapshot: current.clone() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory_state(data: AppData) -> AppState {
        AppState { persist: |_| Ok(()), ..AppState::new(data) }
    }

    #[test]
    fn stale_editor_cannot_overwrite_archival_or_geometry() {
        let now = chrono::Utc::now().timestamp_millis();
        let mut data = AppData::default();
        let done = crate::models::Todo {
            id: "done".into(), text: "Yesterday".into(), completed: true,
            starred: false, reminder_at: None, completed_at: Some(now - 172_800_000),
            created_at: 1, position: 0, start_at: None, end_at: None,
            notify_on_start: false, notify_before_end: false,
        };
        let next = crate::models::Todo {
            id: "next".into(), completed: false, completed_at: None, ..done.clone()
        };
        data.todos.push(done);
        for archive_first in [false, true] {
            let state = memory_state(data.clone());
            let archive = |state: &AppState| {
                state.update(|data| storage::archive_completed_before_today(data, now)).unwrap();
                state.update(|data| data.settings.window_width = 480).unwrap();
            };
            let before = state.snapshot().unwrap();
            let mut edited = before.data;
            edited.todos.push(next.clone());
            if archive_first { archive(&state); }
            let saved = state.compare_and_save(before.revision, edited).unwrap();
            if archive_first {
                assert!(!saved.applied);
                let mut rebased = saved.snapshot.data;
                rebased.todos.push(next.clone());
                assert!(state.compare_and_save(saved.snapshot.revision, rebased).unwrap().applied);
            } else {
                assert!(saved.applied);
                archive(&state);
            }
            let final_data = state.snapshot().unwrap().data;
            assert_eq!(final_data.todos, vec![next.clone()]);
            assert_eq!(final_data.history.len(), 1);
            assert_eq!(final_data.history[0].id, "done");
            assert_eq!(final_data.settings.window_width, 480);
        }
    }

    #[test]
    fn failed_persistence_does_not_publish_a_revision() {
        let state = AppState { persist: |_| Err("disk unavailable".into()), ..AppState::new(AppData::default()) };
        let before = state.snapshot().unwrap();
        assert!(state.update(|data| data.settings.locked = !data.settings.locked).is_err());
        let mut edited = before.data.clone();
        edited.settings.window_width += 1;
        assert!(state.compare_and_save(before.revision, edited).is_err());
        let after = state.snapshot().unwrap();
        assert_eq!(after.revision, before.revision);
        assert_eq!(after.data, before.data);
    }
}
