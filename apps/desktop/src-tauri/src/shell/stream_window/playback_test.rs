use super::*;
use std::time::{Duration, Instant};
use tauri::{
    WebviewUrl, WebviewWindowBuilder,
    test::{mock_context, noop_assets},
};

#[test]
#[ignore = "minimizes and restores an isolated window using the installed WebView2 runtime"]
fn minimizing_preserves_the_player_viewport() {
    let mut context = mock_context(noop_assets());
    context.config_mut().identifier = "dev.twigchat.playback-test".into();
    let app = tauri::Builder::default()
        .any_thread()
        .build(context)
        .unwrap();
    let handle = app.handle().clone();
    let worker = std::thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let directory = tempfile::tempdir().unwrap();
            let window = WebviewWindowBuilder::new(
                &handle,
                "main",
                WebviewUrl::External("about:blank".parse().unwrap()),
            )
            .visible(false)
            .decorations(false)
            .inner_size(500., 1000.)
            .focused(false)
            .skip_taskbar(true)
            .data_directory(directory.path().join("browser"))
            .build()
            .unwrap();
            let workspace = Arc::new(Workspace::new(directory.path().into()));
            let view = handle.get_webview("main").unwrap();
            let current = window.current_monitor().unwrap().unwrap();
            let target = window
                .available_monitors()
                .unwrap()
                .into_iter()
                .find(|m| m.position() != current.position())
                .unwrap_or(current);
            workspace
                .save_window_sizes(&WindowSizes {
                    chat: Some(LogicalSize::new(453., 907.)),
                    placement: Some(WindowPlacement {
                        monitor: target.name().cloned(),
                        origin: *target.position(),
                        offset: tauri::LogicalPosition::new(60., 50.),
                    }),
                    maximized: false,
                })
                .unwrap();
            // Run setup on the event-loop thread just as the real app does.
            let host = handle.get_window("main").unwrap();
            let (done, installed) = std::sync::mpsc::channel();
            window
                .run_on_main_thread(move || done.send(install(&host, workspace)).unwrap())
                .unwrap();
            installed.recv().unwrap().unwrap();
            wait_for(|| view.size().unwrap() == window.inner_size().unwrap());
            let size = PhysicalSize::new(800, 600);
            window.set_size(size).unwrap();
            wait_for(|| view.size().unwrap() == size);

            window.minimize().unwrap();
            wait_for(|| window.is_minimized().unwrap());
            assert_eq!(view.size().unwrap(), size);
            window.unminimize().unwrap();
            wait_for(|| !window.is_minimized().unwrap());
            assert_eq!(view.size().unwrap(), size);
            window.close().unwrap();
        }));
        handle.exit(0);
        result
    });
    app.run_return(|_, _| {});
    if let Err(panic) = worker.join().unwrap() {
        std::panic::resume_unwind(panic);
    }
}

fn wait_for(ready: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !ready() {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for window geometry"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}
