use chrono::{DateTime, SecondsFormat};
use serde::Serialize;

mod fragments;

use crate::chat::message_style::{MessageHighlight, badge_key, sender_color};
use crate::chat::{
    ChatUpdate, ModerationNotice, NoticeChatter, ReplyParent, fragments::action_body,
};
use fragments::irc_fragments;

pub(super) struct Line<'a> {
    pub command: &'a str,
    pub params: &'a str,
    tags: &'a str,
    prefix: &'a str,
}

#[tauri::command]
pub(crate) fn decode_archived_messages(channel: String, lines: Vec<String>) -> Vec<ChatUpdate> {
    let target = format!("#{channel}");
    lines
        .iter()
        .filter_map(|raw| {
            let line = Line::parse(raw)?;
            if line.command != "PRIVMSG" || line.target() != target {
                return None;
            }
            line.chat_update(line.tag("room-id").unwrap_or_default())
        })
        .collect()
}

#[derive(Serialize)]
pub(crate) struct HistoricalLine {
    update: ChatUpdate,
    deleted: bool,
}

#[tauri::command]
pub(crate) fn decode_recent_messages(
    channel: String,
    broadcaster_id: String,
    lines: Vec<String>,
) -> Vec<HistoricalLine> {
    let target = format!("#{channel}");
    lines
        .iter()
        .filter_map(|raw| {
            let line = Line::parse(raw)?;
            if line.target() != target {
                return None;
            }
            let update = match line.chat_update(&broadcaster_id)? {
                update @ (ChatUpdate::Message { .. } | ChatUpdate::Notice { .. }) => update,
                ChatUpdate::ClearSender {
                    event_id,
                    sender_id,
                    timestamp,
                    notice: Some(notice),
                } => ChatUpdate::Notice {
                    id: format!("moderation:{event_id}"),
                    text: notice.text,
                    timestamp,
                    notice: None,
                    notice_chatters: NoticeChatter::new(
                        Some(&sender_id),
                        Some(&notice.name),
                        notice.login.as_deref(),
                    )
                    .map(|mut chatter| {
                        chatter.starts_notice = Some(true);
                        chatter
                    })
                    .into_iter()
                    .collect(),
                },
                ChatUpdate::Clear {
                    event_id,
                    timestamp,
                } => ChatUpdate::Notice {
                    id: format!("moderation:{event_id}"),
                    text: "Chat was cleared by a moderator.".into(),
                    timestamp,
                    notice: None,
                    notice_chatters: Vec::new(),
                },
                _ => return None,
            };
            Some(HistoricalLine {
                update,
                deleted: line.tag("rm-deleted") == Some("1"),
            })
        })
        .collect()
}

impl<'a> Line<'a> {
    pub fn parse(raw: &'a str) -> Option<Self> {
        let (tags, rest) = match raw.strip_prefix('@') {
            Some(tagged) => tagged.split_once(' ')?,
            None => ("", raw),
        };
        let (prefix, rest) = match rest.trim_start().strip_prefix(':') {
            Some(prefixed) => prefixed.split_once(' ')?,
            None => ("", rest),
        };
        let rest = rest.trim_start();
        let (command, params) = rest.split_once(' ').unwrap_or((rest, ""));
        Some(Self {
            tags,
            prefix,
            command,
            params: params.trim_start(),
        })
    }

    pub fn target(&self) -> &str {
        self.params.split(' ').next().unwrap_or_default()
    }

    pub fn tag(&self, key: &str) -> Option<&str> {
        self.tags
            .split(';')
            .filter_map(|field| field.split_once('='))
            .find(|(name, _)| *name == key)
            .map(|(_, value)| value)
            .filter(|value| !value.is_empty())
    }

    pub fn denies(&self, channel: &str) -> bool {
        (self.target() == "*" || self.target() == channel)
            && matches!(
                self.tag("msg-id"),
                Some(
                    "msg_banned"
                        | "msg_channel_suspended"
                        | "msg_room_not_found"
                        | "no_permission"
                        | "tos_ban"
                )
            )
    }

