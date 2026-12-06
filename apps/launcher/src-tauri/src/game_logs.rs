//! Game console kept on the Rust side.
//!
//! While the launcher is minimized its WebView is suspended and no `launch-log` events are sent, so the
//! console lives here and the UI fetches it again when the window comes back (`get_logs`). Every line
//! has a per-instance sequence number that never goes back, so the UI can drop events it already got
//! in that copy.

use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use uuid::Uuid;

/// Same cap as the console in the UI.
pub const MAX_LINES: usize = 3000;

#[derive(Default)]
struct Buffer {
    lines: VecDeque<String>,
    /// Sequence number the next line will get.
    next: u64,
}

#[derive(Default)]
pub struct GameLogs(Mutex<HashMap<Uuid, Buffer>>);

#[derive(Debug, Serialize, PartialEq)]
pub struct LogSnapshot {
    pub lines: Vec<String>,
    /// Lines with a lower sequence number are included in `lines`.
    pub next: u64,
}

impl GameLogs {
    /// Stores a line and returns its sequence number.
    pub fn push(&self, id: Uuid, line: String) -> u64 {
        let mut all = self.0.lock().unwrap();
        let buffer = all.entry(id).or_default();
        if buffer.lines.len() == MAX_LINES {
            buffer.lines.pop_front();
        }
        buffer.lines.push_back(line);
        buffer.next += 1;
        buffer.next - 1
    }

    /// Empties the console of an instance (a new launch); sequence numbers keep counting.
    pub fn clear(&self, id: Uuid) {
        if let Some(buffer) = self.0.lock().unwrap().get_mut(&id) {
            buffer.lines = VecDeque::new();
        }
    }

    pub fn snapshot(&self, id: Uuid) -> LogSnapshot {
        let all = self.0.lock().unwrap();
        match all.get(&id) {
            Some(buffer) => LogSnapshot {
                lines: buffer.lines.iter().cloned().collect(),
                next: buffer.next,
            },
            None => LogSnapshot {
                lines: Vec::new(),
                next: 0,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_last_lines_and_counts_on() {
        let logs = GameLogs::default();
        let id = Uuid::new_v4();
        for i in 0..MAX_LINES + 5 {
            assert_eq!(logs.push(id, i.to_string()), i as u64);
        }
        let snapshot = logs.snapshot(id);
        assert_eq!(snapshot.lines.len(), MAX_LINES);
        assert_eq!(snapshot.lines[0], "5");
        assert_eq!(snapshot.next, (MAX_LINES + 5) as u64);

        logs.clear(id);
        assert!(logs.snapshot(id).lines.is_empty());
        assert_eq!(logs.push(id, "again".into()), (MAX_LINES + 5) as u64);
    }

    #[test]
    fn unknown_instance_is_empty() {
        assert_eq!(
            GameLogs::default().snapshot(Uuid::new_v4()),
            LogSnapshot { lines: vec![], next: 0 }
        );
    }
}
