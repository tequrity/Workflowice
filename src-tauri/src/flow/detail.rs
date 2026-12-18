//! The description of an agent's work stored in its task. The phone reads it too (statistics of synced tasks), so it is
//! kept apart from the accounting, which is desktop only.

use serde::{Deserialize, Serialize};

/// What was done: your prompts to the agent for the day and commits. Stored in the task; the report renders the text
/// in its own language.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Detail {
    pub requests: Vec<String>,
    #[serde(default)]
    pub more: usize,
    #[serde(default)]
    pub commits: u32,
}

/// Commit count in the stored agent task description; a corrupted or old description gives 0.
pub fn commits_in(detail: &str) -> u32 {
    serde_json::from_str::<Detail>(detail).map_or(0, |d| d.commits)
}
