use reqwest::{Method, StatusCode};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Helix, HelixError, response_data};

#[derive(Deserialize)]
struct Subscription {
    id: String,
    status: String,
}

struct Target<'a> {
    broadcaster: &'a str,
    viewer: &'a str,
    session: &'a str,
    topic: &'a str,
}

#[derive(Deserialize)]
struct Page {
    data: Vec<Value>,
    #[serde(default)]
    pagination: Pagination,
}

#[derive(Default, Deserialize)]
struct Pagination {
    cursor: Option<String>,
}

impl Target<'_> {
    fn condition(&self) -> Value {
        if self.topic == crate::chat::whispers::TOPIC {
            return json!({ "user_id": self.viewer });
        }
        if self.topic == crate::chat::socket::STREAM_ONLINE {
            return json!({ "broadcaster_user_id": self.broadcaster });
        }
        json!({ "broadcaster_user_id": self.broadcaster, "user_id": self.viewer })
    }

    fn matches(&self, row: &Value) -> bool {
        row["status"] == "enabled"
            && row["version"] == "1"
            && row["type"] == self.topic
            && row["condition"] == self.condition()
            && row["transport"]["method"] == "websocket"
            && row["transport"]["session_id"] == self.session
    }

    async fn find(
        &self,
        helix: &Helix,
        token: &str,
        id: Option<&str>,
    ) -> Result<Option<String>, HelixError> {
        // A user token lists only that viewer's subscriptions for this client. Other
        // Twigchat instances can still be present, so verify the transport and condition.
        let user = if self.topic == crate::chat::whispers::TOPIC {
            self.viewer
        } else {
            self.broadcaster
        };
        let filter = id.map_or(("user_id", user), |id| ("subscription_id", id));
        let mut cursor = None;
        loop {
            let mut request = helix
                .request(Method::GET, "eventsub/subscriptions", token)
                .query(&[filter]);
            if let Some(after) = &cursor {
                request = request.query(&[("after", after)]);
            }
            let response = request.send().await.map_err(|_| HelixError::Temporary)?;
            if response.status() != StatusCode::OK {
                return Err(HelixError::from_status(response.status()));
            }
            let page: Page = response.json().await.map_err(|_| HelixError::Temporary)?;
            for row in page.data {
                if self.matches(&row)
                    && let Some(found) = row["id"].as_str().filter(|value| !value.is_empty())
                    && id.is_none_or(|expected| expected == found)
                {
                    return Ok(Some(found.into()));
                }
            }
            if id.is_some() || page.pagination.cursor.is_none() {
                return Ok(None);
            }
            if page.pagination.cursor == cursor {
                return Err(HelixError::Temporary);
            }
            cursor = page.pagination.cursor;
        }
    }
}

impl Helix {
    pub(crate) async fn find_unconfirmed_subscription(
        &self,
        token: &str,
        broadcaster: &str,
        viewer: &str,
        session: &str,
        topic: &str,
    ) -> Result<Option<String>, HelixError> {
        Target {
            broadcaster,
            viewer,
            session,
            topic,
        }
        .find(self, token, None)
        .await
    }

    pub(crate) async fn subscribe(
        &self,
        token: &str,
        broadcaster: &str,
        viewer: &str,
        session: &str,
        topic: &str,
    ) -> Result<String, HelixError> {
        let target = Target {
            broadcaster,
            viewer,
            session,
            topic,
        };
        let payload = json!({
            "type": topic, "version": "1", "condition": target.condition(),
            "transport": {"method": "websocket", "session_id": session}
        });
        // Replacing a duplicate gives the new membership a fresh subscription
        // ID, so it cannot receive an old membership's delayed notifications.
        let mut replaced = false;
        loop {
            let response = self
                .request(Method::POST, "eventsub/subscriptions", token)
                .json(&payload)
                .send()
                .await
                .map_err(|_| HelixError::UnconfirmedCreate)?;
            match response.status() {
                StatusCode::CONFLICT => {
                    let error: Value = response.json().await.unwrap_or(Value::Null);
                    let hint = error["message"].as_str().and_then(subscription_id_in);
                    let existing = target
                        .find(self, token, hint)
                        .await
                        .map_err(|_| HelixError::UnconfirmedCreate)?
                        .ok_or(HelixError::ConflictingSubscription)?;
                    self.unsubscribe(token, &existing)
                        .await
                        .map_err(|_| HelixError::UnconfirmedCreate)?;
                    if replaced {
                        return Err(HelixError::ConflictingSubscription);
                    }
                    replaced = true;
                }
                StatusCode::ACCEPTED => {
                    let records = response_data::<Subscription>(response, StatusCode::ACCEPTED)
                        .await
                        .map_err(|_| HelixError::UnconfirmedCreate)?;
                    return records
                        .into_iter()
                        .find(|sub| sub.status == "enabled" && !sub.id.is_empty())
                        .map(|sub| sub.id)
                        .ok_or(HelixError::UnconfirmedCreate);
                }
                StatusCode::BAD_REQUEST
                    if self.users(token, ("id", broadcaster)).await?.is_empty() =>
                {
                    return Err(HelixError::MissingBroadcaster);
                }
                status if status.is_server_error() => return Err(HelixError::UnconfirmedCreate),
                status => return Err(HelixError::from_status(status)),
            }
        }
    }

    pub(crate) async fn unsubscribe(&self, token: &str, id: &str) -> Result<(), HelixError> {
        let response = self
            .request(Method::DELETE, "eventsub/subscriptions", token)
            .query(&[("id", id)])
            .send()
            .await
            .map_err(|_| HelixError::Temporary)?;
        match response.status() {
            StatusCode::NO_CONTENT | StatusCode::NOT_FOUND => Ok(()),
            status => Err(HelixError::from_status(status)),
        }
    }
}

// Twitch includes the existing ID in the 409 message but does not specify its prose.
// Unrecognized formats use the paged lookup by broadcaster instead.
fn subscription_id_in(message: &str) -> Option<&str> {
    message
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .find(|word| {
            word.len() == 36
                && word.bytes().enumerate().all(|(i, byte)| {
                    if matches!(i, 8 | 13 | 18 | 23) {
                        byte == b'-'
                    } else {
                        byte.is_ascii_hexdigit()
                    }
                })
        })
}
