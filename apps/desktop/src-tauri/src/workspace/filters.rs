use std::io;

use serde::{Deserialize, Serialize};

use super::Workspace;

const FILE: &str = "chat-filters.json";

#[derive(Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct ChatFilters {
    terms: Vec<String>,
    users: Vec<String>,
    weeb_filter: bool,
}

impl Workspace {
    pub(crate) fn chat_filters(&self) -> io::Result<ChatFilters> {
        self.read_settings(FILE)
    }

    pub(crate) fn save_chat_filters(&self, filters: &ChatFilters) -> io::Result<()> {
        self.save_settings(FILE, filters)
    }
}
