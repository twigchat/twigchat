use reqwest::Client;
use serde::Deserialize;
use tauri::State;
use url::Url;

use super::Chat;
use super::public_emotes::{Artwork, Catalogue, CatalogueEndpoint, image_srcset};

const UNAVAILABLE: &str = "The BetterTTV emote catalogue is unavailable.";

#[derive(Deserialize)]
struct Emote {
    id: String,
    code: String,
    width: Option<u32>,
    height: Option<u32>,
    #[serde(default)]
    modifier: bool,
    restrictions: Option<serde_json::Map<String, serde_json::Value>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Channel {
    channel_emotes: Vec<Emote>,
    shared_emotes: Vec<Emote>,
}

impl Emote {
    fn public_artwork(self) -> Option<(String, Option<Artwork>)> {
        if self.modifier || self.restrictions.is_some_and(|rules| !rules.is_empty()) {
            return None;
        }
        if self.id.is_empty()
            || !self.id.bytes().all(|c| c.is_ascii_alphanumeric())
            || self.code.is_empty()
            || self.code.contains(char::is_whitespace)
        {
            return None;
        }
        let width = self.width.filter(|v| *v > 0).unwrap_or(28);
        let image = |scale| format!("https://cdn.betterttv.net/emote/{}/{scale}x", self.id);
        let artwork = Artwork {
            src: image(1),
            srcset: image_srcset([
                (image(1), width),
                (image(2), width.saturating_mul(2)),
                (image(3), width.saturating_mul(4)),
            ]),
            preview_src: Some(image(3)),
            id: self.id,
            width,
            height: self.height.filter(|v| *v > 0).unwrap_or(28),
            zero_width: false,
            hidden: false,
            fallback_src: None,
        };
        Some((self.code, Some(artwork)))
    }
}

pub(super) struct BetterTtv(CatalogueEndpoint);

impl BetterTtv {
    pub(super) fn new(base: Url) -> Self {
        Self(CatalogueEndpoint::new(
            base,
            "emotes/global",
            "users/twitch",
            UNAVAILABLE,
        ))
    }

    async fn read(
        &self,
        http: &Client,
        broadcaster: Option<&str>,
    ) -> Result<Catalogue, &'static str> {
        let Some(response) = self.0.get(http, broadcaster).await? else {
            return Ok(Catalogue::new());
        };
        let emotes = if broadcaster.is_some() {
            let mut channel: Channel = response.json().await.map_err(|_| UNAVAILABLE)?;
            channel.channel_emotes.extend(channel.shared_emotes);
            channel.channel_emotes
        } else {
            response
                .json::<Vec<Emote>>()
                .await
                .map_err(|_| UNAVAILABLE)?
        };
        Ok(emotes
            .into_iter()
            .filter_map(Emote::public_artwork)
            .collect())
    }
}

#[tauri::command]
pub(crate) async fn get_better_ttv_emotes(
    chat: State<'_, Chat>,
    broadcaster_id: Option<String>,
) -> Result<Catalogue, String> {
    chat.better_ttv
        .read(&chat.helix.http, broadcaster_id.as_deref())
        .await
        .map_err(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "reads public BetterTTV metadata and one CDN image"]
    async fn reads_live_better_ttv_catalogues_and_artwork() {
        let http = super::super::helix::Helix::new(String::new()).unwrap().http;
        let provider = BetterTtv::new("https://api.betterttv.net/3/cached/".parse().unwrap());
        let global = provider.read(&http, None).await.unwrap();
        let broadcaster = std::env::var("TWIGCHAT_TEST_EMOTE_BROADCASTER")
            .expect("set TWIGCHAT_TEST_EMOTE_BROADCASTER to a consenting broadcaster's Twitch ID");
        let channel = provider.read(&http, Some(&broadcaster)).await.unwrap();
        assert!(channel.values().any(Option::is_some));

        let sour_pls = global["SourPls"].as_ref().unwrap();
        let bytes = http
            .get(&sour_pls.src)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .bytes()
            .await
            .unwrap();
        assert!(bytes.starts_with(b"GIF8"));
    }
}
