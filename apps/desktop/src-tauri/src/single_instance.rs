use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Builder, Manager, Runtime};

#[derive(Default)]
struct RestoreRequested(AtomicBool);

pub(super) fn install<R: Runtime>(builder: Builder<R>) -> Builder<R> {
    builder
        .manage(RestoreRequested::default())
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            app.state::<RestoreRequested>()
                .0
                .store(true, Ordering::Relaxed);
            restore_if_requested(app);
        }))
}

pub(super) fn restore_if_requested<R: Runtime>(app: &AppHandle<R>) {
    // A second launch can arrive while WebView2 is starting. Setup consumes the request once main exists.
    let Some(window) = app.get_window("main") else {
        return;
    };
    if !app
        .state::<RestoreRequested>()
        .0
        .swap(false, Ordering::Relaxed)
    {
        return;
    }
    if window.is_minimized().unwrap_or(false) {
        let _ = window.unminimize();
    }
    let _ = window.show();
    let _ = window.set_focus();
}
