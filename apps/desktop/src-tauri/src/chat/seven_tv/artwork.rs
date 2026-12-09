use crate::chat::public_emotes::{Artwork, Catalogue, image_srcset};
use serde::Deserialize;
use url::Url;

const SET_ENTRY_ZERO_WIDTH: i32 = 1;
const EMOTE_DEFAULT_ZERO_WIDTH: i32 = 1 << 8;
// The compact source also serves as a fallback if a responsive image fails.
const INLINE_SOURCE_HEIGHT: u32 = 28;

#[derive(Deserialize)]
pub(super) struct EmoteSet {
    pub(super) id: String,
    emotes: Option<Vec<Entry>>,
    emote_count: Option<usize>,
    immutable: Option<bool>,
}

#[derive(Deserialize)]
struct Entry {
    id: String,
    name: String,
    flags: Option<i32>,
    data: Option<Emote>,
}

#[derive(Deserialize)]
struct Emote {
    flags: Option<i32>,
    #[serde(default)]
    state: Vec<String>,
    host: Option<ImageHost>,
}

#[derive(Deserialize)]
struct ImageHost {
    #[serde(default)]
    url: String,
    files: Option<Vec<ImageFile>>,
}

#[derive(Deserialize)]
struct ImageFile {
    name: String,
    format: String,
    width: u32,
    height: u32,
    frame_count: Option<u32>,
}

impl EmoteSet {
    pub(super) fn from_presence(id: String, fields: &[serde_json::Value]) -> Self {
        let emotes = fields
            .iter()
            .take(512)
            .filter(|field| field["key"] == "emotes")
            .filter_map(|field| Entry::deserialize(&field["value"]).ok())
            .collect();
        Self {
            id,
            emotes: Some(emotes),
            emote_count: None,
            immutable: None,
        }
    }

    pub(super) fn personal_catalogue(mut self) -> Catalogue {
        if let Some(entries) = &mut self.emotes {
            entries.retain(|entry| {
                entry.data.as_ref().is_some_and(|data| {
                    data.state.iter().any(|flag| flag == "PERSONAL")
                        && !data.state.iter().any(|flag| flag == "NO_PERSONAL")
                })
            });
        }
        self.catalogue()
    }

    pub(super) fn is_complete(&self) -> bool {
        // Full empty sets omit emotes. The partial set model also omits immutable.
        let entries = self.emotes.as_deref().unwrap_or_default();
        (self.emotes.is_some() || self.immutable.is_some())
            && self.emote_count.is_none_or(|count| count == entries.len())
            && entries.iter().all(|entry| {
                entry
                    .data
                    .as_ref()
                    .and_then(|data| data.host.as_ref())
                    .is_some_and(|host| host.files.is_some())
            })
    }

    pub(super) fn catalogue(self) -> Catalogue {
        self.emotes
            .unwrap_or_default()
            .into_iter()
            .map(|entry| {
                let art = entry.data.and_then(|data| {
                    // An alias can explicitly enable or clear the artwork's default.
                    let zero_width = match entry.flags {
                        Some(flags) => flags & SET_ENTRY_ZERO_WIDTH != 0,
                        None => data.flags.unwrap_or_default() & EMOTE_DEFAULT_ZERO_WIDTH != 0,
                    };
                    data.host?.artwork(entry.id, zero_width)
                });
                (entry.name, art)
            })
            .collect()
    }
}

impl ImageHost {
    fn artwork(self, id: String, zero_width: bool) -> Option<Artwork> {
        let host = if self.url.starts_with("//") {
            Url::parse(&format!("https:{}", self.url))
        } else {
            Url::parse(&self.url)
        }
        .ok()?;
        if host.origin().ascii_serialization() != "https://cdn.7tv.app"
            || !host.username().is_empty()
            || host.password().is_some()
            || host.query().is_some()
            || host.fragment().is_some()
        {
            return None;
        }
        let files = self.files?;
        let mut variants: Vec<_> = files
            .iter()
            .filter_map(|file| Some((file.preference()?, file)))
            .collect();
        let &(preferred, file) = variants.iter().min_by_key(|(rank, _)| *rank)?;
        let &(_, largest) = variants.iter().min_by_key(|(rank, file)| {
            (
                rank.still_or_unknown,
                std::cmp::Reverse(u64::from(file.width) * u64::from(file.height)),
                rank.format_rank,
            )
        })?;
        let image = |name: &str| -> Option<String> {
            let mut url = host.clone();
            url.path_segments_mut().ok()?.pop_if_empty().push(name);
            Some(url.into())
        };
        variants.retain(|(rank, candidate)| {
            // Allow a pixel of rounding when the provider resizes the same artwork.
            let expected = u64::from(file.width) * u64::from(candidate.height);
            let actual = u64::from(candidate.width) * u64::from(file.height);
            rank.still_or_unknown == preferred.still_or_unknown
                && actual.abs_diff(expected) <= u64::from(file.height.max(candidate.height))
        });
        variants.sort_by_key(|(rank, candidate)| (candidate.width, rank.format_rank));
        variants.dedup_by_key(|(_, candidate)| candidate.width);
        Some(Artwork {
            id,
            src: image(&file.name)?,
            srcset: image_srcset(
                variants
                    .into_iter()
                    .filter_map(|(_, candidate)| Some((image(&candidate.name)?, candidate.width))),
            ),
            preview_src: if largest.name == file.name {
                None
            } else {
                image(&largest.name)
            },
            width: file.width,
            height: file.height,
            zero_width,
            hidden: false,
            fallback_src: None,
        })
    }
}

// The first differing field decides which file to display.
#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
struct FilePreference {
    still_or_unknown: bool,
    format_rank: usize,
    needs_upscaling: bool,
    height_difference: u32,
}

impl ImageFile {
    fn preference(&self) -> Option<FilePreference> {
        if self.width == 0
            || self.height == 0
            || matches!(self.name.as_str(), "" | "." | "..")
            || self.name.contains(['/', '\\'])
        {
            return None;
        }
        let format_rank = ["WEBP", "AVIF", "GIF", "PNG"]
            .iter()
            .position(|format| self.format.eq_ignore_ascii_case(format))?;
        Some(FilePreference {
            still_or_unknown: self.frame_count.unwrap_or(1) <= 1,
            format_rank,
            needs_upscaling: self.height < INLINE_SOURCE_HEIGHT,
            height_difference: self.height.abs_diff(INLINE_SOURCE_HEIGHT),
        })
    }
}
