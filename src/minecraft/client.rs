use std::time::Duration;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use bytes::Bytes;
use reqwest::{Response, StatusCode};
use serde::{Deserialize, de::DeserializeOwned};
use tracing::debug;
use uuid::Uuid;

use crate::{config::MojangConfig, skin::SkinModel};

const MAX_TEXTURE_BYTES: usize = 2 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct MojangProfile {
    pub id: String,
    pub name: String,
    pub model: SkinModel,
    pub skin_url: Option<String>,
    pub cape_url: Option<String>,
    pub timestamp: Option<i64>,
}

#[derive(Debug, thiserror::Error)]
pub enum MojangError {
    #[error("http request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("unexpected status {status} from {url}")]
    Status { status: StatusCode, url: String },
    #[error("invalid Mojang payload: {0}")]
    Payload(String),
    #[error("texture exceeds size limit")]
    TextureTooLarge,
}

pub struct MojangClient {
    http: reqwest::Client,
    config: MojangConfig,
}

impl MojangClient {
    pub fn new(config: MojangConfig) -> Result<Self, MojangError> {
        let http = reqwest::Client::builder()
            .user_agent(config.user_agent.clone())
            .timeout(config.timeout)
            .connect_timeout(config.connect_timeout)
            .pool_idle_timeout(Duration::from_secs(90))
            .pool_max_idle_per_host(32)
            .tcp_nodelay(true)
            .gzip(true)
            .build()?;
        Ok(Self { http, config })
    }

    pub async fn resolve_username(
        &self,
        username: &str,
    ) -> Result<Option<MojangProfile>, MojangError> {
        let url = format!(
            "{}/users/profiles/minecraft/{username}",
            self.config.api_base.trim_end_matches('/')
        );
        let response = self.send(&url).await?;
        match response.status() {
            StatusCode::OK => {
                let summary: UsernameResponse = parse_json(response, &url).await?;
                let uuid = canonical_uuid(&summary.id)?;
                match self.session_profile(&uuid).await? {
                    Some(mut profile) => {
                        if profile.name.is_empty() {
                            profile.name = summary.name;
                        }
                        Ok(Some(profile))
                    }
                    None => Ok(Some(MojangProfile {
                        id: uuid,
                        name: summary.name,
                        model: SkinModel::Classic,
                        skin_url: None,
                        cape_url: None,
                        timestamp: None,
                    })),
                }
            }
            StatusCode::NO_CONTENT | StatusCode::NOT_FOUND => Ok(None),
            status => Err(MojangError::Status { status, url }),
        }
    }

    pub async fn resolve_uuid(&self, uuid: &str) -> Result<Option<MojangProfile>, MojangError> {
        let uuid = canonical_uuid(uuid)?;
        self.session_profile(&uuid).await
    }

    pub async fn fetch_texture(&self, url: &str) -> Result<Bytes, MojangError> {
        let mut response = self.send(url).await?;
        if !response.status().is_success() {
            return Err(MojangError::Status {
                status: response.status(),
                url: url.to_string(),
            });
        }
        if response
            .content_length()
            .is_some_and(|length| length > MAX_TEXTURE_BYTES as u64)
        {
            return Err(MojangError::TextureTooLarge);
        }
        let mut data = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            if data.len() + chunk.len() > MAX_TEXTURE_BYTES {
                return Err(MojangError::TextureTooLarge);
            }
            data.extend_from_slice(&chunk);
        }
        Ok(Bytes::from(data))
    }

    async fn session_profile(&self, uuid: &str) -> Result<Option<MojangProfile>, MojangError> {
        let url = format!(
            "{}/session/minecraft/profile/{uuid}",
            self.config.session_base.trim_end_matches('/')
        );
        let response = self.send(&url).await?;
        match response.status() {
            StatusCode::OK => {
                let session: SessionResponse = parse_json(response, &url).await?;
                let id = canonical_uuid(&session.id)?;
                let name = if session.name.is_empty() {
                    "Unknown".to_string()
                } else {
                    session.name
                };
                let texture = session
                    .properties
                    .iter()
                    .find(|property| property.name == "textures")
                    .map(|property| decode_textures(&property.value))
                    .transpose()?;
                let (skin_url, cape_url, model, timestamp) = match texture {
                    Some(payload) => (
                        payload
                            .textures
                            .skin
                            .as_ref()
                            .map(|texture| normalize_texture_url(&texture.url)),
                        payload
                            .textures
                            .cape
                            .as_ref()
                            .map(|texture| normalize_texture_url(&texture.url)),
                        payload
                            .textures
                            .skin
                            .as_ref()
                            .and_then(|texture| texture.metadata.as_ref())
                            .and_then(|metadata| metadata.model.as_deref())
                            .map(|model| {
                                if model.eq_ignore_ascii_case("slim") {
                                    SkinModel::Slim
                                } else {
                                    SkinModel::Classic
                                }
                            })
                            .unwrap_or(SkinModel::Classic),
                        payload.timestamp,
                    ),
                    None => (None, None, SkinModel::Classic, None),
                };
                Ok(Some(MojangProfile {
                    id,
                    name,
                    model,
                    skin_url,
                    cape_url,
                    timestamp,
                }))
            }
            StatusCode::NO_CONTENT | StatusCode::NOT_FOUND => Ok(None),
            status => Err(MojangError::Status { status, url }),
        }
    }

    async fn send(&self, url: &str) -> Result<Response, MojangError> {
        let attempts = self.config.retries.saturating_add(1);
        let mut attempt = 0;
        loop {
            debug!(url, attempt, "requesting Mojang");
            match self.http.get(url).send().await {
                Ok(response) => {
                    let retryable = response.status().is_server_error()
                        || response.status() == StatusCode::TOO_MANY_REQUESTS
                        || response.status() == StatusCode::REQUEST_TIMEOUT;
                    if retryable && attempt + 1 < attempts {
                        attempt += 1;
                        sleep_backoff(attempt).await;
                        continue;
                    }
                    return Ok(response);
                }
                Err(error) => {
                    let retryable = error.is_timeout() || error.is_connect();
                    if retryable && attempt + 1 < attempts {
                        attempt += 1;
                        sleep_backoff(attempt).await;
                        continue;
                    }
                    return Err(MojangError::Http(error));
                }
            }
        }
    }
}

