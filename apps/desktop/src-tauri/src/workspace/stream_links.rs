use super::{JoinedChannel, Platform, Workspace};
use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StreamLink {
    pub(crate) url: String,
}

impl StreamLink {
    pub(super) fn channel(platform: Platform, login: &str) -> Self {
        let host = match platform {
            Platform::Twitch => "www.twitch.tv",
            Platform::Kick => "kick.com",
        };
        Self {
            url: format!("https://{host}/{login}"),
        }
    }
}

pub(super) fn rename_channel_link(channel: &mut JoinedChannel, login: &str) {
    if channel.profile.login == login {
        return;
    }
    let old = StreamLink::channel(channel.profile.platform, &channel.profile.login);
    let new = StreamLink::channel(channel.profile.platform, login);
    if channel.stream_links.contains(&new) {
        channel.stream_links.retain(|link| link != &old);
    } else if let Some(link) = channel.stream_links.iter_mut().find(|link| **link == old) {
        *link = new;
    }
}

fn stream_url(input: &str) -> Result<Url, &'static str> {
    Url::parse(input.trim())
        .ok()
        .filter(allowed_stream_url)
        .ok_or("Enter an HTTPS stream or player URL.")
}

pub(crate) fn allowed_stream_url(url: &Url) -> bool {
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    match url.host() {
        Some(url::Host::Domain(host)) => {
            let host = host.trim_end_matches('.');
            !host.is_empty() && host != "localhost" && !host.ends_with(".localhost")
        }
        Some(url::Host::Ipv4(ip)) => !ip.is_loopback() && !ip.is_unspecified(),
        Some(url::Host::Ipv6(ip)) => {
            !ip.is_loopback()
                && !ip.is_unspecified()
                && ip
                    .to_ipv4_mapped()
                    .is_none_or(|v4| !v4.is_loopback() && !v4.is_unspecified())
        }
        None => false,
    }
}

impl Workspace {
    pub(crate) fn edit_stream_link(
        &self,
        membership_id: &str,
        url: &str,
        remove: bool,
    ) -> Result<(), String> {
        // Previously saved links can still be removed if the navigation policy changes.
        let url = if remove {
            url.to_owned()
        } else {
            stream_url(url)?.to_string()
        };
        let link = StreamLink { url };
        self.edit(
            |channels| {
                let channel = channels
                    .iter_mut()
                    .find(|entry| entry.membership_id == membership_id)
                    .ok_or("This channel is no longer joined.")?;
                let links = &mut channel.stream_links;
                if remove {
                    links.retain(|saved| saved != &link);
                } else if !links.contains(&link) {
                    links.push(link);
                }
                Ok(())
            },
            || Ok(()),
        )?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_pages_require_https_and_exclude_app_and_loopback_addresses() {
        assert!(stream_url("https://degenerat.pl/").is_ok());
        for address in [
            "http://example.org/",
            "file:///tmp/page",
            "tauri://localhost/",
            "https://someone@example.org/",
            "https://name:secret@example.org/",
            "https://tauri.localhost/",
            "https://ipc.localhost./",
            "https://localhost/",
            "https://127.1/",
            "https://0.0.0.0/",
            "https://[::1]/",
            "https://[::ffff:127.0.0.1]/",
        ] {
            assert!(stream_url(address).is_err(), "{address}");
        }
    }
}
