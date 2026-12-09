use std::collections::HashSet;

use reqwest::Method;
use serde::Deserialize;

use super::{Helix, HelixError};
use crate::chat::MessageFragment;
use crate::chat::{fragments::TWITCH_IMAGE_SCALES, public_emotes::image_srcset};

#[derive(Deserialize)]
struct Page {
    data: Vec<UserEmote>,
    template: String,
    pagination: Pagination,
}

#[derive(Deserialize)]
struct Pagination {
    cursor: Option<String>,
}

#[derive(Deserialize)]
struct UserEmote {
    id: String,
    name: String,
    format: Vec<String>,
    theme_mode: Vec<String>,
    scale: Vec<String>,
}

fn preferred<'a>(available: &[String], choices: &[&'a str]) -> Option<&'a str> {
    choices
        .iter()
        .copied()
        .find(|choice| available.iter().any(|value| value == choice))
}

impl UserEmote {
    fn artwork(self, template: &str) -> Option<MessageFragment> {
        if self.name.is_empty() || matches!(self.id.as_str(), "" | "." | "..") {
            return None;
        }
        let format = preferred(&self.format, &["animated", "static"])?;
        let theme = preferred(&self.theme_mode, &["dark", "light"])?;
        let scale = preferred(&self.scale, &["1.0", "2.0", "3.0"])?;
        let id: String = url::form_urlencoded::byte_serialize(self.id.as_bytes()).collect();
        let image = |format: &str, scale: &str| {
            template
                .replace("{{id}}", &id)
                .replace("{{format}}", format)
                .replace("{{theme_mode}}", theme)
                .replace("{{scale}}", scale)
        };
        let fallback_src = (format == "animated" && self.format.iter().any(|f| f == "static"))
            .then(|| image("static", scale));
        Some(MessageFragment::Emote {
            text: self.name,
            src: image(format, scale),
            srcset: image_srcset(
                TWITCH_IMAGE_SCALES
                    .into_iter()
                    .filter(|(scale, _)| self.scale.iter().any(|available| available == scale))
                    .map(|(scale, width)| (image(format, scale), width)),
            ),
            preview_src: preferred(&self.scale, &["3.0", "2.0", "1.0"])
                .filter(|largest| *largest != scale)
                .map(|largest| image(format, largest)),
            fallback_src,
        })
    }
}

impl Helix {
    pub(crate) async fn viewer_emotes(
        &self,
        viewer: &str,
        broadcaster: &str,
        token: &str,
    ) -> Result<Vec<MessageFragment>, HelixError> {
        let mut emotes = Vec::new();
        let mut cursors = HashSet::new();
        let mut after = None;

        loop {
            let mut request = self
                .request(Method::GET, "chat/emotes/user", token)
                .query(&[("user_id", viewer), ("broadcaster_id", broadcaster)]);
            if let Some(cursor) = &after {
                request = request.query(&[("after", cursor)]);
            }
            let response = request.send().await.map_err(|_| HelixError::Temporary)?;
            if !response.status().is_success() {
                return Err(HelixError::from_status(response.status()));
            }
            let page: Page = response.json().await.map_err(|_| HelixError::Temporary)?;
            emotes.extend(
                page.data
                    .into_iter()
                    .filter_map(|emote| emote.artwork(&page.template)),
            );
            let Some(cursor) = page.pagination.cursor.filter(|s| !s.is_empty()) else {
                return Ok(emotes);
            };
            if !cursors.insert(cursor.clone()) {
                return Err(HelixError::Temporary);
            }
            after = Some(cursor);
        }
    }
}
