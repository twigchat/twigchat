use std::sync::Arc;

use super::Chat;
use crate::workspace::notepad::Notepad;
use tauri::State;

#[tauri::command]
pub(crate) async fn get_notepad(chat: State<'_, Chat>) -> Result<Notepad, String> {
    let workspace = Arc::clone(&chat.rooms.workspace);
    let error = "Couldn't read the Notepad on this PC.";
    tauri::async_runtime::spawn_blocking(move || workspace.notepad())
        .await
        .map_err(|_| error)?
        .map_err(|_| error.into())
}

#[tauri::command]
pub(crate) async fn edit_notepad(
    chat: State<'_, Chat>,
    command: String,
    text: Option<String>,
) -> Result<Notepad, String> {
    let workspace = Arc::clone(&chat.rooms.workspace);
    tauri::async_runtime::spawn_blocking(move || workspace.edit_notepad(command, text))
        .await
        .map_err(|_| "Couldn't save the Notepad on this PC.")?
        .map_err(|error| error.to_string())
}
