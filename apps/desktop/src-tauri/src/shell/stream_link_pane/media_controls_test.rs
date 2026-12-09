use super::{BROWSER_ARGUMENTS, Platform, profile::BrowserProfiles};
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};
use tauri::{
    WebviewUrl,
    test::{mock_context, noop_assets},
    webview::WebviewBuilder,
};
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager;

const PLAYER: &str = r#"<audio id="player" src="/audio.wav" loop controls></audio><script>
const title = new URLSearchParams(location.search).get('title');
navigator.mediaSession.metadata = new MediaMetadata({title});
player.volume = 0.001;
window.control = action => {
  if (action === 'mute') player.muted = !player.muted;
  else player[action]();
};
onmessage = event => {
  if (event.source === parent && event.data.type === 'fixture-control') control(event.data.action);
};
player.play();
setInterval(() => {
  window.fixtureState = {ready: player.readyState >= 3, paused: player.paused, muted: player.muted};
  if (parent !== window) parent.postMessage(fixtureState, '*');
}, 20);
</script>"#;

const WRAPPER: &str = r#"<iframe sandbox="allow-scripts allow-same-origin allow-presentation"
allow="autoplay; fullscreen; encrypted-media; picture-in-picture"></iframe><script>
const frame = document.querySelector('iframe');
frame.src = new URLSearchParams(location.search).get('player');
onmessage = event => { if (event.source === frame.contentWindow) window.fixtureState = event.data; };
window.control = action => frame.contentWindow.postMessage({type: 'fixture-control', action}, '*');
</script>"#;

#[test]
#[ignore = "plays local fixtures in isolated WebView2 profiles and checks Windows media controls"]
fn media_commands_do_not_pause_playback() {
    let mut context = mock_context(noop_assets());
    context.config_mut().identifier = "dev.twigchat.media-controls-test".into();
    let app = tauri::Builder::default()
        .any_thread()
        .build(context)
        .unwrap();
    let handle = app.handle().clone();
    let worker = std::thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let directory = tempfile::tempdir().unwrap();
            let profiles = BrowserProfiles(directory.path().join("profiles"));
            let mut server = mockito::Server::new();
            let mut wrapper = mockito::Server::new();
            let _audio = server
                .mock("GET", "/audio.wav")
                .with_header("content-type", "audio/wav")
                .with_body(audio_fixture())
                .create();
            let _page = server
                .mock("GET", "/player")
                .match_query(mockito::Matcher::Any)
                .with_header("content-type", "text/html")
                .with_body(PLAYER)
                .create();
            let _wrapper = wrapper
                .mock("GET", "/embed")
                .match_query(mockito::Matcher::Any)
                .with_header("content-type", "text/html")
                .with_body(WRAPPER)
                .create();
            let window = tauri::window::WindowBuilder::new(&handle, "media-test")
                .visible(false)
                .focused(false)
                .build()
                .unwrap();
            let sessions = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
                .unwrap()
                .join()
                .unwrap();

            for platform in [Platform::Twitch, Platform::Kick] {
                for guest in [false, true] {
                    for embed in [false, true] {
                        let title = format!(
                            "Twigchat media key fixture {platform:?} guest={guest} embed={embed}"
                        );
                        let viewer = match platform {
                            Platform::Twitch => "fixture-viewer".to_owned(),
                            Platform::Kick => super::kick_profile("fixture-viewer"),
                        };
                        let mut player: url::Url =
                            format!("{}/player", server.url()).parse().unwrap();
                        player.query_pairs_mut().append_pair("title", &title);
                        let url = if embed {
                            let mut url: url::Url =
                                format!("{}/embed", wrapper.url()).parse().unwrap();
                            url.query_pairs_mut().append_pair("player", player.as_str());
                            url
                        } else {
                            player
                        };
                        let child = WebviewBuilder::new("stream-link", WebviewUrl::External(url))
                            .additional_browser_args(BROWSER_ARGUMENTS);
                        let child = profiles
                            .configure(child, (!guest).then_some(viewer.as_str()))
                            .unwrap();
                        let child = window
                            .add_child(
                                child,
                                tauri::LogicalPosition::new(0, 0),
                                tauri::LogicalSize::new(500, 400),
                            )
                            .unwrap();
                        wait_for(&child, "window.fixtureState?.ready && !fixtureState.paused");

                        let deadline = Instant::now() + Duration::from_secs(2);
                        loop {
                            let session =
                                sessions.GetSessions().unwrap().into_iter().find(|session| {
                                    session
                                        .TryGetMediaPropertiesAsync()
                                        .unwrap()
                                        .join()
                                        .unwrap()
                                        .Title()
                                        .unwrap()
                                        == title
                                });
                            if let Some(session) = session {
                                session.TryPauseAsync().unwrap().join().unwrap();
                                std::thread::sleep(Duration::from_millis(150));
                                assert_eq!(
                                    evaluate(&child, "!fixtureState.paused"),
                                    "true",
                                    "Windows media session paused {title}"
                                );
                                panic!("{title} registered for Windows media controls");
                            }
                            if Instant::now() >= deadline {
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(50));
                        }

                        // The policy must preserve autoplay and explicit player controls.
                        child.eval("control('mute')").unwrap();
                        wait_for(&child, "fixtureState.muted && !fixtureState.paused");
                        child.eval("control('mute'); control('pause')").unwrap();
                        wait_for(&child, "!fixtureState.muted && fixtureState.paused");
                        child.eval("control('play')").unwrap();
                        wait_for(&child, "!fixtureState.paused");
                        child.close().unwrap();
                        println!("Verified {title}");
                    }
                }
            }
        }));
        handle.exit(0);
        result
    });
    app.run_return(|_, _| {});
    if let Err(panic) = worker.join().unwrap() {
        std::panic::resume_unwind(panic);
    }
}

fn audio_fixture() -> Vec<u8> {
    // Chromium exposes long playback to Windows media controls, unlike short notification sounds.
    let samples = 8000 * 30u32;
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + samples * 2).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&8000u32.to_le_bytes());
    wav.extend_from_slice(&16000u32.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(samples * 2).to_le_bytes());
    for sample in 0..samples {
        let value = ((sample as f64 * 440. * std::f64::consts::TAU / 8000.).sin() * 2000.) as i16;
        wav.extend_from_slice(&value.to_le_bytes());
    }
    wav
}

fn evaluate(view: &tauri::Webview, script: &str) -> String {
    let (send, receive) = mpsc::channel();
    view.eval_with_callback(script, move |value| {
        let _ = send.send(value);
    })
    .unwrap();
    receive.recv_timeout(Duration::from_secs(3)).unwrap()
}

fn wait_for(view: &tauri::Webview, script: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while evaluate(view, script) != "true" {
        assert!(Instant::now() < deadline, "timed out waiting for {script}");
        std::thread::sleep(Duration::from_millis(20));
    }
}
