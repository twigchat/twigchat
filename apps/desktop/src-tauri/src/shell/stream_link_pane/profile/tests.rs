use super::*;
use tauri::{
    WebviewUrl, Window,
    test::{mock_context, noop_assets},
    webview::Cookie,
};

#[test]
#[ignore = "uses a hidden native window and the installed WebView2 runtime"]
fn website_cookies_follow_the_saved_viewer_and_are_erased_on_removal() {
    let directory = tempfile::tempdir().unwrap();
    let profiles = BrowserProfiles(directory.path().into());
    let mut context = mock_context(noop_assets());
    context.config_mut().identifier = "dev.twigchat.profile-test".into();
    let app = tauri::Builder::default()
        .any_thread()
        .build(context)
        .unwrap();
    let handle = app.handle().clone();
    let worker = std::thread::spawn(move || {
        // End the native event loop even if an assertion fails in this worker.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let window = tauri::window::WindowBuilder::new(&handle, "test")
                .visible(false)
                .build()
                .unwrap();
            let visit =
                |viewer, expected, write| visit(&window, &profiles, viewer, expected, write);
            visit(Some("42"), None, Some("one"));
            visit(Some("83"), None, Some("two"));
            let kick = super::super::kick_profile("42");
            visit(Some(&kick), None, Some("kick viewer"));
            visit(Some("42"), Some("one"), None);
            tauri::async_runtime::block_on(profiles.clear(&handle, &kick)).unwrap();
            visit(Some(&kick), None, None);
            visit(None, None, Some("guest"));
            visit(Some("42"), Some("one"), None);
            visit(None, None, None);
            tauri::async_runtime::block_on(profiles.clear(&handle, "42")).unwrap();
            visit(Some("42"), None, None);
            visit(Some("83"), Some("two"), None);
        }));
        handle.exit(0);
        result
    });
    app.run_return(|_, _| {});
    if let Err(panic) = worker.join().unwrap() {
        std::panic::resume_unwind(panic);
    }
}

fn visit(
    window: &Window,
    profiles: &BrowserProfiles,
    viewer: Option<&str>,
    expected: Option<&str>,
    write: Option<&str>,
) {
    let url = "about:blank".parse().unwrap();
    let child = WebviewBuilder::new("stream-link", WebviewUrl::External(url));
    let view = window
        .add_child(
            profiles.configure(child, viewer).unwrap(),
            tauri::LogicalPosition::new(0, 0),
            tauri::LogicalSize::new(200, 200),
        )
        .unwrap();
    let read = || {
        view.cookies_for_url("https://profile-test.invalid/".parse().unwrap())
            .unwrap()
            .into_iter()
            .find(|cookie| cookie.name() == "test-viewer")
            .map(|cookie| cookie.value().to_owned())
    };
    assert_eq!(read().as_deref(), expected);
    if let Some(value) = write {
        let cookie = Cookie::build(("test-viewer", value))
            .domain("profile-test.invalid")
            .path("/")
            .permanent()
            .build();
        view.set_cookie(cookie).unwrap();
        assert_eq!(read().as_deref(), Some(value));
    }
    view.close().unwrap();
}
