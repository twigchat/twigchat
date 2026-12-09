use std::sync::Arc;

use tauri::State;

use super::Chat;
use crate::workspace::filters::ChatFilters;

#[tauri::command]
pub(crate) async fn get_chat_filters(chat: State<'_, Chat>) -> Result<ChatFilters, String> {
    let workspace = Arc::clone(&chat.rooms.workspace);
    let error = "Couldn't read chat filters on this PC.";
    tauri::async_runtime::spawn_blocking(move || workspace.chat_filters())
        .await
        .map_err(|_| error)?
        .map_err(|_| error.into())
}

#[tauri::command]
pub(crate) async fn save_chat_filters(
    chat: State<'_, Chat>,
    filters: ChatFilters,
) -> Result<(), String> {
    let workspace = Arc::clone(&chat.rooms.workspace);
    let error = "Couldn't save chat filters on this PC.";
    tauri::async_runtime::spawn_blocking(move || workspace.save_chat_filters(&filters))
        .await
        .map_err(|_| error)?
        .map_err(|_| error.into())
}
