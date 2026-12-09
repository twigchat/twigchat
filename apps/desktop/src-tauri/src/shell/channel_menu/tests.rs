use super::*;
use tauri::{
    WebviewUrl, WebviewWindowBuilder,
    test::{mock_context, noop_assets},
};
use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject, GetWindowRgn, PtInRegion};

#[test]
#[ignore = "opens an isolated Windows menu to check its hit region"]
fn only_the_menu_and_its_visible_hint_cover_the_player() {
    let mut context = mock_context(noop_assets());
    context.config_mut().identifier = "dev.twigchat.menu-test".into();
    let app = tauri::Builder::default()
        .any_thread()
        .build(context)
        .unwrap();
    let handle = app.handle().clone();
    let worker = std::thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let main = WebviewWindowBuilder::new(
                &handle,
                "main",
                WebviewUrl::External("about:blank".parse().unwrap()),
            )
            .skip_taskbar(true)
            .build()
            .unwrap();
            let owner = handle.get_window("main").unwrap();
            let id = "ebe671cb-93f8-41eb-a6b8-cef112a8a019".to_string();
            let set = |open| {
                tauri::async_runtime::block_on(set_channel_menu(owner.clone(), id.clone(), open))
                    .unwrap()
            };
            set(true);
            let popup = handle.get_webview_window(&format!("{PREFIX}{id}")).unwrap();
            assert!(!popup.is_visible().unwrap());
            assert_eq!(
                popup.inner_position().unwrap(),
                owner.inner_position().unwrap()
            );
            let menu = [12, 100, 220, 380];
            let hint = [100, 380, 250, 430];
            for rects in [vec![menu], vec![menu, hint], vec![menu]] {
                let has_hint = rects.len() == 2;
                present_channel_menu(owner.clone(), id.clone(), rects).unwrap();
                assert!(popup.is_visible().unwrap());
                unsafe {
                    let region = CreateRectRgn(0, 0, 0, 0);
                    assert!(!region.is_null());
                    let valid = GetWindowRgn(popup.hwnd().unwrap().0, region);
                    let inside = PtInRegion(region, 35, 115) != 0;
                    let outside = PtInRegion(region, 400, 115) != 0;
                    let inside_hint = PtInRegion(region, 130, 400) != 0;
                    DeleteObject(region);
                    assert_ne!(valid, 0);
                    assert!(inside && !outside);
                    assert_eq!(inside_hint, has_hint);
                }
            }
            set(false);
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
