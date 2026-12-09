use std::sync::{Arc, Mutex};

use tauri::{
    LogicalSize, Manager, PhysicalPosition, PhysicalRect, PhysicalSize, Runtime, State, Window,
    WindowEvent,
};

use crate::workspace::{
    Workspace,
    window_sizes::{WindowPlacement, WindowSizes},
};

type Bounds = PhysicalRect<i32, u32>;

#[cfg(all(test, windows))]
mod playback_test;

#[derive(Clone, Copy)]
struct StandaloneWindow {
    bounds: Bounds,
    work_area: Bounds,
    scale: f64,
}

#[derive(Default)]
struct Layout {
    sizes: WindowSizes,
    watching: bool,
    original: Option<StandaloneWindow>,
}

impl Layout {
    fn remember(&mut self, size: LogicalSize<f64>) {
        if !self.watching {
            self.sizes.chat = Some(size);
        }
    }
}

pub(crate) struct StreamWindow(Mutex<Layout>);

fn fit(mut wanted: Bounds, area: &Bounds, frame: PhysicalSize<u32>) -> Bounds {
    wanted.size.width = wanted
        .size
        .width
        .min(area.size.width.saturating_sub(frame.width));
    wanted.size.height = wanted
        .size
        .height
        .min(area.size.height.saturating_sub(frame.height));
    let right = area
        .size
        .width
        .saturating_sub(wanted.size.width + frame.width);
    let bottom = area
        .size
        .height
        .saturating_sub(wanted.size.height + frame.height);
    wanted.position.x = wanted
        .position
        .x
        .clamp(area.position.x, area.position.x + right as i32);
    wanted.position.y = wanted
        .position
        .y
        .clamp(area.position.y, area.position.y + bottom as i32);
    wanted
}

fn expand_left(mut chat: Bounds, work: &Bounds, title_height: u32) -> Bounds {
    let video_height = chat.size.height.saturating_sub(title_height);
    let video_width = (f64::from(video_height) * 16.0 / 9.0).round() as u32;
    let available = chat.position.x.saturating_sub(work.position.x).max(0) as u32;
    let added = video_width.min(available);
    chat.position.x -= added as i32;
    chat.size.width += added;
    chat
}

#[cfg(windows)]
fn apply_bounds<R: Runtime>(window: &Window<R>, target: Bounds) -> tauri::Result<()> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos};
    let inner = window.inner_size()?;
    let outer = window.outer_size()?;
    let width = target.size.width + outer.width.saturating_sub(inner.width);
    let height = target.size.height + outer.height.saturating_sub(inner.height);
    let handle = window.hwnd()?;
    // Moving a wide window before shrinking it can put it on a different DPI monitor
    // for one event. Apply the final physical origin and outer size in one operation.
    let moved = unsafe {
        SetWindowPos(
            handle.0,
            std::ptr::null_mut(),
            target.position.x,
            target.position.y,
            width as i32,
            height as i32,
            SWP_NOACTIVATE | SWP_NOZORDER,
        )
    };
    if moved == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}

#[cfg(not(windows))]
fn apply_bounds<R: Runtime>(window: &Window<R>, target: Bounds) -> tauri::Result<()> {
    let origin = window.outer_position()?;

    if target.position != origin {
        window.set_position(target.position)?;
    }
    if target.size != window.inner_size()? {
        window.set_size(target.size)?;
    }
    Ok(())
}

fn normal_size<R: Runtime>(window: &Window<R>) -> tauri::Result<Option<LogicalSize<f64>>> {
    if window.is_minimized()? || window.is_maximized()? || window.is_fullscreen()? {
        return Ok(None);
    }
    Ok(Some(
        window.inner_size()?.to_logical(window.scale_factor()?),
    ))
}

