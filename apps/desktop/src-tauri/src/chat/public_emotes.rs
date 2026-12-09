use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use reqwest::{Client, Response, StatusCode};
use serde::Serialize;
use url::Url;

// An enabled alias can shadow a global name even when its artwork is unavailable.
pub(crate) type Catalogue = BTreeMap<String, Option<Artwork>>;

#[derive(Clone, Serialize)]
pub(crate) struct Artwork {
    pub(super) id: String,
    pub(super) src: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(super) srcset: String,
    #[serde(rename = "previewSrc", skip_serializing_if = "Option::is_none")]
    pub(super) preview_src: Option<String>,
    #[serde(rename = "fallbackSrc", skip_serializing_if = "Option::is_none")]
    pub(super) fallback_src: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(super) hidden: bool,
    pub(super) width: u32,
    pub(super) height: u32,
    #[serde(rename = "zeroWidth", skip_serializing_if = "std::ops::Not::not")]
    pub(super) zero_width: bool,
}

pub(super) fn image_srcset(images: impl IntoIterator<Item = (String, u32)>) -> String {
    let candidates: Vec<_> = images
        .into_iter()
        .map(|(url, width)| format!("{url} {width}w"))
        .collect();
    if candidates.len() > 1 {
        candidates.join(", ")
    } else {
        String::new()
    }
}

pub(super) struct CatalogueEndpoint {
    base: Url,
    global_path: &'static str,
    room_path: &'static str,
    unavailable: &'static str,
    retry_at: AtomicU64,
}

impl CatalogueEndpoint {
    pub(super) fn new(
        base: Url,
        global_path: &'static str,
        room_path: &'static str,
        unavailable: &'static str,
    ) -> Self {
        Self {
            base,
            global_path,
            room_path,
            unavailable,
            retry_at: AtomicU64::new(0),
        }
    }

    pub(super) async fn get(
        &self,
        http: &Client,
        broadcaster: Option<&str>,
    ) -> Result<Option<Response>, &'static str> {
        let path = match broadcaster {
            None => self.global_path.to_owned(),
            Some(id) if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) => {
                format!("{}/{id}", self.room_path)
            }
            Some(_) => return Err(self.unavailable),
        };
        if self.retry_at.load(Ordering::Relaxed) > now_ms() {
            return Err(self.unavailable);
        }
        let response = http
            .get(self.base.join(&path).expect("public emote API path"))
            .send()
            .await
            .map_err(|_| self.unavailable)?;
        if response.status() == StatusCode::NOT_FOUND && broadcaster.is_some() {
            return Ok(None);
        }
        if !response.status().is_success() {
            if let Some(deadline) = response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|h| h.to_str().ok())
                .and_then(retry_deadline)
            {
                self.retry_at.fetch_max(deadline, Ordering::Relaxed);
            }
            return Err(self.unavailable);
        }
        Ok(Some(response))
    }
}

pub(super) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub(super) fn retry_deadline(value: &str) -> Option<u64> {
    if let Ok(seconds) = value.parse::<u64>() {
        return Some(now_ms().saturating_add(seconds.saturating_mul(1000)));
    }
    chrono::DateTime::parse_from_rfc2822(value)
        .ok()?
        .timestamp_millis()
        .try_into()
        .ok()
}
