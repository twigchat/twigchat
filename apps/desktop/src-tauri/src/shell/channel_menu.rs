use tauri::{Manager, Runtime, Window};

const PREFIX: &str = "channel-menu-";

#[cfg(all(test, windows))]
mod tests;

#[tauri::command]
pub(crate) async fn set_channel_menu<R: Runtime>(
    window: Window<R>,
    session: String,
    open: bool,
) -> Result<bool, String> {
    if session.len() != 36 || !session.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-') {
        return Err("Invalid menu session".into());
    }
    let label = format!("{PREFIX}{session}");
    if !open {
        if let Some(menu) = window.get_webview_window(&label) {
            menu.destroy().map_err(|e| e.to_string())?;
        }
        return Ok(true);
    }
    #[cfg(windows)]
    {
        use tauri::{WebviewUrl, WebviewWindowBuilder};
        use windows_sys::Win32::{
            Foundation::TRUE,
            Graphics::Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute},
        };
        let open = || -> tauri::Result<()> {
            let menu = WebviewWindowBuilder::new(
                &window,
                label,
                WebviewUrl::App(format!("index.html#channel-menu={session}").into()),
            )
            .title("Twigchat channel menu")
            .owner_raw(window.hwnd()?)
            .visible(false)
            .focused(false)
            .skip_taskbar(true)
            .decorations(false)
            .resizable(false)
            .shadow(false)
            .transparent(true)
            .use_https_scheme(true)
            .build()?;
            // Disable the compositor's window animation before the menu is first shown.
            let result = unsafe {
                DwmSetWindowAttribute(
                    menu.hwnd()?.0,
                    DWMWA_TRANSITIONS_FORCEDISABLED as u32,
                    std::ptr::from_ref(&TRUE).cast(),
                    std::mem::size_of_val(&TRUE) as u32,
                )
            };
            if result < 0 {
                eprintln!("Could not disable the channel menu window animation: {result:#x}");
            }
            menu.set_position(window.inner_position()?)?;
            menu.set_size(window.inner_size()?)?;
            let popup = menu.clone();
            menu.on_window_event(move |event| {
                use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
                if matches!(event, tauri::WindowEvent::Focused(false))
                    && popup.is_visible().unwrap_or(false)
                    && popup
                        .hwnd()
                        .is_ok_and(|hwnd| unsafe { GetForegroundWindow() } != hwnd.0)
                {
                    // Focus can pass to a sibling WebView2 without a DOM blur.
                    let _ = popup.eval("window.dispatchEvent(new Event('menu-deactivated'))");
                }
            });
            Ok(())
        };
        open().map_err(|e| e.to_string())?;
        Ok(true)
    }
    #[cfg(not(windows))]
    Ok(false)
}

#[tauri::command]
pub(crate) fn present_channel_menu<R: Runtime>(
    window: Window<R>,
    session: String,
    rects: Vec<[i32; 4]>,
) -> Result<(), String> {
    if !(1..=2).contains(&rects.len()) {
        return Err("Invalid menu surface".into());
    }
    #[cfg(windows)]
    {
        let Some(window) = window.get_webview_window(&format!("{PREFIX}{session}")) else {
            return Ok(());
        };
        use windows_sys::Win32::Graphics::Gdi::{
            CombineRgn, CreateRectRgn, DeleteObject, RGN_OR, SetWindowRgn,
        };
        let hwnd = window.hwnd().map_err(|e| e.to_string())?;
        // Windows owns the combined region after a successful SetWindowRgn.
        // Areas outside the menu and its hint pass input to the original HWND.
        unsafe {
            let region = CreateRectRgn(0, 0, 0, 0);
            if region.is_null() {
                return Err("Could not allocate menu region".into());
            }
            for [left, top, right, bottom] in rects {
                let part = CreateRectRgn(left, top, right, bottom);
                let ok = !part.is_null() && CombineRgn(region, region, part, RGN_OR) != 0;
                if !part.is_null() {
                    DeleteObject(part);
                }
                if !ok {
                    DeleteObject(region);
                    return Err("Could not shape menu region".into());
                }
            }
            if SetWindowRgn(hwnd.0, region, 1) == 0 {
                DeleteObject(region);
                return Err("Could not apply menu region".into());
            }
        }
        if !window.is_visible().map_err(|e| e.to_string())? {
            window.show().map_err(|e| e.to_string())?;
            window.set_focus().map_err(|e| e.to_string())?;
            // Tauri activates the HWND separately from the WebView2 controller.
            window.as_ref().set_focus().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
