use serde::Serialize;

// Twitch IRC uses set/version pairs. Normalize EventSub and Helix to the same key.
pub(super) fn badge_key(set: &str, version: &str) -> Option<String> {
    if [set, version]
        .iter()
        .any(|part| part.trim().is_empty() || part.contains('/'))
    {
        return None;
    }
    Some(format!("{set}/{version}"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum MessageHighlight {
    FirstMessage,
    ChannelPoints,
}

pub(crate) fn sender_color(value: Option<&str>) -> Option<String> {
    let value = value?;
    let digits = value.strip_prefix('#')?;
    (digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| value.to_owned())
}
