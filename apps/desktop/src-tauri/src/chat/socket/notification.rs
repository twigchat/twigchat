use std::collections::{HashSet, VecDeque};
use std::sync::Arc;

use serde_json::Value;

use super::{ChatUpdate, Frame};
use crate::chat::fragments::{action_body, eventsub_fragments};
use crate::chat::message_style::{MessageHighlight, badge_key, sender_color};
use crate::chat::{ModerationNotice, NoticeChatter, ReplyParent};

#[derive(Default)]
pub(super) struct Notifications {
    messages: RecentDeliveries,
    moderation: RecentDeliveries,
    row_ids: RecentDeliveries,
}

// Keep moderation IDs independently so high chat volume cannot evict a recent clear.
#[derive(Default)]
struct RecentDeliveries {
    ids: HashSet<Arc<str>>,
    oldest_first: VecDeque<Arc<str>>,
}

impl RecentDeliveries {
    fn first_delivery(&mut self, id: &str) -> bool {
        if self.ids.contains(id) {
            return false;
        }
        if self.oldest_first.len() == 4096 {
            let oldest = self.oldest_first.pop_front().expect("history is full");
            self.ids.remove(&oldest);
        }
        let id = Arc::from(id);
        self.ids.insert(Arc::clone(&id));
        self.oldest_first.push_back(id);
        true
    }
}

impl Notifications {
    pub fn whisper(&mut self, frame: &Frame) -> Option<crate::chat::whispers::Whisper> {
        let message = crate::chat::whispers::Whisper::from_event(
            &frame.payload["event"],
            &frame.metadata.message_timestamp,
        )?;
        self.messages.first_delivery(&message.id).then_some(message)
    }

    pub fn saw_message(&self, id: &str) -> bool {
        self.row_ids.ids.contains(id)
    }

    pub fn update(&mut self, topic: &str, frame: &Frame) -> Option<ChatUpdate> {
        let update = chat_update(topic, &frame.payload["event"], frame)?;
        let deliveries = if matches!(topic, "channel.chat.message" | "channel.chat.notification") {
            &mut self.messages
        } else {
            &mut self.moderation
        };
        if !deliveries.first_delivery(&frame.metadata.message_id) {
            return None;
        }
        if let ChatUpdate::Message { id, .. } = &update {
            self.row_ids.first_delivery(id);
        }
        Some(update)
    }
}

fn chat_update(topic: &str, event: &Value, frame: &Frame) -> Option<ChatUpdate> {
    let event_id = &frame.metadata.message_id;
    Some(match topic {
        super::STREAM_ONLINE => ChatUpdate::StreamOnline {
            stream_id: event["id"].as_str().filter(|id| !id.is_empty())?.to_owned(),
        },
        "channel.chat.message" | "channel.chat.notification" => {
            let message = &event["message"];
            let raw_body = message["text"].as_str().unwrap_or_default();
            let body = action_body(raw_body);
            let notice = event["system_message"]
                .as_str()
                .filter(|text| !text.is_empty())
                .map(str::to_owned);
            let mut notice_chatters = if notice.is_some() {
                notice_participants(event)
            } else {
                Vec::new()
            };
            if topic == "channel.chat.notification"
                && (body.is_empty() || event["chatter_is_anonymous"] == true)
            {
                if notice.is_some() && event["chatter_is_anonymous"] != true {
                    notice_chatters.extend(notice_chatter(event, "chatter_"));
                }
                return ChatUpdate::system_notice(
                    event["message_id"].as_str().unwrap_or(event_id).into(),
                    notice,
                    body,
                    frame.metadata.message_timestamp.clone(),
                    notice_chatters,
                );
            }
            ChatUpdate::Message {
                id: event["message_id"].as_str()?.into(),
                sender_id: event["chatter_user_id"].as_str()?.into(),
                sender_name: event["chatter_user_name"].as_str()?.into(),
                sender_login: event["chatter_user_login"].as_str().map(str::to_owned),
                mentioned_user_ids: message["fragments"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|fragment| fragment["type"] == "mention")
                    .filter_map(|fragment| {
                        fragment["mention"]["user_id"].as_str().map(str::to_owned)
                    })
                    .collect(),
                sender_color: sender_color(event["color"].as_str()),
                action: body != raw_body,
                badges: event["badges"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|badge| badge_key(badge["set_id"].as_str()?, badge["id"].as_str()?))
                    .collect(),
                highlight: (event["message_type"] == "channel_points_highlighted")
                    .then_some(MessageHighlight::ChannelPoints),
                text: body.into(),
                notice,
                notice_chatters,
                reply_parent: eventsub_parent(&event["reply"]),
                fragments: eventsub_fragments(body, &message["fragments"]),
                timestamp: frame.metadata.message_timestamp.clone(),
            }
        }
        "channel.chat.message_delete" => ChatUpdate::Delete {
            event_id: event_id.clone(),
            id: event["message_id"].as_str()?.into(),
        },
        "channel.chat.clear_user_messages" => ChatUpdate::ClearSender {
            event_id: event_id.clone(),
            sender_id: event["target_user_id"].as_str()?.into(),
            timestamp: frame.metadata.message_timestamp.clone(),
            notice: event["target_user_login"]
                .as_str()
                .or_else(|| event["target_user_name"].as_str())
                .map(|name| ModerationNotice {
                    banned: false,
                    text: format!("{name} has been timed out or banned."),
                    exact: false,
                    name: name.into(),
                    login: event["target_user_login"].as_str().map(str::to_owned),
                }),
        },
        "channel.chat.clear" => ChatUpdate::Clear {
            event_id: event_id.clone(),
            timestamp: frame.metadata.message_timestamp.clone(),
        },
        _ => return None,
    })
}

fn notice_chatter(event: &Value, prefix: &str) -> Option<NoticeChatter> {
    NoticeChatter::new(
        event[format!("{prefix}user_id")].as_str(),
        event[format!("{prefix}user_name")].as_str(),
        event[format!("{prefix}user_login")].as_str(),
    )
}

fn notice_participants(event: &Value) -> Vec<NoticeChatter> {
    let kind = event["notice_type"].as_str().unwrap_or_default();
    let details = &event[kind];
    let prefixes: &[&str] = match kind.strip_prefix("shared_chat_").unwrap_or(kind) {
        "raid" => &[""],
        "sub_gift" => &["recipient_"],
        "resub" | "gift_paid_upgrade" => &["gifter_"],
        "pay_it_forward" => &["gifter_", "recipient_"],
        _ => &[],
    };
    prefixes
        .iter()
        .filter(|&&prefix| prefix != "gifter_" || details["gifter_is_anonymous"] != true)
        .filter_map(|prefix| notice_chatter(details, prefix))
        .collect()
}

fn eventsub_parent(reply: &serde_json::Value) -> Option<ReplyParent> {
    Some(ReplyParent {
        id: reply["parent_message_id"].as_str()?.into(),
        thread_id: reply["thread_message_id"].as_str().map(str::to_owned),
        sender_id: reply["parent_user_id"].as_str().map(str::to_owned),
        sender_name: reply["parent_user_name"].as_str()?.into(),
        text: reply["parent_message_body"].as_str()?.into(),
    })
}
