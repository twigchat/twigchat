#[cfg(all(test, windows))]
mod media_controls_test;
mod profile;

use serde::Deserialize;
use std::{path::PathBuf, sync::Arc};
use tauri::{
    Manager, PhysicalPosition, PhysicalSize, Rect, Runtime, State, WebviewUrl, Window,
    webview::{NewWindowResponse, PermissionKind, PermissionResponse, WebviewBuilder},
};
use tokio::sync::Mutex;
use url::Url;

use crate::kick::KickAccounts;
use crate::sign_in::Accounts;
use crate::workspace::stream_links::allowed_stream_url;
use crate::workspace::{Platform, Workspace};
use profile::BrowserProfiles;

const LABEL: &str = "stream-link";

// Keep stream playback out of Windows media controls, for both websites and player frames.
// Custom arguments replace Wry's defaults. Preserve its UI and autoplay settings,
// and leave SmartScreen protection enabled.
#[cfg(windows)]
const BROWSER_ARGUMENTS: &str = "--disable-features=msWebOOUI,msPdfOOUI,HardwareMediaKeyHandling --autoplay-policy=no-user-gesture-required";

struct OpenPage {
    requested_url: Url,
    platform: Platform,
    viewer: Option<String>,
    scripts_revision: u32,
    embed: bool,
    hidden: bool,
}

pub(crate) struct StreamLinkPane {
    open: Mutex<Option<OpenPage>>,
    profiles: BrowserProfiles,
}

impl StreamLinkPane {
    pub(crate) fn new(directory: PathBuf) -> Self {
        Self {
            open: Mutex::default(),
            profiles: BrowserProfiles(directory),
        }
    }

    pub(crate) async fn clear_profile<R: Runtime>(
        &self,
        window: &Window<R>,
        viewer: &str,
    ) -> Result<impl Drop + '_, String> {
        let mut open = self.open.lock().await;
        if open
            .as_ref()
            .is_some_and(|page| page.viewer.as_deref() == Some(viewer))
        {
            close(window, &mut open)?;
        }
        self.profiles.clear(window.app_handle(), viewer).await?;
        // Keep creation serialized until the account owner has forgotten this credential.
        Ok(open)
    }

    pub(crate) async fn close_stale<R: Runtime>(&self, window: &Window<R>, accounts: &Accounts) {
        let mut open = self.open.lock().await;
        let status = accounts.remembered.status();
        if open.as_ref().is_some_and(|page| {
            page.platform == Platform::Twitch && page.viewer.as_deref() != status.viewer_id()
        }) {
            let _ = close(window, &mut open);
        }
    }

    pub(crate) async fn close_stale_kick<R: Runtime>(
        &self,
        window: &Window<R>,
        accounts: &KickAccounts,
    ) {
        let mut open = self.open.lock().await;
        if let Some(page) = open.as_ref().filter(|page| page.platform == Platform::Kick) {
            let selected = accounts
                .selected_viewer_id()
                .ok()
                .flatten()
                .map(|id| kick_profile(&id));
            if page.viewer != selected {
                let _ = close(window, &mut open);
            }
        }
    }
}

pub(crate) fn kick_profile(id: &str) -> String {
    format!("kick:{id}")
}

