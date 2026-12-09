use std::ops::Range;

use crate::chat::fragments::{MessageFragment, TwitchImage, twitch_emote, twitch_gif};

pub(super) fn irc_fragments(
    body: &str,
    emotes: Option<&str>,
    gifs: Option<&str>,
) -> Option<Vec<MessageFragment>> {
    if emotes.is_none() && gifs.is_none() {
        return Some(vec![MessageFragment::Text { text: body.into() }]);
    }
    // Map inclusive scalar positions in the unwrapped message to UTF-8 byte boundaries.
    let boundaries: Vec<_> = body
        .char_indices()
        .map(|(byte, _)| byte)
        .chain(std::iter::once(body.len()))
        .collect();
    let mut marked = Vec::new();
    for group in emotes.into_iter().flat_map(|tag| tag.split('/')) {
        let (id, occurrences) = group.split_once(':')?;
        for occurrence in occurrences.split(',') {
            let span = byte_range(occurrence, &boundaries)?;
            let part = twitch_emote(&body[span.clone()], id, TwitchImage::Default)?;
            marked.push((span, part));
        }
    }
    for gif in gifs.into_iter().flat_map(|tag| tag.split(',')) {
        let mut fields = gif.splitn(3, '|');
        let span = byte_range(fields.next()?, &boundaries)?;
        let part = twitch_gif(&body[span.clone()], fields.next(), fields.next());
        marked.push((span, part));
    }
    marked.sort_unstable_by_key(|(span, _)| span.start);

    let mut fragments = Vec::new();
    let mut cursor = 0;
    for (span, part) in marked {
        // Overlapping Twitch ranges cannot describe the body unambiguously.
        let gap = body.get(cursor..span.start)?;
        if !gap.is_empty() {
            fragments.push(MessageFragment::Text { text: gap.into() });
        }
        fragments.push(part);
        cursor = span.end;
    }
    if cursor < body.len() {
        fragments.push(MessageFragment::Text {
            text: body[cursor..].into(),
        });
    }
    Some(fragments)
}

fn byte_range(tag: &str, boundaries: &[usize]) -> Option<Range<usize>> {
    let (first, last) = tag.split_once('-')?;
    let start = *boundaries.get(position(first)?)?;
    let end = *boundaries.get(position(last)?.checked_add(1)?)?;
    (start < end).then_some(start..end)
}

fn position(text: &str) -> Option<usize> {
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}
