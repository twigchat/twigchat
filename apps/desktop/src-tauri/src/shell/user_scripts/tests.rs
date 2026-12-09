use super::*;
use std::{sync::mpsc, time::Duration};
use tauri::{
    WebviewUrl,
    test::{mock_context, noop_assets},
};

#[test]
#[ignore = "opens a hidden WebView2 with loopback fixture pages"]
fn userscripts_run_before_page_code_in_matching_documents() {
    let mut context = mock_context(noop_assets());
    context.config_mut().identifier = "dev.twigchat.user-scripts-test".into();
    let app = tauri::Builder::default()
        .any_thread()
        .build(context)
        .unwrap();
    let handle = app.handle().clone();
    let worker = std::thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let directory = tempfile::tempdir().unwrap();
            let mut server = mockito::Server::new();
            let port = server
                .host_with_port()
                .split_once(':')
                .unwrap()
                .1
                .to_owned();
            let fixture = format!(
                r#"<script nonce="fixture">
                window.results = [window.early || 'missing'];
                onmessage = e => results.push(e.data);
                </script><iframe sandbox="allow-scripts allow-same-origin allow-presentation" src="http://player.twitch.test:{port}/frame"></iframe>
                <iframe src="http://outside.test:{port}/frame"></iframe>"#
            );
            let _page = server
                .mock("GET", "/pane")
                .with_header("content-type", "text/html")
                .with_header("content-security-policy", "script-src 'nonce-fixture'")
                .with_body(fixture)
                .create();
            let _frame = server.mock("GET", "/frame")
                .with_header("content-type", "text/html")
                .with_header("content-security-policy", "script-src 'nonce-fixture'")
                .with_body(r#"<script nonce="fixture">parent.postMessage(location.hostname + ':' + (window.early || 'missing'), '*')</script>"#)
                .create();
            let url: url::Url = format!("http://www.twitch.test:{port}/pane")
                .parse()
                .unwrap();
            let script = UserScript { name: "Timing".into(), enabled: true, source:
                "// ==UserScript==\n// @match *://*.twitch.test/*\n// @grant none\n// @run-at document-start\n// @inject-into page\n// ==/UserScript==\nwindow.early = 'ready'".into() };
            let child = WebviewBuilder::new("stream-link", WebviewUrl::External(url.clone()))
                .on_navigation(move |next| next == &url)
                .data_directory(directory.path().join("browser"))
                .additional_browser_args(r#"--no-proxy-server --host-resolver-rules="MAP *.twitch.test 127.0.0.1, MAP outside.test 127.0.0.1""#);
            let window = tauri::window::WindowBuilder::new(&handle, "test")
                .visible(false)
                .build()
                .unwrap();
            let child = window
                .add_child(
                    configure(child, &[script]).unwrap(),
                    tauri::LogicalPosition::new(0, 0),
                    tauri::LogicalSize::new(500, 400),
                )
                .unwrap();
            let deadline = std::time::Instant::now() + Duration::from_secs(12);
            loop {
                let (send, receive) = mpsc::channel();
                child
                    .eval_with_callback("window.results?.slice().sort() ?? []", move |value| {
                        let _ = send.send(value);
                    })
                    .unwrap();
                let value = receive.recv_timeout(Duration::from_secs(3)).unwrap();
                let actual = serde_json::from_str::<Vec<String>>(&value).unwrap_or_default();
                if actual.len() == 3 {
                    assert_eq!(
                        actual,
                        ["outside.test:missing", "player.twitch.test:ready", "ready"]
                    );
                    break;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "timed out with {value}"
                );
                std::thread::sleep(Duration::from_millis(50));
            }
            child.close().unwrap();
        }));
        handle.exit(0);
        result
    });
    app.run_return(|_, _| {});
    if let Err(panic) = worker.join().unwrap() {
        std::panic::resume_unwind(panic);
    }
}