async fn parse_json<T: DeserializeOwned>(response: Response, url: &str) -> Result<T, MojangError> {
    let bytes = response.bytes().await?;
    serde_json::from_slice(&bytes).map_err(|error| MojangError::Payload(format!("{url}: {error}")))
}

async fn sleep_backoff(attempt: u32) {
    let millis = (25_u64 << attempt.saturating_sub(1)).min(250);
    tokio::time::sleep(Duration::from_millis(millis)).await;
}

fn canonical_uuid(input: &str) -> Result<String, MojangError> {
    Uuid::parse_str(input)
        .map(|uuid| uuid.hyphenated().to_string())
        .map_err(|error| MojangError::Payload(format!("invalid uuid {input}: {error}")))
}

fn normalize_texture_url(url: &str) -> String {
    match url.strip_prefix("http://textures.minecraft.net/") {
        Some(path) => format!("https://textures.minecraft.net/{path}"),
        None => url.to_string(),
    }
}

fn decode_textures(value: &str) -> Result<TexturePayload, MojangError> {
    let decoded = STANDARD
        .decode(value.as_bytes())
        .map_err(|error| MojangError::Payload(format!("invalid base64 textures: {error}")))?;
    serde_json::from_slice(&decoded)
        .map_err(|error| MojangError::Payload(format!("invalid textures json: {error}")))
}

#[derive(Deserialize)]
struct UsernameResponse {
    id: String,
    name: String,
}

#[derive(Deserialize)]
struct SessionResponse {
    id: String,
    name: String,
    #[serde(default)]
    properties: Vec<Property>,
}

#[derive(Deserialize)]
struct Property {
    name: String,
    value: String,
}

#[derive(Deserialize)]
struct TexturePayload {
    #[serde(default)]
    timestamp: Option<i64>,
    #[serde(default)]
    textures: TextureSet,
}

#[derive(Deserialize, Default)]
struct TextureSet {
    #[serde(rename = "SKIN", default)]
    skin: Option<TextureRef>,
    #[serde(rename = "CAPE", default)]
    cape: Option<TextureRef>,
}

#[derive(Deserialize)]
struct TextureRef {
    url: String,
    #[serde(default)]
    metadata: Option<TextureMetadata>,
}

#[derive(Deserialize)]
struct TextureMetadata {
    #[serde(default)]
    model: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonicalizes_compact_uuid() {
        assert_eq!(
            canonical_uuid("069A79F444E94726A5BEFCA90E38AAF5").unwrap(),
            "069a79f4-44e9-4726-a5be-fca90e38aaf5"
        );
    }

    #[test]
    fn upgrades_official_texture_urls() {
        assert_eq!(
            normalize_texture_url("http://textures.minecraft.net/texture/abc"),
            "https://textures.minecraft.net/texture/abc"
        );
        assert_eq!(
            normalize_texture_url("http://127.0.0.1:1234/texture"),
            "http://127.0.0.1:1234/texture"
        );
    }

    #[test]
    fn decodes_texture_payload() {
        let json = r#"{"timestamp":123,"profileName":"Notch","textures":{"SKIN":{"url":"http://textures.minecraft.net/texture/abc","metadata":{"model":"slim"}}}}"#;
        let encoded = STANDARD.encode(json);
        let payload = decode_textures(&encoded).unwrap();
        assert_eq!(payload.timestamp, Some(123));
        assert_eq!(
            payload
                .textures
                .skin
                .as_ref()
                .unwrap()
                .metadata
                .as_ref()
                .unwrap()
                .model
                .as_deref(),
            Some("slim")
        );
    }
}