    pub fn chat_update(&self, room: &str) -> Option<ChatUpdate> {
        if self.tag("room-id").is_some_and(|id| id != room) {
            return None;
        }
        let text = self
            .params
            .split_once(' ')
            .map(|(_, rest)| rest.trim_start_matches(' '))
            .filter(|rest| !rest.is_empty())
            .map(|rest| rest.strip_prefix(':').unwrap_or(rest));
        match self.command {
            "PRIVMSG" | "USERNOTICE" => {
                let raw_body = text.unwrap_or_default();
                let body = action_body(raw_body);
                let notice = self.tag("system-msg").map(unescape_tag).or_else(|| {
                    (self.command == "USERNOTICE"
                        && (self.tag("msg-id") == Some("announcement")
                            || self.tag("source-msg-id") == Some("announcement")))
                    .then(|| "Announcement".into())
                });
                let sender_id = self.tag("user-id");
                let login = self
                    .tag("login")
                    .or_else(|| self.prefix.split_once('!').map(|(nick, _)| nick));
                let sender_name = self
                    .tag("display-name")
                    .map(unescape_tag)
                    .or_else(|| login.map(str::to_owned));
                let mut notice_chatters = if notice.is_some() && self.command == "USERNOTICE" {
                    self.notice_participants()
                } else {
                    Vec::new()
                };
                if self.command == "USERNOTICE" && (body.is_empty() || sender_id.is_none()) {
                    if notice.is_some()
                        && self.tag("msg-id") != Some("anonsubgift")
                        && !login
                            .is_some_and(|login| login.eq_ignore_ascii_case("ananonymousgifter"))
                    {
                        notice_chatters.extend(NoticeChatter::new(
                            sender_id,
                            sender_name.as_deref(),
                            login,
                        ));
                    }
                    return ChatUpdate::system_notice(
                        self.tag("id")?.into(),
                        notice,
                        body,
                        self.timestamp()?,
                        notice_chatters,
                    );
                }
                Some(ChatUpdate::Message {
                    id: self.tag("id")?.into(),
                    sender_id: sender_id?.into(),
                    sender_name: sender_name?,
                    sender_login: login.map(str::to_owned),
                    mentioned_user_ids: Vec::new(),
                    sender_color: sender_color(self.tag("color")),
                    action: body != raw_body,
                    badges: self
                        .tag("badges")
                        .unwrap_or_default()
                        .split(',')
                        .filter_map(|value| value.split_once('/'))
                        .filter_map(|(set, version)| badge_key(set, version))
                        .collect(),
                    highlight: match (self.tag("msg-id"), self.tag("first-msg")) {
                        (Some("highlighted-message"), _) => Some(MessageHighlight::ChannelPoints),
                        (_, Some("1")) => Some(MessageHighlight::FirstMessage),
                        _ => None,
                    },
                    text: body.into(),
                    notice,
                    notice_chatters,
                    reply_parent: self.reply_parent(),
                    fragments: irc_fragments(
                        body,
                        self.tag("emotes"),
                        self.tag("gifs").map(unescape_tag).as_deref(),
                    ),
                    timestamp: self.timestamp()?,
                })
            }
            "CLEARMSG" => {
                let id = self.tag("target-msg-id")?;
                Some(ChatUpdate::Delete {
                    event_id: format!("delete:{id}"),
                    id: id.into(),
                })
            }
            "CLEARCHAT" => {
                let timestamp = self.timestamp()?;
                if let Some(sender_id) = self.tag("target-user-id") {
                    Some(ChatUpdate::ClearSender {
                        event_id: format!("clear:{room}:{sender_id}:{timestamp}"),
                        sender_id: sender_id.into(),
                        timestamp,
                        notice: text.map(|name| ModerationNotice {
                            banned: self.tag("ban-duration").is_none(),
                            text: match self
                                .tag("ban-duration")
                                .and_then(|value| value.parse::<u64>().ok())
                            {
                                Some(seconds) => {
                                    let duration = timeout_duration(seconds);
                                    format!("{name} has been timed out for {duration}.")
                                }
                                None => format!("{name} has been banned."),
                            },
                            exact: true,
                            name: name.into(),
                            login: Some(name.into()),
                        }),
                    })
                } else if text.is_none() {
                    Some(ChatUpdate::Clear {
                        event_id: format!("clear:{room}:{timestamp}"),
                        timestamp,
                    })
                } else {
                    // A clear naming a chatter without their ID must never clear the room.
                    None
                }
            }
            _ => None,
        }
    }

