use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

use serde::{Deserialize, Serialize};
use tauri::{
    Manager, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window, WindowEvent,
    webview::PageLoadEvent,
};

const LABEL: &str = "sidebar-tooltip";

#[cfg(all(test, windows))]
mod tests;

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Tooltip {
    label: String,
    thumbnail: String,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

#[derive(Default)]
pub(crate) struct SidebarTooltip {
    current: Mutex<Option<Tooltip>>,
    ready: AtomicBool,
}

// A tooltip is a passive owned window. Tao's ordinary show() activates an
// already-created window on Windows, even when it was built unfocused.
#[cfg(windows)]
fn set_visible<R: Runtime>(popup: &WebviewWindow<R>, visible: bool) -> tauri::Result<()> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
        SetWindowPos,
    };
    let visibility = if visible {
        SWP_SHOWWINDOW
    } else {
        SWP_HIDEWINDOW
    };
    let ok = unsafe {
        SetWindowPos(
            popup.hwnd()?.0,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOMOVE | SWP_NOSIZE | visibility,
        )
    };
    if ok == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}

#[cfg(not(windows))]
fn set_visible<R: Runtime>(popup: &WebviewWindow<R>, visible: bool) -> tauri::Result<()> {
    if visible { popup.show() } else { popup.hide() }
}

fn display<R: Runtime>(owner: &Window<R>, popup: &WebviewWindow<R>) -> tauri::Result<()> {
    let state = owner.state::<SidebarTooltip>();
    let tip = state.current.lock().expect("sidebar tooltip").clone();
    let Some(tip) = tip else {
        return set_visible(popup, false);
    };
    if !state.ready.load(Ordering::Acquire) || owner.is_minimized()? {
        return Ok(());
    }

    let origin = owner.inner_position()?;
    let data = serde_json::to_string(&tip)?;
    popup.eval(format!(
        "window.dispatchEvent(new CustomEvent('sidebar-tooltip', {{ detail: {data} }}))"
    ))?;
    // Move before sizing. Windows can rescale a popup when it first crosses
    // monitors. The final physical dimensions belong to the anchor's display.
    popup.set_position(tauri::PhysicalPosition::new(
        origin.x + tip.x,
        origin.y + tip.y,
    ))?;
    popup.set_size(tauri::PhysicalSize::new(tip.width, tip.height))?;
    set_visible(popup, true)
}

#[tauri::command]
pub(crate) async fn set_sidebar_tooltip<R: Runtime>(
    window: Window<R>,
    tip: Option<Tooltip>,
) -> Result<(), String> {
    let update = || -> tauri::Result<()> {
        let requested = tip.is_some();
        *window
            .state::<SidebarTooltip>()
            .current
            .lock()
            .expect("sidebar tooltip") = tip;
        if let Some(popup) = window.get_webview_window(LABEL) {
            let owner = window.clone();
            return window.run_on_main_thread(move || {
                if let Err(error) = display(&owner, &popup) {
                    eprintln!("Could not update the sidebar tooltip: {error}");
                }
            });
        }
        if !requested {
            return Ok(());
        }

        let owner = window.clone();
        let builder = WebviewWindowBuilder::new(
            &window,
            LABEL,
            WebviewUrl::App("index.html#sidebar-tooltip".into()),
        )
        .visible(false)
        .title("Twigchat tooltip")
        .focused(false)
        .focusable(false)
        .skip_taskbar(true)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .inner_size(1., 1.)
        .use_https_scheme(true)
        .on_page_load(move |popup, page| {
            if matches!(page.event(), PageLoadEvent::Finished) {
                if let Err(error) = popup.set_ignore_cursor_events(true) {
                    eprintln!("Could not make the sidebar tooltip click-through: {error}");
                    return;
                }
                owner
                    .state::<SidebarTooltip>()
                    .ready
                    .store(true, Ordering::Release);
                if let Err(error) = display(&owner, &popup) {
                    eprintln!("Could not display the sidebar tooltip: {error}");
                }
            }
        });
        #[cfg(windows)]
        let builder = builder.owner_raw(window.hwnd()?).transparent(true);
        #[cfg(not(windows))]
        let builder = builder.parent(
            &window
                .get_webview_window("main")
                .expect("main webview window"),
        )?;
        let popup = builder.build()?;
        let owner = window.clone();
        window.on_window_event(move |event| match event {
            WindowEvent::Moved(_) if popup.is_visible().unwrap_or(false) => {
                let _ = display(&owner, &popup);
            }
            WindowEvent::Destroyed => {
                let _ = popup.destroy();
            }
            _ => {}
        });
        Ok(())
    };
    update().map_err(|error| error.to_string())
}
