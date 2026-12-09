use std::io;

use serde::{Deserialize, Serialize};

use super::Workspace;

const FILE: &str = "chat-appearance.json";

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum MessageLayout {
    Stacked,
    Inline,
}

#[derive(Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct ChatAppearance {
    layout: MessageLayout,
    show_avatars: bool,
    moderator_badges_only: bool,
    #[serde(deserialize_with = "size_percent")]
    font_size_percent: u16,
    #[serde(deserialize_with = "size_percent")]
    emote_size_percent: u16,
    load_recent_chat_history: bool,
    #[serde(deserialize_with = "repeat_interval")]
    repeat_interval_ms: i32,
    #[serde(deserialize_with = "message_queue_delay")]
    message_queue_delay_ms: i32,
}

fn size_percent<'de, D: serde::Deserializer<'de>>(input: D) -> Result<u16, D::Error> {
    let percent = u16::deserialize(input)?;
    if !(50..=300).contains(&percent) {
        return Err(serde::de::Error::custom(
            "Chat font and emote sizes must be between 50 and 300 percent",
        ));
    }
    Ok(percent)
}

fn repeat_interval<'de, D: serde::Deserializer<'de>>(input: D) -> Result<i32, D::Error> {
    let ms = i32::deserialize(input)?;
    if ms < 1_000 {
        return Err(serde::de::Error::custom(
            "Repeat interval must be at least 1000 ms",
        ));
    }
    Ok(ms)
}

fn message_queue_delay<'de, D: serde::Deserializer<'de>>(input: D) -> Result<i32, D::Error> {
    let ms = i32::deserialize(input)?;
    if ms < 0 {
        return Err(serde::de::Error::custom(
            "Message queue delay must be zero or more milliseconds",
        ));
    }
    Ok(ms)
}

impl Default for ChatAppearance {
    fn default() -> Self {
        Self {
            layout: MessageLayout::Stacked,
            show_avatars: true,
            moderator_badges_only: false,
            font_size_percent: 100,
            emote_size_percent: 100,
            load_recent_chat_history: false,
            repeat_interval_ms: 1_500,
            message_queue_delay_ms: 500,
        }
    }
}

impl Workspace {
    pub(crate) fn chat_appearance(&self) -> io::Result<ChatAppearance> {
        self.read_settings(FILE)
    }

    pub(crate) fn save_chat_appearance(&self, appearance: &ChatAppearance) -> io::Result<()> {
        self.save_settings(FILE, appearance)
    }
}