fn close<R: Runtime>(window: &Window<R>, open: &mut Option<OpenPage>) -> Result<(), String> {
    if let Some(view) = window.get_webview(LABEL) {
        view.close().map_err(|err| err.to_string())?;
    }
    *open = None;
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Page {
    url: Url,
    #[serde(default)]
    platform: Platform,
    viewer_id: Option<String>,
    bounds: Option<PaneBounds>,
    #[serde(default)]
    embed: bool,
    #[serde(default)]
    hidden: bool,
    #[serde(default)]
    scripts_revision: u32,
}

#[derive(Deserialize)]
struct PaneBounds {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

impl PaneBounds {
    fn within(&self, window: PhysicalSize<u32>) -> Option<Rect> {
        let width = self.width.min(window.width.saturating_sub(self.x));
        let height = self.height.min(window.height.saturating_sub(self.y));
        if width == 0 || height == 0 {
            return None;
        }
        Some(Rect {
            position: PhysicalPosition::new(self.x as i32, self.y as i32).into(),
            size: PhysicalSize::new(width, height).into(),
        })
    }
}

#[tauri::command]
pub(crate) async fn set_stream_link_pane<R: Runtime>(
    window: Window<R>,
    state: State<'_, StreamLinkPane>,
    accounts: State<'_, Arc<Accounts>>,
    workspace: State<'_, Arc<Workspace>>,
    page: Option<Page>,
) -> Result<(), String> {
    let error = |err: tauri::Error| err.to_string();
    let mut current = state.open.lock().await;
    let Some(page) = page else {
        return close(&window, &mut current);
    };
    let status = accounts.remembered.status();
    let expected_viewer = match page.platform {
        Platform::Twitch => status.viewer_id().map(str::to_owned),
        Platform::Kick => window
            .try_state::<Arc<KickAccounts>>()
            .map(|accounts| accounts.selected_viewer_id())
            .transpose()?
            .flatten(),
    };
    if page.viewer_id != expected_viewer {
        return Err("The selected stream website profile changed.".into());
    }
    let viewer = match page.platform {
        Platform::Twitch => page.viewer_id,
        Platform::Kick => page.viewer_id.as_deref().map(kick_profile),
    };
    if current.as_ref().is_some_and(|p| {
        p.requested_url != page.url
            || p.platform != page.platform
            || p.viewer != viewer
            || p.embed != page.embed
            || p.scripts_revision != page.scripts_revision
    }) {
        close(&window, &mut current)?;
    }
    if !allowed_stream_url(&page.url) {
        return Err("This URL cannot open in the stream pane.".into());
    }
    let size = window.inner_size().map_err(error)?;
    let bounds = page.bounds.and_then(|b| b.within(size));
    // Keep the playing page at its last usable bounds while the window is minimized.
    let Some(bounds) = bounds else { return Ok(()) };
    if let (Some(open), Some(view)) = (current.as_mut(), window.get_webview(LABEL)) {
        view.set_bounds(bounds).map_err(error)?;
        if open.hidden != page.hidden {
            if page.hidden {
                view.hide()
            } else {
                view.show()
            }
            .map_err(error)?;
            open.hidden = page.hidden;
        }
        return Ok(());
    }
    let wrapper = if page.embed {
        if !allowed_player_url(&page.url) {
            return Err("Invalid stream player URL.".into());
        }
        let main = window.get_webview("main").ok_or("Missing app window.")?;
        let mut wrapper = main
            .url()
            .map_err(error)?
            .join("/stream-embed.html")
            .map_err(|e| e.to_string())?;
        wrapper
            .query_pairs_mut()
            .append_pair("player", page.url.as_str());
        Some(wrapper)
    } else {
        None
    };
    let url = wrapper.clone().unwrap_or_else(|| page.url.clone());
    let child = WebviewBuilder::new(LABEL, WebviewUrl::External(url))
        .use_https_scheme(page.embed)
        .focused(false)
        .on_navigation(move |url| {
            wrapper
                .as_ref()
                .map_or_else(|| allowed_stream_url(url), |wrapper| url == wrapper)
        })
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_download(|_, _| false)
        .on_permission_request(move |_, permission| {
            if page.embed && matches!(permission, PermissionKind::Autoplay) {
                PermissionResponse::Allow
            } else {
                PermissionResponse::Deny
            }
        });
    #[cfg(windows)]
    let child = child.additional_browser_args(BROWSER_ARGUMENTS);
    let child = super::user_scripts::configure(child, &workspace.user_scripts()?)?;
    let child_view = window
        .add_child(
            state.profiles.configure(child, viewer.as_deref())?,
            bounds.position,
            bounds.size,
        )
        .map_err(error)?;
    *current = Some(OpenPage {
        requested_url: page.url,
        platform: page.platform,
        viewer,
        embed: page.embed,
        hidden: page.hidden,
        scripts_revision: page.scripts_revision,
    });
    let configure = || -> tauri::Result<()> {
        if page.hidden {
            child_view.hide()?;
        }
        #[cfg(windows)]
        crate::shell::disable_browser_menu(&child_view)?;
        Ok(())
    };
    if let Err(err) = configure() {
        close(&window, &mut current)?;
        return Err(error(err));
    }
    Ok(())
}

fn allowed_player_url(url: &Url) -> bool {
    allowed_stream_url(url)
        && url.port().is_none()
        && match url.host_str() {
            Some("player.twitch.tv") => true,
            Some("clips.twitch.tv") => url.path() == "/embed",
            Some("player.kick.com") => {
                let path = url.path().strip_prefix('/').unwrap_or_default();
                let slug = path.strip_suffix('/').unwrap_or(path);
                !slug.is_empty() && !slug.contains('/')
            }
            _ => false,
        }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kick_player_accepts_only_an_https_player_channel() {
        let accepted = |input| allowed_player_url(&Url::parse(input).unwrap());
        assert!(accepted("https://player.kick.com/fern?autoplay=true"));
        assert!(accepted("https://player.kick.com/fern/"));
        for invalid in [
            "https://kick.com/fern",
            "http://player.kick.com/fern",
            "https://player.kick.com:8443/fern",
            "https://player.kick.com.example.org/fern",
            "https://player.kick.com/",
            "https://player.kick.com/fern/other",
            "https://someone@player.kick.com/fern",
        ] {
            assert!(!accepted(invalid), "{invalid}");
        }
    }
}
