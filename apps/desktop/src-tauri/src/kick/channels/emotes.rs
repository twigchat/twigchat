use std::{collections::BTreeMap, time::Duration};

use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::State;
use url::Url;

use super::{KickChannels, directory::valid_slug};

#[derive(Serialize)]
pub(crate) struct Artwork {
    id: String,
    src: String,
}

#[derive(Deserialize)]
struct Set {
    id: Value,
    #[serde(default)]
    emotes: Value,
}

#[derive(Deserialize)]
struct Emote {
    id: u64,
    name: String,
    subscribers_only: bool,
}

pub(super) fn native_artwork_url(id: &str) -> String {
    format!("https://files.kick.com/emotes/{id}/fullsize")
}

#[tauri::command]
pub(crate) async fn get_kick_default_emotes(
    kick: State<'_, KickChannels>,
    login: String,
) -> Result<BTreeMap<String, Artwork>, String> {
    if !valid_slug(&login) {
        return Err("Invalid Kick channel name.".into());
    }
    let url = Url::parse(&format!("https://kick.com/emotes/{login}")).expect("Kick emote URL");
    let sets = read_sets(&kick.api.http, url)
        .await
        .map_err(|_| "Couldn't load Kick emotes.")?;
    default_artwork(sets).ok_or_else(|| "Kick didn't return its default emotes.".into())
}

async fn read_sets(http: &Client, url: Url) -> reqwest::Result<Vec<Set>> {
    http.get(url)
        .header(reqwest::header::ACCEPT, "application/json")
        .timeout(Duration::from_millis(2500))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await
}

fn default_artwork(mut sets: Vec<Set>) -> Option<BTreeMap<String, Artwork>> {
    let global = sets.iter().position(|set| set.id == "Global")?;
    let mut emotes: Vec<Emote> = serde_json::from_value(sets.swap_remove(global).emotes).ok()?;
    let emoji = sets.into_iter().find(|set| set.id == "Emoji")?;
    emotes.extend(serde_json::from_value::<Vec<Emote>>(emoji.emotes).ok()?);
    Some(
        emotes
            .into_iter()
            .filter(|emote| {
                !emote.subscribers_only
                    && emote.id != 0
                    && !emote.name.is_empty()
                    && !emote.name.contains(['[', ']', ':'])
                    && !emote.name.contains(char::is_whitespace)
            })
            .map(|emote| {
                let id = emote.id.to_string();
                let src = native_artwork_url(&id);
                (emote.name, Artwork { id, src })
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use mockito::{Matcher, Server};

    #[tokio::test]
    async fn anonymous_lookup_uses_public_entries_from_the_global_and_emoji_sets() {
        let mut server = Server::new_async().await;
        let request = server
            .mock("GET", "/emotes/test-pond")
            .match_header("accept", "application/json")
            .match_header("authorization", Matcher::Missing)
            .match_header("cookie", Matcher::Missing)
            .with_body(
                r#"[
                {"id":99,"emotes":[{"id":1,"name":"ChannelWave","subscribers_only":false}]},
                {"id":"Emoji","emotes":[{"id":2,"name":"EmojiWave","subscribers_only":false}]},
                {"id":"Global","emotes":[
                    {"id":42,"name":"PondWave","subscribers_only":false},
                    {"id":3,"name":"SubWave","subscribers_only":true},
                    {"id":4,"name":"Bad]Name","subscribers_only":false}
                ]}
            ]"#,
            )
            .create_async()
            .await;
        let url = format!("{}/emotes/test-pond", server.url())
            .parse()
            .unwrap();
        let sets = read_sets(&Client::new(), url).await.unwrap();
        let catalogue = default_artwork(sets).unwrap();
        assert_eq!(catalogue.len(), 2);
        assert_eq!(catalogue["EmojiWave"].id, "2");
        assert_eq!(catalogue["PondWave"].id, "42");
        assert_eq!(
            catalogue["PondWave"].src,
            "https://files.kick.com/emotes/42/fullsize"
        );
        request.assert_async().await;
    }
}
