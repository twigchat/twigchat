use std::collections::BTreeMap;

use reqwest::Client;
use serde::Deserialize;
use tauri::State;
use url::Url;

use super::Chat;
use super::public_emotes::{Artwork, Catalogue, CatalogueEndpoint, image_srcset};

const UNAVAILABLE: &str = "The FrankerFaceZ emote catalogue is unavailable.";

#[derive(Deserialize)]
struct SetResponse {
    sets: BTreeMap<u64, EmoteSet>,
    default_sets: Option<Vec<u64>>,
    room: Option<Room>,
}

#[derive(Deserialize)]
struct Room {
    twitch_id: u64,
    set: u64,
}

#[derive(Deserialize)]
struct EmoteSet {
    emoticons: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct Emote {
    id: u64,
    name: String,
    aliases: Option<Vec<String>>,
    width: u32,
    height: u32,
    urls: BTreeMap<String, String>,
    animated: Option<BTreeMap<String, String>>,
    #[serde(default)]
    hidden: bool,
    #[serde(default)]
    modifier: bool,
}

fn image_url(raw: &str) -> Option<String> {
    let url = if raw.starts_with("//") {
        Url::parse(&format!("https:{raw}"))
    } else {
        Url::parse(raw)
    }
    .ok()?;
    (url.origin().ascii_serialization() == "https://cdn.frankerfacez.com"
        && url.username().is_empty()
        && url.password().is_none())
    .then(|| url.into())
}

impl Emote {
    fn add_to(self, catalogue: &mut Catalogue) {
        if self.modifier || self.width == 0 || self.height == 0 {
            return;
        }
        let variants = |images: &BTreeMap<String, String>| {
            [("1", 1), ("2", 2), ("4", 4)]
                .into_iter()
                .filter_map(|(key, scale)| {
                    Some((image_url(images.get(key)?)?, self.width.checked_mul(scale)?))
                })
                .collect::<Vec<_>>()
        };
        let still = variants(&self.urls);
        let animated = self.animated.as_ref().map(variants).unwrap_or_default();
        let (images, fallback_src) = if animated.is_empty() {
            (still, None)
        } else {
            (animated, still.into_iter().next().map(|(url, _)| url))
        };
        let Some((src, _)) = images.first() else {
            return;
        };
        let art = Artwork {
            id: self.id.to_string(),
            preview_src: images
                .last()
                .map(|(url, _)| url)
                .filter(|url| *url != src)
                .cloned(),
            src: src.clone(),
            srcset: image_srcset(images),
            fallback_src,
            width: self.width,
            height: self.height,
            hidden: self.hidden,
            zero_width: false,
        };
        for name in std::iter::once(self.name).chain(self.aliases.into_iter().flatten()) {
            if !name.is_empty() && !name.contains(char::is_whitespace) {
                catalogue.entry(name).or_insert_with(|| Some(art.clone()));
            }
        }
    }
}

impl SetResponse {
    fn catalogue(mut self, broadcaster: Option<&str>) -> Result<Catalogue, &'static str> {
        // The global response also embeds sets assigned only to individual users.
        let enabled = if let Some(id) = broadcaster {
            let room = self
                .room
                .filter(|room| Some(room.twitch_id) == id.parse().ok())
                .ok_or(UNAVAILABLE)?;
            vec![room.set]
        } else {
            self.default_sets.ok_or(UNAVAILABLE)?
        };
        let mut catalogue = Catalogue::new();
        for id in enabled {
            let set = self.sets.remove(&id).ok_or(UNAVAILABLE)?;
            for entry in set.emoticons {
                if let Ok(emote) = serde_json::from_value::<Emote>(entry) {
                    emote.add_to(&mut catalogue);
                }
            }
        }
        Ok(catalogue)
    }
}

pub(super) struct FrankerFaceZ(CatalogueEndpoint);

impl FrankerFaceZ {
    pub(super) fn new(base: Url) -> Self {
        Self(CatalogueEndpoint::new(
            base,
            "set/global",
            "room/id",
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
        response
            .json::<SetResponse>()
            .await
            .map_err(|_| UNAVAILABLE)?
            .catalogue(broadcaster)
    }
}

#[tauri::command]
pub(crate) async fn get_franker_face_z_emotes(
    chat: State<'_, Chat>,
    broadcaster_id: Option<String>,
) -> Result<Catalogue, String> {
    chat.franker_face_z
        .read(&chat.helix.http, broadcaster_id.as_deref())
        .await
        .map_err(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "reads FrankerFaceZ public catalogues and a CDN image"]
    async fn reads_live_ffz_catalogues_and_artwork() {
        let http = super::super::helix::Helix::new(String::new()).unwrap().http;
        let api = FrankerFaceZ::new("https://api.frankerfacez.com/v1/".parse().unwrap());
        let global = api.read(&http, None).await.unwrap();
        assert!(global.values().flatten().any(|art| !art.hidden));
        let broadcaster = std::env::var("TWIGCHAT_TEST_EMOTE_BROADCASTER")
            .expect("set TWIGCHAT_TEST_EMOTE_BROADCASTER to a consenting broadcaster's Twitch ID");
        let channel = api.read(&http, Some(&broadcaster)).await.unwrap();
        let art = channel.values().flatten().find(|art| !art.hidden).unwrap();
        let image = http
            .get(&art.src)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        assert!(
            image.headers()[reqwest::header::CONTENT_TYPE]
                .to_str()
                .unwrap()
                .starts_with("image/")
        );
        assert!(!image.bytes().await.unwrap().is_empty());
    }
}
