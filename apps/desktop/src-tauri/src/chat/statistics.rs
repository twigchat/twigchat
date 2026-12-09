use std::sync::Arc;

use chrono::Local;
use tauri::State;

use super::Chat;
use crate::workspace::{EmoteUsage, FocusedChannel, Workspace, statistics::ChatStatistics};

#[tauri::command]
pub(crate) fn set_chat_focused(chat: State<'_, Chat>, channel: Option<FocusedChannel>) {
    let workspace = &chat.rooms.workspace;
    if workspace.set_chat_focused(channel) {
        let workspace = Arc::clone(workspace);
        tauri::async_runtime::spawn_blocking(move || workspace.save_focused_chat_time());
    }
}

impl Chat {
    pub(crate) fn finish_chat_time(&self) {
        let workspace = &self.rooms.workspace;
        if workspace.set_chat_focused(None) {
            let _ = workspace.save_focused_chat_time();
        }
    }
}

#[tauri::command]
pub(crate) async fn get_chat_statistics(chat: State<'_, Chat>) -> Result<ChatStatistics, String> {
    let workspace = Arc::clone(&chat.rooms.workspace);
    let error = "Couldn't read statistics on this PC.";
    tauri::async_runtime::spawn_blocking(move || {
        workspace.chat_statistics(Local::now().date_naive())
    })
    .await
    .map_err(|_| error)?
    .map_err(|_| error.into())
}

pub(crate) async fn record_confirmed_send(
    workspace: Arc<Workspace>,
    names: Vec<String>,
) -> EmoteUsage {
    let day = Local::now().date_naive();
    tauri::async_runtime::spawn_blocking(move || {
        // Twitch has accepted the send. A local write failure cannot change that receipt.
        let _ = workspace.record_message_sent(day);
        if names.is_empty() {
            return EmoteUsage::new();
        }
        workspace.record_emotes(names).unwrap_or_default()
    })
    .await
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_damaged_day_counter_preserves_the_emote_totals_on_the_receipt() {
        let directory = tempfile::tempdir().unwrap();
        let workspace = Arc::new(Workspace::new(directory.path().into()));
        let path = directory.path().join("messages-by-day.json");
        std::fs::write(&path, b"{").unwrap();

        let counts = record_confirmed_send(workspace, vec!["Keepo".into()]).await;
        assert_eq!(counts["Keepo"], 1);
        assert_eq!(std::fs::read(path).unwrap(), b"{");
    }
}
