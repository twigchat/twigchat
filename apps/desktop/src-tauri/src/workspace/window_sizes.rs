use std::io;

use serde::{Deserialize, Serialize};
use tauri::{LogicalPosition, LogicalSize, PhysicalPosition};

use super::Workspace;

const FILE: &str = "window-sizes.json";

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct WindowPlacement {
    pub(crate) monitor: Option<String>,
    pub(crate) origin: PhysicalPosition<i32>,
    pub(crate) offset: LogicalPosition<f64>,
}

#[derive(Default, Clone, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct WindowSizes {
    pub(crate) placement: Option<WindowPlacement>,
    pub(crate) chat: Option<LogicalSize<f64>>,
    pub(crate) maximized: bool,
}

impl Workspace {
    pub(crate) fn window_sizes(&self) -> io::Result<WindowSizes> {
        self.read_settings(FILE)
    }

    pub(crate) fn save_window_sizes(&self, sizes: &WindowSizes) -> io::Result<()> {
        self.save_settings(FILE, sizes)
    }
}