    fn notice_participants(&self) -> Vec<NoticeChatter> {
        let (id, name, login) = match self.tag("msg-id") {
            Some("subgift" | "anonsubgift") => (
                self.tag("msg-param-recipient-id"),
                self.tag("msg-param-recipient-display-name"),
                self.tag("msg-param-recipient-user-name")
                    .or_else(|| self.tag("msg-param-recipient-name")),
            ),
            Some("raid") => (
                self.tag("user-id"),
                self.tag("msg-param-displayName"),
                self.tag("msg-param-login"),
            ),
            Some("giftpaidupgrade") => (
                None,
                self.tag("msg-param-sender-name"),
                self.tag("msg-param-sender-login"),
            ),
            _ => return Vec::new(),
        };
        let name = name.map(unescape_tag);
        NoticeChatter::new(id, name.as_deref(), login)
            .into_iter()
            .collect()
    }

    fn reply_parent(&self) -> Option<ReplyParent> {
        Some(ReplyParent {
            id: self.tag("reply-parent-msg-id")?.into(),
            thread_id: self.tag("reply-thread-parent-msg-id").map(str::to_owned),
            sender_id: self.tag("reply-parent-user-id").map(str::to_owned),
            sender_name: unescape_tag(
                self.tag("reply-parent-display-name")
                    .or_else(|| self.tag("reply-parent-user-login"))?,
            ),
            text: unescape_tag(self.tag("reply-parent-msg-body")?),
        })
    }

    fn timestamp(&self) -> Option<String> {
        let milliseconds = self
            .tag("tmi-sent-ts")
            .or_else(|| self.tag("rm-received-ts"))?
            .parse()
            .ok()?;
        Some(
            DateTime::from_timestamp_millis(milliseconds)?
                .to_rfc3339_opts(SecondsFormat::Millis, true),
        )
    }
}

fn timeout_duration(mut seconds: u64) -> String {
    let mut parts = Vec::new();
    for (unit, suffix) in [(86400, "d"), (3600, "h"), (60, "m"), (1, "s")] {
        let value = seconds / unit;
        seconds %= unit;
        if value > 0 {
            parts.push(format!("{value}{suffix}"));
        }
    }
    if parts.is_empty() {
        return "0s".into();
    }
    parts.join(" ")
}

