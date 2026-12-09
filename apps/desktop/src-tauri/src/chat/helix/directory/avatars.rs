use std::collections::HashMap;

use reqwest::Method;
use serde::Serialize;

use super::{DirectoryRead, Helix, HelixError, TwitchUser};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AvatarBatch {
    // An empty map is an authoritative result. A rate-limited lookup has no results yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    avatars: Option<HashMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    retry_at: Option<u64>,
}

impl Helix {
    pub(crate) async fn profile_avatars(
        &self,
        viewer: &str,
        token: &str,
        ids: &[String],
    ) -> Result<AvatarBatch, HelixError> {
        let query: Vec<_> = ids.iter().map(|id| ("id", id)).collect();
        let request = self.request(Method::GET, "users", token).query(&query);
        match self.directory_read::<TwitchUser>(viewer, request).await? {
            DirectoryRead::Available { rows, retry_at } => {
                let avatars = rows
                    .into_iter()
                    .filter(|user| ids.contains(&user.id))
                    .filter_map(|user| {
                        let src = user.profile_image_url?;
                        src.starts_with("https://static-cdn.jtvnw.net/")
                            .then_some((user.id, src))
                    })
                    .collect();
                Ok(AvatarBatch {
                    avatars: Some(avatars),
                    retry_at,
                })
            }
            DirectoryRead::RateLimited(reset) => Ok(AvatarBatch {
                avatars: None,
                retry_at: Some(reset),
            }),
        }
    }
}
