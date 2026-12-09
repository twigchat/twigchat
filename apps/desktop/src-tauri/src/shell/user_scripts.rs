use serde::Serialize;
use std::sync::Arc;
use tauri::{Runtime, State, webview::WebviewBuilder};

use crate::workspace::{
    Workspace,
    user_scripts::{Edit, Metadata, UserScript},
};

#[cfg(all(test, windows))]
mod tests;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ScriptEntry {
    name: String,
    enabled: bool,
    top_level_only: bool,
}

fn entries(scripts: Vec<UserScript>) -> Vec<ScriptEntry> {
    scripts
        .into_iter()
        .map(|script| ScriptEntry {
            top_level_only: Metadata::parse(&script.source)
                .is_ok_and(|rules| rules.top_level_only()),
            name: script.name,
            enabled: script.enabled,
        })
        .collect()
}

#[tauri::command]
pub(crate) async fn get_user_scripts(
    workspace: State<'_, Arc<Workspace>>,
) -> Result<Vec<ScriptEntry>, String> {
    let workspace = Arc::clone(&workspace);
    tauri::async_runtime::spawn_blocking(move || workspace.user_scripts().map(entries))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn edit_user_scripts(
    workspace: State<'_, Arc<Workspace>>,
    edit: Edit,
) -> Result<Vec<ScriptEntry>, String> {
    let workspace = Arc::clone(&workspace);
    tauri::async_runtime::spawn_blocking(move || workspace.edit_user_scripts(edit).map(entries))
        .await
        .map_err(|e| e.to_string())?
}

pub(super) fn configure<R: Runtime>(
    mut child: WebviewBuilder<R>,
    scripts: &[UserScript],
) -> Result<WebviewBuilder<R>, String> {
    for script in scripts.iter().filter(|script| script.enabled) {
        let rules = Metadata::parse(&script.source)?;
        let arguments = serde_json::to_string(&(&rules, &script.name, &script.source))
            .map_err(|e| e.to_string())?;
        let runner = include_str!("user_scripts/run.js");
        child = child.initialization_script_for_all_frames(format!("({runner})(...{arguments})"));
    }
    Ok(child)
}