fn unescape_tag(value: &str) -> String {
    let mut text = String::with_capacity(value.len());
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            text.push(character);
        } else if let Some(escaped) = characters.next() {
            text.push(match escaped {
                's' => ' ',
                ':' => ';',
                'r' => '\r',
                'n' => '\n',
                other => other,
            });
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn announcements_keep_their_notice_body_and_emotes_without_system_text() {
        for tags in [
            "msg-id=announcement",
            "msg-id=sharedchatnotice;source-msg-id=announcement",
        ] {
            let raw = format!(
                "@id=announcement;room-id=19;user-id=8;display-name=Creek;system-msg=;emotes=25:6-10;tmi-sent-ts=1000;{tags} :creek!c@c USERNOTICE #pond :Hello Kappa"
            );
            let update = Line::parse(&raw).unwrap().chat_update("19").unwrap();
            let value = serde_json::to_value(update).unwrap();
            assert_eq!(value["notice"], "Announcement");
            assert_eq!(value["text"], "Hello Kappa");
            assert_eq!(value["fragments"][1]["kind"], "emote");
        }
    }

    #[test]
    fn reads_watch_streaks_and_timeout_details_from_public_irc() {
        let streak = Line::parse(r"@room-id=42;user-id=8;display-name=Creek;login=creek;id=watch;tmi-sent-ts=1000;system-msg=Creek\swatched\s90\sconsecutive\sstreams! :tmi.twitch.tv USERNOTICE #pond :Hello all").unwrap();
        assert!(matches!(
            streak.chat_update("42"),
            Some(ChatUpdate::Message { notice: Some(notice), text, .. })
                if notice == "Creek watched 90 consecutive streams!" && text == "Hello all"
        ));
        let timeout = Line::parse("@room-id=42;target-user-id=8;ban-duration=111661;tmi-sent-ts=2000 :tmi.twitch.tv CLEARCHAT #pond :creek").unwrap();
        assert!(matches!(
            timeout.chat_update("42"),
            Some(ChatUpdate::ClearSender { notice: Some(ModerationNotice { text, exact: true, name, login, .. }), .. })
                if text == "creek has been timed out for 1d 7h 1m 1s."
                    && name == "creek"
                    && login.as_deref() == Some("creek")
        ));
    }

    #[test]
    fn public_notices_supply_the_gifter_recipient_and_raider_identities() {
        let gift = Line::parse(r"@id=gift;login=creek;display-name=Creek;user-id=8;msg-id=subgift;msg-param-recipient-display-name=Brook;msg-param-recipient-id=9;msg-param-recipient-name=brook;system-msg=Creek\sgifted\sa\ssub\sto\sBrook!;tmi-sent-ts=2000 :tmi.twitch.tv USERNOTICE #pond").unwrap();
        let raid = Line::parse(r"@id=raid;user-id=8;msg-id=raid;msg-param-displayName=Creek;msg-param-login=creek;system-msg=30\sraiders\sfrom\sCreek\sjoined!;tmi-sent-ts=3000 :tmi.twitch.tv USERNOTICE #pond").unwrap();
        let creek = NoticeChatter::new(Some("8"), Some("Creek"), Some("creek")).unwrap();
        let brook = NoticeChatter::new(Some("9"), Some("Brook"), Some("brook")).unwrap();

        assert!(
            matches!(gift.chat_update("42"), Some(ChatUpdate::Notice { text, notice_chatters, .. })
            if text == "Creek gifted a sub to Brook!" && notice_chatters == [brook, creek.clone()])
        );
        assert!(
            matches!(raid.chat_update("42"), Some(ChatUpdate::Notice { text, notice_chatters, .. })
            if text == "30 raiders from Creek joined!" && notice_chatters == [creek])
        );
    }

    #[test]
    fn recent_history_preserves_the_same_first_message_marker_as_live_irc() {
        let history = decode_recent_messages(
            "pond".into(),
            "42".into(),
            vec!["@room-id=42;id=first;user-id=8;display-name=Creek;tmi-sent-ts=1000;first-msg=1 :creek!c PRIVMSG #pond :Hello".into()],
        );
        assert_eq!(history.len(), 1);
        assert!(matches!(
            history[0].update,
            ChatUpdate::Message {
                highlight: Some(MessageHighlight::FirstMessage),
                ..
            }
        ));
    }

    #[test]
    fn replays_only_the_requested_room_and_preserves_deleted_status() {
        let raw = "@room-id=42;id=first;user-id=8;display-name=Creek;tmi-sent-ts=1000;rm-deleted=1 :creek!c PRIVMSG #pond :Earlier";
        let history = decode_recent_messages(
            "pond".into(),
            "42".into(),
            vec![
                raw.into(),
                raw.replace("room-id=42", "room-id=43"),
                raw.replace("#pond", "#fern"),
                "@room-id=42;target-user-id=9;tmi-sent-ts=2000 :tmi.twitch.tv CLEARCHAT #pond :banned".into(),
                "@room-id=42;target-user-id=8;ban-duration=111600;tmi-sent-ts=3000 :tmi.twitch.tv CLEARCHAT #pond :creek".into(),
            ],
        );
        assert_eq!(history.len(), 3);
        assert!(history[0].deleted);
        assert!(
            matches!(&history[0].update, ChatUpdate::Message { id, text, .. } if id == "first" && text == "Earlier")
        );
        assert!(matches!(
            &history[1].update, ChatUpdate::Notice { text, notice_chatters, .. }
                if text == "banned has been banned."
                    && notice_chatters.first().is_some_and(|chatter| chatter.starts_notice == Some(true))
        ));
        assert!(matches!(
            &history[2].update, ChatUpdate::Notice { text, .. }
                if text == "creek has been timed out for 1d 7h."
        ));
    }

    #[test]
    fn decodes_public_archive_chat_with_the_live_message_format() {
        let sample: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/archived-message.json"
        ))
        .unwrap();
        let raw = sample["raw"].as_str().unwrap();
        let messages = decode_archived_messages(
            "pond".into(),
            vec![
                raw.into(),
                raw.replace("#pond", "#fern"),
                ":tmi.twitch.tv CLEARCHAT #pond".into(),
            ],
        );
        assert_eq!(
            serde_json::to_value(messages).unwrap(),
            serde_json::json!([sample["decoded"]])
        );
    }
}
