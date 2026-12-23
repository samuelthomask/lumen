use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::types::is_web;
use crate::{AddonUrl, Manifest, Meta, Stream, Subtitle};

const TIMEOUT: Duration = Duration::from_secs(15);
const MAX_SIZE: usize = 16 * 1024 * 1024;

/// Chyba nikdy neobsahuje adresu, protože v ní může být osobní klíč.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("neodpověděl včas")]
    Timeout,
    #[error("nejde se připojit")]
    Offline,
    #[error("server vrátil chybu {0}")]
    Status(u16),
    #[error("odpověď nejde přečíst")]
    Invalid,
}

#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
}

impl Default for Client {
    fn default() -> Self {
        Self::new(TIMEOUT)
    }
}

impl Client {
    pub fn new(timeout: Duration) -> Self {
        let http = reqwest::Client::builder()
            .user_agent("Lumen")
            .timeout(timeout)
            .build()
            .unwrap_or_default();
        Self { http }
    }

    pub async fn manifest(&self, addon: &AddonUrl) -> Result<Manifest, Error> {
        self.get(addon.secret()).await
    }

    pub async fn catalog(
        &self,
        addon: &AddonUrl,
        kind: &str,
        id: &str,
        extra: &[(&str, &str)],
    ) -> Result<Vec<Meta>, Error> {
        self.list(addon.resource("catalog", kind, id, extra), "metas")
            .await
    }

    pub async fn meta(&self, addon: &AddonUrl, kind: &str, id: &str) -> Result<Meta, Error> {
        #[derive(Deserialize)]
        struct Reply {
            meta: Meta,
        }
        Ok(self
            .get::<Reply>(addon.resource("meta", kind, id, &[]))
            .await?
            .meta)
    }

    pub async fn streams(
        &self,
        addon: &AddonUrl,
        kind: &str,
        id: &str,
    ) -> Result<Vec<Stream>, Error> {
        self.list(addon.resource("stream", kind, id, &[]), "streams")
            .await
    }

    pub async fn subtitles(
        &self,
        addon: &AddonUrl,
        kind: &str,
        id: &str,
    ) -> Result<Vec<Subtitle>, Error> {
        let mut list: Vec<Subtitle> = self
            .list(addon.resource("subtitles", kind, id, &[]), "subtitles")
            .await?;
        list.retain(|subtitle| is_web(&subtitle.url));
        Ok(list)
    }

    /// Vadná položka se přeskočí, ostatní zůstanou.
    async fn list<T: DeserializeOwned>(&self, url: String, key: &str) -> Result<Vec<T>, Error> {
        let mut reply: Value = self.get(url).await?;
        match reply.get_mut(key).map(Value::take) {
            Some(Value::Array(items)) => Ok(items
                .into_iter()
                .filter_map(|item| serde_json::from_value(item).ok())
                .collect()),
            Some(Value::Null) | None if reply.is_object() => Ok(Vec::new()),
            _ => Err(Error::Invalid),
        }
    }

    async fn get<T: DeserializeOwned>(&self, url: String) -> Result<T, Error> {
        let mut response = self.http.get(url).send().await.map_err(network)?;
        if !response.status().is_success() {
            return Err(Error::Status(response.status().as_u16()));
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(network)? {
            if body.len() + chunk.len() > MAX_SIZE {
                return Err(Error::Invalid);
            }
            body.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&body).map_err(|_| Error::Invalid)
    }
}

fn network(error: reqwest::Error) -> Error {
    if error.is_timeout() {
        Error::Timeout
    } else {
        Error::Offline
    }
}
