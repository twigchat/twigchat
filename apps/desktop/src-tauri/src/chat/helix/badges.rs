use std::collections::HashMap;

use reqwest::{Method, StatusCode};
use serde::{Deserialize, Serialize};

use super::{Helix, HelixError, response_data};
use crate::chat::message_style::badge_key;

#[derive(Default, Deserialize)]
#[serde(default)]
struct BadgeSet {
    set_id: String,
    versions: Vec<Version>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Version {
    id: String,
    title: String,
    image_url_1x: String,
}

#[derive(Serialize)]
pub(crate) struct BadgeArtwork {
    title: String,
    src: String,
}

pub(crate) type BadgeCatalogue = HashMap<String, BadgeArtwork>;

impl Helix {
    pub(in crate::chat) async fn chat_badges(
        &self,
        token: &str,
        broadcaster: Option<&str>,
    ) -> Result<BadgeCatalogue, HelixError> {
        let request = match broadcaster {
            Some(id) => self
                .request(Method::GET, "chat/badges", token)
                .query(&[("broadcaster_id", id)]),
            None => self.request(Method::GET, "chat/badges/global", token),
        };
        let response = request.send().await.map_err(|_| HelixError::Temporary)?;
        let sets: Vec<BadgeSet> = response_data(response, StatusCode::OK).await?;
        let mut catalogue = BadgeCatalogue::new();
        for set in sets {
            for version in set.versions {
                let Some(key) = badge_key(&set.set_id, &version.id) else {
                    continue;
                };
                if version
                    .image_url_1x
                    .starts_with("https://static-cdn.jtvnw.net/")
                {
                    catalogue.insert(
                        key,
                        BadgeArtwork {
                            title: version.title,
                            src: version.image_url_1x,
                        },
                    );
                }
            }
        }
        Ok(catalogue)
    }
}
