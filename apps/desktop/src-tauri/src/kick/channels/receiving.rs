use serde::Serialize;
use std::{sync::Arc, time::Duration};
use tokio::{
    sync::{broadcast, watch},
    time::{Instant, sleep_until},
};

use super::{
    KickChannels, Reader,
    directory::image_url,
    emotes::native_artwork_url,
    subscriptions::{CHECK_INTERVAL, Key},
};
use crate::{
    chat::{ChatUpdate, MessageFragment, ReplyParent, sender_color},
    kick::{
        KickAccounts,
        webhook::{KickChatMessage, KickUser, WebhookStatus},
    },
    workspace::Workspace,
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Incoming {
    #[serde(flatten)]
    update: ChatUpdate,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(super) historical: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    sender_avatar_url: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    kick_badges: Vec<Badge>,
}

#[derive(Serialize)]
struct Badge {
    kind: String,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    count: Option<u64>,
}

pub(super) fn native_emote(marker: &str) -> Option<MessageFragment> {
    let (id, name) = marker
        .strip_prefix("[emote:")?
        .strip_suffix(']')?
        .split_once(':')?;
    if id.is_empty()
        || !id.bytes().all(|b| b.is_ascii_digit())
        || name.trim().is_empty()
        || name.contains(['[', ']'])
    {
        return None;
    }
    Some(MessageFragment::Emote {
        text: name.into(),
        src: native_artwork_url(id),
        srcset: String::new(),
        fallback_src: None,
        preview_src: None,
    })
}

fn fragments(message: &KickChatMessage) -> Vec<MessageFragment> {
    // Match the exact wire marker before reserving any occurrence. Kick's position
    // example is ASCII; an ambiguous Unicode offset must not slice another token.
    let text = &message.content;
    let mut ranges = Vec::new();
    for emote in &message.emotes {
        let marker = format!("[emote:{}:", emote.emote_id);
        for pos in &emote.positions {
            if let Some(end) = pos.e.checked_add(1)
                && let Some(part) = text.get(pos.s..end)
                && part.starts_with(&marker)
                && let Some(fragment) = native_emote(part)
            {
                ranges.push((pos.s, end, fragment));
            }
        }
    }
    ranges.sort_unstable_by_key(|(start, end, _)| (*start, *end));
    let mut parts = Vec::new();
    let mut before = 0;
    for (start, end, fragment) in ranges {
        if start < before {
            continue;
        }
        if start > before {
            parts.push(MessageFragment::Text {
                text: text[before..start].into(),
            })
        }
        parts.push(fragment);
        before = end;
    }
    if before < text.len() {
        parts.push(MessageFragment::Text {
            text: text[before..].into(),
        })
    }
    parts
}

fn incoming(message: &KickChatMessage) -> Incoming {
    let reply = message.replies_to.as_ref().map(|parent| {
        ReplyParent::new(
            parent.message_id.clone(),
            None,
            Some(parent.sender.user_id.to_string()),
            parent.sender.username.clone(),
            parent.content.clone(),
        )
    });
    chat_row(
        &message.message_id,
        &message.sender,
        &message.content,
        &message.created_at,
        reply,
        fragments(message),
    )
}

pub(super) fn chat_row(
    id: &str,
    sender: &KickUser,
    content: &str,
    created_at: &str,
    reply: Option<ReplyParent>,
    fragments: Vec<MessageFragment>,
) -> Incoming {
    let identity = sender.identity.as_ref();
    let badges = identity
        .into_iter()
        .flat_map(|i| &i.badges)
        .filter(|b| !b.kind.is_empty())
        .map(|b| Badge {
            kind: b.kind.clone(),
            text: b.text.clone(),
            count: b.count,
        })
        .collect();
    Incoming {
        historical: false,
        update: ChatUpdate::Message {
            id: id.into(),
            sender_id: sender.user_id.to_string(),
            sender_name: sender.username.clone(),
            sender_login: Some(sender.username.to_lowercase()).filter(|name| !name.is_empty()),
            mentioned_user_ids: vec![],
            sender_color: sender_color(identity.and_then(|i| i.username_color.as_deref())),
            action: false,
            badges: vec![],
            highlight: None,
            notice: None,
            notice_chatters: Vec::new(),
            text: content.into(),
            reply_parent: reply,
            fragments: Some(fragments),
            timestamp: created_at.into(),
        },
        sender_avatar_url: image_url(sender.profile_picture.clone()),
        kick_badges: badges,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn webhook_rows_preserve_exact_text_reply_and_platform_artwork() {
        let mut event = json!({
            "message_id":"one", "created_at":"2026-01-02T03:04:05Z",
            "broadcaster":{"user_id":19,"username":"Pond"},
            "sender":{"user_id":42,"username":"Viewer_Name","channel_slug":"viewer-name","profile_picture":"https://example.org/viewer",
                      "identity":{"username_color":"#FF0099","badges":[{"type":"moderator","text":"Moderator"}]}},
            "content":"A [emote:19:Hi] Okayeg",
            "emotes":[{"emote_id":"19","positions":[{"s":2,"e":14}]}],
            "replies_to":{"message_id":"previous","content":"earlier","sender":{"user_id":9,"username":"Other"}}
        });
        let convert = |value| {
            let message = serde_json::from_value(value).unwrap();
            serde_json::to_value(incoming(&message)).unwrap()
        };
        let row = convert(event.clone());
        assert_eq!(row["text"], "A [emote:19:Hi] Okayeg");
        assert_eq!(row["senderName"], "Viewer_Name");
        assert_eq!(row["senderLogin"], "viewer_name");
        assert_eq!(
            row["fragments"],
            json!([
                {"kind":"text","text":"A "}, {"kind":"emote","text":"Hi","src":"https://files.kick.com/emotes/19/fullsize"}, {"kind":"text","text":" Okayeg"}
            ])
        );
        assert_eq!(
            row["replyParent"],
            json!({"id":"previous","senderId":"9","senderName":"Other","text":"earlier"})
        );
        assert_eq!(row["senderAvatarUrl"], "https://example.org/viewer");
        assert_eq!(row["senderColor"], "#FF0099");
        assert_eq!(
            row["kickBadges"],
            json!([{"kind":"moderator","text":"Moderator"}])
        );
        event["content"] = json!("Okayeg");
        event["emotes"] = json!([]);
        assert_eq!(
            convert(event)["fragments"],
            json!([{"kind":"text","text":"Okayeg"}])
        );
    }
}

async fn wait_for_listener(
    status: &mut watch::Receiver<WebhookStatus>,
    listening: bool,
    direct: bool,
) -> bool {
    status
        .wait_for(|s| s.listening == listening || (direct && !s.enabled))
        .await
        .is_ok()
}

pub(super) async fn listen(
    kick: &KickChannels,
    reader: &Reader,
    accounts: &KickAccounts,
    workspace: &Arc<Workspace>,
    broadcaster: u64,
    mut status: watch::Receiver<WebhookStatus>,
    mut messages: broadcast::Receiver<Arc<KickChatMessage>>,
) {
    let mut closed = reader.closed.subscribe();
    let mut lease: Option<Key> = None;
    let mut next = Instant::now();
    let mut retry = Duration::from_secs(2);
    let mut delivered = false;
    let mut needs_status_clear = false;
    messages = messages.resubscribe();
    while !*closed.borrow() {
        let state = status.borrow_and_update().clone();
        if kick.direct.is_some() && !state.enabled {
            break;
        }
        if !state.listening {
            reader.reception(Some(
                state
                    .error
                    .as_deref()
                    .unwrap_or("Incoming Kick chat is unavailable."),
            ));
            if let Some(key) = lease.take() {
                kick.subscriptions
                    .release(&kick.api, accounts, workspace, &reader.selection, key)
                    .await;
            }
            tokio::select! {
                _ = closed.changed() => break,
                available = wait_for_listener(&mut status, true, kick.direct.is_some()) => if !available { break }
            }
            messages = messages.resubscribe();
            delivered = false;
            next = Instant::now();
            continue;
        }
        tokio::select! {
            biased;
            _ = closed.changed() => break,
            available = wait_for_listener(&mut status, false, kick.direct.is_some()) => if !available { break },
            _ = sleep_until(next) => {
                // Finish a dispatched subscription request even if the viewer closes.
                // Its receipt tells us whether this installation must release it.
                let result = kick.subscriptions.ensure(&kick.api, accounts, workspace, &reader.selection, broadcaster).await;
                match result {
                    Ok(key) => {
                        if lease.as_ref().is_some_and(|prior| prior != &key)
                            && let Some(old) = lease.take() {
                            kick.subscriptions.release(&kick.api, accounts, workspace, &reader.selection, old).await;
                        }
                        lease = Some(key);
                        if delivered {
                            reader.reception(None);
                        } else {
                            reader.reception(Some("Waiting for Kick to deliver chat to this PC."));
                            needs_status_clear = true;
                        }
                        retry = Duration::from_secs(2);
                        next = Instant::now() + CHECK_INTERVAL;
                    }
                    Err(error) => {
                        reader.reception(Some(&format!("{error} Retrying incoming chat.")));
                        needs_status_clear = true;
                        next = Instant::now() + retry;
                        retry = (retry * 2).min(Duration::from_secs(60));
                    }
                }
            },
            received = messages.recv(), if lease.is_some() => {
                match received {
                    Ok(message) if message.broadcaster.user_id == broadcaster => {
                        delivered = true;
                        if needs_status_clear {
                            reader.reception(None);
                            needs_status_clear = false;
                        }
                        reader.publish(incoming(&message));
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        needs_status_clear = true;
                        reader.reception(Some("Some incoming Kick messages were missed."));
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                    _ => {}
                }
            }
        }
    }
    if let Some(key) = lease {
        kick.subscriptions
            .release(&kick.api, accounts, workspace, &reader.selection, key)
            .await;
    }
}