fn restore_chat<R: Runtime>(window: &Window<R>, sizes: &WindowSizes) -> tauri::Result<()> {
    let initial = sizes
        .chat
        .unwrap_or(window.inner_size()?.to_logical(window.scale_factor()?));
    let monitors = window.available_monitors()?;
    let placement = sizes.placement.as_ref();
    let saved_monitor = placement.and_then(|saved| {
        monitors
            .iter()
            .find(|m| saved.monitor.is_some() && m.name() == saved.monitor.as_ref())
            .or_else(|| monitors.iter().find(|m| m.position() == &saved.origin))
    });
    let current = window.current_monitor()?;
    if let Some(monitor) = saved_monitor.or(current.as_ref()) {
        let position = saved_monitor.and(placement).map(|saved| {
            let offset = saved.offset.to_physical::<i32>(monitor.scale_factor());
            let area = monitor.work_area();
            PhysicalPosition::new(area.position.x + offset.x, area.position.y + offset.y)
        });
        // Windows applies a DPI change when the new window leaves the launch monitor.
        // Let that move finish before measuring the frame and restoring the client size.
        if let Some(position) = position
            && current
                .as_ref()
                .is_some_and(|m| m.position() != monitor.position())
        {
            window.set_position(position)?;
        }
        let inner = window.inner_size()?;
        let outer = window.outer_size()?;
        let frame = PhysicalSize::new(
            outer.width.saturating_sub(inner.width),
            outer.height.saturating_sub(inner.height),
        );
        let wanted = Bounds {
            position: position.unwrap_or(window.outer_position()?),
            size: initial.to_physical(monitor.scale_factor()),
        };
        apply_bounds(window, fit(wanted, monitor.work_area(), frame))?;
    }
    Ok(())
}

pub(crate) fn install<R: Runtime>(
    window: &Window<R>,
    workspace: Arc<Workspace>,
) -> tauri::Result<()> {
    // In a multiwebview window Tauri also resizes the main child to the minimized icon's
    // client area. Twitch reacts to that layout change even while its document stays loaded.
    #[cfg(windows)]
    if let Some(view) = window.get_webview("main") {
        view.set_auto_resize(false)?;
        let host = window.clone();
        window.on_window_event(move |event| {
            if matches!(
                event,
                WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }
            ) && let Err(error) = fit_workspace(&host, &view)
            {
                eprintln!("Could not resize the workspace webview: {error}");
            }
        });
    }
    let mut sizes = workspace.window_sizes().unwrap_or_default();
    restore_chat(window, &sizes)?;
    let maximized = sizes.maximized;
    if let Some(placement) = current_placement(window) {
        sizes.placement = Some(placement);
    }
    window.manage(StreamWindow(Mutex::new(Layout {
        sizes,
        ..Layout::default()
    })));
    if maximized {
        window.maximize()?;
    }

    let main = window.clone();
    window.on_window_event(move |event| {
        let closing = matches!(event, WindowEvent::CloseRequested { .. });
        if !closing && !matches!(event, WindowEvent::Resized(_) | WindowEvent::Moved(_)) {
            return;
        }

        // Keep drag events in memory. Write once on close, even when closing during playback.
        let size = normal_size(&main).ok().flatten();
        let maximized = main.is_maximized().unwrap_or(false);
        let placement = if size.is_some() || (closing && maximized) {
            current_placement(&main)
        } else {
            None
        };
        let state = main.state::<StreamWindow>();
        let mut layout = state.0.lock().expect("window layout");
        if let Some(size) = size {
            layout.remember(size);
        }
        if !layout.watching
            && let Some(mut placement) = placement
        {
            if maximized && let Some(last) = &layout.sizes.placement {
                placement.offset = last.offset;
            }
            layout.sizes.placement = Some(placement);
        }
        if closing {
            if !layout.watching {
                layout.sizes.maximized = maximized;
            }
            if let Err(error) = workspace.save_window_sizes(&layout.sizes) {
                eprintln!("Could not save window dimensions: {error}");
            }
        }
    });
    window.show()?;
    // Restoring onto another DPI monitor during setup can finish before the
    // event loop delivers a resize. Fit the child to the actual restored client.
    #[cfg(windows)]
    if let Some(view) = window.get_webview("main") {
        fit_workspace(window, &view)?;
    }
    Ok(())
}

