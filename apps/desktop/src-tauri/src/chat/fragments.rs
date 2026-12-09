use serde::Serialize;
use serde_json::Value;
use url::Url;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum MessageFragment {
    Text {
        text: String,
    },
    Literal {
        text: String,
    },
    Gif {
        text: String,
        src: String,
    },
    Emote {
        text: String,
        src: String,
        #[serde(skip_serializing_if = "String::is_empty")]
        srcset: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        fallback_src: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        preview_src: Option<String>,
    },
}

pub(super) fn action_body(text: &str) -> &str {
    text.strip_prefix("\x01ACTION ")
        .and_then(|inner| inner.strip_suffix('\x01'))
        .unwrap_or(text)
}

pub(super) fn eventsub_fragments(body: &str, fragments: &Value) -> Option<Vec<MessageFragment>> {
    let mut remaining = body;
    let mut parts = Vec::new();
    for fragment in fragments.as_array()? {
        let text = fragment["text"].as_str()?;
        remaining = remaining.strip_prefix(text)?;
        let part = match fragment["type"].as_str()? {
            "text" => MessageFragment::Text { text: text.into() },
            "emote" => eventsub_emote(text, &fragment["emote"])?,
            "gif" => twitch_gif(
                text,
                fragment["gif"]["id"].as_str(),
                fragment["gif"]["url"].as_str(),
            ),
            _ => MessageFragment::Literal { text: text.into() },
        };
        parts.push(part);
    }
    remaining.is_empty().then_some(parts)
}

pub(super) fn twitch_gif(text: &str, id: Option<&str>, src: Option<&str>) -> MessageFragment {
    if !text.is_empty()
        && id.is_some_and(|id| !id.is_empty())
        && let Some(src) = src
        && let Ok(url) = Url::parse(src)
        && url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && matches!(
            url.host_str(),
            Some(
                "media.giphy.com"
                    | "media0.giphy.com"
                    | "media1.giphy.com"
                    | "media2.giphy.com"
                    | "media3.giphy.com"
                    | "media4.giphy.com"
            )
        )
    {
        // Twitch requires the original asset URL, including its query string.
        return MessageFragment::Gif {
            text: text.into(),
            src: src.into(),
        };
    }
    MessageFragment::Literal { text: text.into() }
}

pub(super) enum TwitchImage {
    Default,
    Animated,
    Static,
}

// Nominal square sizes. Legacy artwork can be non-square or smaller at the top tier.
pub(super) const TWITCH_IMAGE_SCALES: [(&str, u32); 3] = [("1.0", 28), ("2.0", 56), ("3.0", 112)];

fn eventsub_emote(text: &str, emote: &Value) -> Option<MessageFragment> {
    let formats = emote["format"].as_array()?;
    let variant = if formats.iter().any(|f| f == "animated") {
        TwitchImage::Animated
    } else if formats.iter().any(|f| f == "static") {
        TwitchImage::Static
    } else {
        return None;
    };
    twitch_emote(text, emote["id"].as_str()?, variant)
}

pub(super) fn twitch_emote(text: &str, id: &str, variant: TwitchImage) -> Option<MessageFragment> {
    if text.is_empty() || matches!(id, "" | "." | "..") {
        return None;
    }
    let image = |format: &str, scale: &str| {
        let mut url = Url::parse("https://static-cdn.jtvnw.net/emoticons/v2").expect("CDN URL");
        url.path_segments_mut()
            .expect("CDN supports path segments")
            .extend([id, format, "dark", scale]);
        url.to_string()
    };
    let format = match variant {
        TwitchImage::Animated => "animated",
        TwitchImage::Default => "default",
        TwitchImage::Static => "static",
    };
    Some(MessageFragment::Emote {
        text: text.into(),
        src: image(format, "1.0"),
        srcset: super::public_emotes::image_srcset(
            TWITCH_IMAGE_SCALES.map(|(scale, width)| (image(format, scale), width)),
        ),
        fallback_src: (format != "static").then(|| image("static", "1.0")),
        preview_src: Some(image(format, "3.0")),
    })
}
