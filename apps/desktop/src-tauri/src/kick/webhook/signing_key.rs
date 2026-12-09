use std::time::{Duration, Instant};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use hyper::StatusCode;
use rsa::{Pkcs1v15Sign, RsaPublicKey, pkcs8::DecodePublicKey, traits::PublicKeyParts};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;

const KEY_ENDPOINT: &str = "https://api.kick.com/public/v1/public-key";
const REFRESH_INTERVAL: Duration = Duration::from_secs(3600);
const MIN_FETCH_INTERVAL: Duration = Duration::from_secs(60);

#[derive(Default)]
struct Cache {
    key: Option<(Instant, RsaPublicKey)>,
    last_attempt: Option<Instant>,
}

pub(super) struct SigningKeys {
    endpoint: String,
    cache: Mutex<Cache>,
}

impl SigningKeys {
    pub(super) fn kick() -> Self {
        Self {
            endpoint: KEY_ENDPOINT.into(),
            cache: Mutex::default(),
        }
    }

    #[cfg(test)]
    pub(super) fn testing(endpoint: String) -> Self {
        Self {
            endpoint,
            cache: Mutex::default(),
        }
    }

    async fn fetch(&self) -> Result<RsaPublicKey, StatusCode> {
        #[derive(Deserialize)]
        struct KeyData {
            public_key: String,
        }
        #[derive(Deserialize)]
        struct Response {
            data: KeyData,
        }

        let unavailable = StatusCode::SERVICE_UNAVAILABLE;
        // Kick rotates its key. Only the publisher's configured HTTPS origin can supply it.
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(|_| unavailable)?;
        let mut response = client
            .get(&self.endpoint)
            .send()
            .await
            .map_err(|_| unavailable)?;
        if !response.status().is_success() {
            return Err(unavailable);
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| unavailable)? {
            if bytes.len() + chunk.len() > 16 * 1024 {
                return Err(unavailable);
            }
            bytes.extend_from_slice(&chunk);
        }
        let data: Response = serde_json::from_slice(&bytes).map_err(|_| unavailable)?;
        let key =
            RsaPublicKey::from_public_key_pem(&data.data.public_key).map_err(|_| unavailable)?;
        if !(2048..=4096).contains(&key.n().bits()) {
            return Err(unavailable);
        }
        Ok(key)
    }

    pub(super) async fn verify(
        &self,
        id: &str,
        timestamp: &str,
        body: &[u8],
        signature: &str,
    ) -> Result<(), StatusCode> {
        let forbidden = StatusCode::FORBIDDEN;
        if signature.len() > 684 {
            return Err(forbidden);
        }
        let signature = STANDARD.decode(signature).map_err(|_| forbidden)?;
        if !(256..=512).contains(&signature.len()) {
            return Err(forbidden);
        }
        let digest = Sha256::new()
            .chain_update(id.as_bytes())
            .chain_update(b".")
            .chain_update(timestamp.as_bytes())
            .chain_update(b".")
            .chain_update(body)
            .finalize();
        let verifies = |key: &RsaPublicKey| {
            key.verify(Pkcs1v15Sign::new::<Sha256>(), &digest, &signature)
                .is_ok()
        };

        let mut cache = self.cache.lock().await;
        let fresh = cache
            .key
            .as_ref()
            .filter(|(at, _)| at.elapsed() < REFRESH_INTERVAL);
        if fresh.is_some_and(|(_, key)| verifies(key)) {
            return Ok(());
        }
        // Unknown signatures can prompt a rotation check at most once per minute.
        if cache
            .last_attempt
            .is_some_and(|at| at.elapsed() < MIN_FETCH_INTERVAL)
        {
            return Err(if fresh.is_some() {
                forbidden
            } else {
                StatusCode::SERVICE_UNAVAILABLE
            });
        }
        cache.last_attempt = Some(Instant::now());
        let key = self.fetch().await?;
        let verified = verifies(&key);
        cache.key = Some((Instant::now(), key));
        if verified { Ok(()) } else { Err(forbidden) }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::test_key;
    use super::*;
    use rsa::pkcs8::{EncodePublicKey, LineEnding};

    #[tokio::test]
    async fn a_changed_signature_refreshes_the_cached_publisher_key() {
        let current = test_key();
        let old = RsaPublicKey::new(current.n().clone(), 3u32.into()).unwrap();
        let mut server = mockito::Server::new_async().await;
        let pem = current
            .to_public_key()
            .to_public_key_pem(LineEnding::LF)
            .unwrap();
        let response = server
            .mock("GET", "/key")
            .with_body(serde_json::json!({"data":{"public_key":pem}}).to_string())
            .expect(1)
            .create_async()
            .await;
        let keys = SigningKeys::testing(format!("{}/key", server.url()));
        keys.cache.lock().await.key = Some((Instant::now(), old));
        let signature = current
            .sign(
                Pkcs1v15Sign::new::<Sha256>(),
                &Sha256::digest(b"id.time.body"),
            )
            .unwrap();
        let encoded = STANDARD.encode(signature);

        assert_eq!(keys.verify("id", "time", b"body", &encoded).await, Ok(()));
        assert_eq!(keys.verify("id", "time", b"body", &encoded).await, Ok(()));
        assert_eq!(
            keys.verify("id", "time", b"changed", &encoded).await,
            Err(StatusCode::FORBIDDEN)
        );
        response.assert_async().await;
    }
}