#[cfg(windows)]
fn fit_workspace<R: Runtime>(window: &Window<R>, view: &tauri::Webview<R>) -> tauri::Result<()> {
    if !window.is_minimized()? {
        let client = window.inner_size()?;
        if client.width > 0 && client.height > 0 {
            view.set_size(client)?;
        }
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn fit_stream_window<R: Runtime>(
    window: Window<R>,
    state: State<'_, StreamWindow>,
    open: bool,
    title_height: f64,
) -> Result<(), String> {
    if state.0.lock().expect("window layout").watching == open {
        return Ok(());
    }
    let update = || -> tauri::Result<()> {
        if open {
            let size = normal_size(&window)?;
            let maximized = window.is_maximized()?;
            let placement = current_placement(&window);
            let monitor = window.current_monitor()?;
            let chat = Bounds {
                position: window.outer_position()?,
                size: window.inner_size()?,
            };
            let scale = window.scale_factor()?;
            let mut layout = state.0.lock().expect("window layout");
            if let Some(size) = size {
                layout.remember(size);
                layout.sizes.placement = placement;
            }
            layout.sizes.maximized = maximized;
            layout.original = monitor.as_ref().map(|m| StandaloneWindow {
                bounds: chat,
                work_area: *m.work_area(),
                scale,
            });
            layout.watching = true;
            drop(layout);
            if size.is_some()
                && let Some(monitor) = monitor
            {
                let title = (title_height * scale).round() as u32;
                apply_bounds(&window, expand_left(chat, monitor.work_area(), title))?;
            }
        } else {
            let (saved, original) = {
                let layout = state.0.lock().expect("window layout");
                (layout.sizes.clone(), layout.original)
            };
            if saved.maximized {
                window.maximize()?;
            } else {
                if window.is_maximized()? {
                    window.unmaximize()?;
                }
                if let Some(original) = original
                    && window.available_monitors()?.iter().any(|m| {
                        m.work_area().position == original.work_area.position
                            && m.work_area().size == original.work_area.size
                            && m.scale_factor() == original.scale
                    })
                {
                    apply_bounds(&window, original.bounds)?;
                } else {
                    restore_chat(&window, &saved)?;
                }
            }
        }
        Ok(())
    };
    let result = update();
    state.0.lock().expect("window layout").watching = if result.is_ok() { open } else { !open };
    result.map_err(|error| error.to_string())
}

fn current_placement<R: Runtime>(window: &Window<R>) -> Option<WindowPlacement> {
    let monitor = window.current_monitor().ok()??;
    let pos = window.outer_position().ok()?;
    let area = monitor.work_area();
    Some(WindowPlacement {
        monitor: monitor.name().cloned(),
        origin: *monitor.position(),
        offset: PhysicalPosition::new(pos.x - area.position.x, pos.y - area.position.y)
            .to_logical(monitor.scale_factor()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_layouts_and_reopening_preserves_fractional_display_scaling() {
        let directory = tempfile::tempdir().unwrap();
        let workspace = Workspace::new(directory.path().into());
        let mut layout = Layout::default();
        let scale = 1.25;
        let chat = PhysicalSize::new(647u32, 1014);
        let player = PhysicalSize::new(1388u32, 839);
        layout.remember(chat.to_logical(scale));
        layout.watching = true;
        layout.remember(player.to_logical(scale));
        workspace.save_window_sizes(&layout.sizes).unwrap();
        let saved = workspace.window_sizes().unwrap();
        assert_eq!(saved.chat.unwrap().to_physical::<u32>(scale), chat);
        let original = Bounds {
            position: PhysicalPosition::new(-700, 37),
            size: chat,
        };
        let area = Bounds {
            position: PhysicalPosition::new(-3000, 0),
            size: PhysicalSize::new(3000, 1600),
        };
        let expanded = expand_left(original, &area, 40);
        assert_eq!(expanded.size, PhysicalSize::new(647 + 1732, 1014));
        assert_eq!(expanded.position, PhysicalPosition::new(-700 - 1732, 37));
        let tight = expand_left(
            original,
            &Bounds {
                position: PhysicalPosition::new(-730, 0),
                ..area
            },
            40,
        );
        assert_eq!(tight.size, PhysicalSize::new(677, 1014));
        assert_eq!(tight.position, PhysicalPosition::new(-730, 37));
    }

    #[test]
    fn a_large_player_stays_in_the_second_monitors_work_area_including_window_borders() {
        let area = Bounds {
            position: PhysicalPosition::new(-1600, 0),
            size: PhysicalSize::new(1600, 860),
        };
        let wanted = Bounds {
            position: PhysicalPosition::new(-610, 305),
            size: PhysicalSize::new(2070, 918),
        };
        let fitted = fit(wanted, &area, PhysicalSize::new(8, 8));
        assert_eq!(fitted.position, area.position);
        assert_eq!(fitted.size, PhysicalSize::new(1592, 852));
    }
}
