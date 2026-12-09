use super::*;
use std::time::{Duration, Instant};
use tauri::test::{mock_context, noop_assets};
use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

#[test]
#[ignore = "shows an isolated Windows tooltip to check foreground ownership"]
fn showing_and_updating_the_sidebar_tooltip_preserves_focus() {
    let mut context = mock_context(noop_assets());
    context.config_mut().identifier = "dev.twigchat.tooltip-test".into();
    let app = tauri::Builder::default()
        .any_thread()
        .manage(SidebarTooltip::default())
        .build(context)
        .unwrap();
    let handle = app.handle().clone();
    let worker = std::thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let directory = tempfile::tempdir().unwrap();
            let main = WebviewWindowBuilder::new(
                &handle,
                "main",
                WebviewUrl::External("about:blank".parse().unwrap()),
            )
            .data_directory(directory.path().join("browser"))
            .skip_taskbar(true)
            .build()
            .unwrap();
            let owner = handle.get_window("main").unwrap();
            let tip = Tooltip {
                label: "Channel".into(),
                thumbnail: String::new(),
                x: 65,
                y: 120,
                width: 240,
                height: 160,
            };
            let set = |tip| {
                tauri::async_runtime::block_on(set_sidebar_tooltip(owner.clone(), tip)).unwrap()
            };
            main.set_focus().unwrap();
            let foreground = main.hwnd().unwrap().0;
            wait_for(|| unsafe { GetForegroundWindow() == foreground });
            for _ in 0..3 {
                set(Some(tip.clone()));
                let popup = handle.get_webview_window(LABEL).unwrap();
                wait_for(|| popup.is_visible().unwrap());
                assert_eq!(
                    unsafe { GetForegroundWindow() },
                    foreground,
                    "showing a tooltip changed foreground windows"
                );
                set(Some(Tooltip {
                    width: 200,
                    ..tip.clone()
                }));
                wait_for(|| popup.inner_size().unwrap().width == 200);
                assert_eq!(
                    unsafe { GetForegroundWindow() },
                    foreground,
                    "updating a tooltip changed foreground windows"
                );
                set(None);
                wait_for(|| !popup.is_visible().unwrap());
                assert_eq!(
                    unsafe { GetForegroundWindow() },
                    foreground,
                    "hiding a tooltip changed foreground windows"
                );
            }
            main.close().unwrap();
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
    let deadline = Instant::now() + Duration::from_secs(8);
    while !ready() {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for native tooltip"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}
