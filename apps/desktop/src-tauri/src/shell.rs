pub(crate) mod channel_menu;
pub(crate) mod sidebar_tooltip;
pub(crate) mod stream_link_pane;
#[cfg(windows)]
mod stream_notifications;
pub(crate) mod stream_window;
pub(crate) mod user_scripts;

#[cfg(windows)]
pub(crate) fn disable_browser_menu<R: tauri::Runtime>(
    view: &tauri::Webview<R>,
) -> tauri::Result<()> {
    view.with_webview(|platform| {
        // The controller is accessed on its owning thread for the lifetime of this webview.
        let result = unsafe {
            platform
                .controller()
                .CoreWebView2()
                .and_then(|view| view.Settings())
                .and_then(|settings| settings.SetAreDefaultContextMenusEnabled(false))
        };
        if let Err(error) = result {
            eprintln!("Could not disable the WebView2 context menu: {error}");
        }
    })
}

#[tauri::command]
pub(crate) async fn open_chat_link(url: String) -> Result<(), &'static str> {
    let url = url::Url::parse(&url).map_err(|_| "Invalid chat link.")?;
    if !matches!(url.scheme(), "https" | "http")
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("Invalid chat link.");
    }
    tauri::async_runtime::spawn_blocking(move || open::that(url.as_str()))
        .await
        .map_err(|_| "Could not open the browser.")?
        .map_err(|_| "Could not open the browser.")
}

#[tauri::command]
pub(crate) async fn notify_go_live<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    platform: Option<crate::workspace::Platform>,
    channel_name: String,
    stream_title: String,
) -> Result<(), &'static str> {
    let body = if stream_title.is_empty() {
        match platform.unwrap_or_default() {
            crate::workspace::Platform::Twitch => "Live on Twitch",
            crate::workspace::Platform::Kick => "Live on Kick",
        }
    } else {
        &stream_title
    };
    show_stream_notification(&app, &format!("{channel_name} is live"), body)
}

#[tauri::command]
pub(crate) async fn notify_category_change<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    channel_name: String,
    category_name: String,
) -> Result<(), &'static str> {
    show_stream_notification(
        &app,
        &format!("{channel_name} changed category"),
        &category_name,
    )
}

fn show_stream_notification<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    heading: &str,
    body: &str,
) -> Result<(), &'static str> {
    #[cfg(windows)]
    {
        use tauri::Manager;
        let icon = app
            .path()
            .resolve("icons/icon.png", tauri::path::BaseDirectory::Resource)
            .map_err(|_| "Couldn't locate the notification icon.")?;
        let icon = url::Url::from_file_path(icon).map_err(|_| "Invalid notification icon path.")?;
        stream_notifications::show(&app.config().identifier, heading, body, &icon)
            .map_err(|_| "Couldn't show the stream notification.")
    }
    #[cfg(not(windows))]
    Err("Stream notifications require Windows.")
}

#[tauri::command]
pub(crate) fn play_mention_sound() -> Result<(), &'static str> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
        // The embedded WAV stays in memory for the entire asynchronous playback.
        let ping = include_bytes!("shell/mention-ping.wav");
        if unsafe {
            PlaySoundW(
                ping.as_ptr().cast(),
                std::ptr::null_mut(),
                SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
            )
        } != 0
        {
            return Ok(());
        }
    }
    Err("Couldn't play the mention sound.")
}
