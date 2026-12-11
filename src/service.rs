use std::{convert::Infallible, fmt, sync::Arc};

use anyhow::{Context, Result};
use bytes::Bytes;
use tracing::warn;

use crate::{
    cache::Cache,
    config::Config,
    error::ApiError,
    minecraft::{MojangClient, MojangError, MojangProfile},
    player::PlayerId,
    skin::{
        CapeTexture, FallbackReason, RenderKind, RenderOptions, ResolvedSkin, STEVE, SkinModel,
        SkinTexture, encode_png, render,
    },
};

const RENDER_CACHE_VERSION: &str = "r4";

pub struct SkinService {
    config: Arc<Config>,
    mojang: MojangClient,
    cache: Cache,
    fallback: Arc<SkinTexture>,
}

pub struct RenderedImage {
    pub bytes: Bytes,
    pub etag: String,
    pub profile: Arc<ResolvedSkin>,
    pub model: SkinModel,
    pub fallback: bool,
    pub fallback_reason: Option<FallbackReason>,
}

#[derive(Clone, Copy, Debug)]
enum TextureFailure {
    Unavailable,
    Invalid,
}

impl fmt::Display for TextureFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable => formatter.write_str("texture unavailable"),
            Self::Invalid => formatter.write_str("invalid texture"),
        }
    }
}

impl SkinService {
    pub async fn new(config: Config) -> Result<Arc<Self>> {
        config.validate().context("invalid configuration")?;
        let config = Arc::new(config);
        let mojang = MojangClient::new(config.mojang.clone())
            .context("failed to build Mojang HTTP client")?;
        let cache = Cache::new(&config).await;
        let fallback = STEVE.clone();
        Ok(Arc::new(Self {
            config,
            mojang,
            cache,
            fallback,
        }))
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn redis_enabled(&self) -> bool {
        self.cache.redis_enabled()
    }

    pub fn redis_available(&self) -> bool {
        self.cache.redis_available()
    }

    pub async fn resolve(&self, player: &PlayerId) -> Arc<ResolvedSkin> {
        let cache = &self.cache;
        let result = cache
            .profiles()
            .try_get_with(player.profile_key(), async {
                Ok::<_, Infallible>(self.load_profile(player).await)
            })
            .await;
        match result {
            Ok(profile) => profile,
            Err(error) => match *error {},
        }
    }

    pub async fn render(
        &self,
        player: &PlayerId,
        kind: RenderKind,
        options: RenderOptions,
        cape: bool,
    ) -> Result<RenderedImage, ApiError> {
        let profile = self.resolve(player).await;
        let (texture, texture_failure) = self.texture_for(&profile).await;
        let cape = if !cape || kind == RenderKind::Head {
            None
        } else {
            self.cape_for(&profile).await
        };
        let effective_model = match texture_failure {
            Some(_) => SkinModel::Classic,
            None => profile.model,
        };
        let fallback_reason = profile
            .fallback_reason
            .clone()
            .or_else(|| texture_failure.map(fallback_for_texture_failure));
        let fallback = profile.fallback || fallback_reason.is_some();
        let cape_hash = cape.as_ref().map_or("none", |cape| cape.hash.as_str());
        let cache_key = image_cache_key(&texture.hash, cape_hash, effective_model, kind, options);
        let load_key = cache_key.clone();
        let cache = &self.cache;
        let bytes = cache
            .images()
            .try_get_with(cache_key.clone(), async move {
                if let Some(cached) = cache.get_image_l2(&load_key).await {
                    return Ok::<_, String>(cached);
                }
                let render_texture = texture.clone();
                let render_cape = cape.clone();
                let bytes = tokio::task::spawn_blocking(move || {
                    let image = render(
                        &render_texture,
                        render_cape.as_deref(),
                        effective_model,
                        kind,
                        options,
                    );
                    encode_png(&image)
                })
                .await
                .map_err(|error| error.to_string())?
                .map_err(|error| error.to_string())?;
                cache.put_image_l2(&load_key, &bytes).await;
                Ok(bytes)
            })
            .await
            .map_err(|error| ApiError::internal(format!("failed to render skin: {error}")))?;

        Ok(RenderedImage {
            etag: etag_for(&cache_key),
            bytes,
            profile,
            model: effective_model,
            fallback,
            fallback_reason,
        })
    }

    async fn load_profile(&self, player: &PlayerId) -> Arc<ResolvedSkin> {
        let key = player.profile_key();
        if let Some(profile) = self.cache.get_profile_l2(&key).await {
            return profile;
        }

        let profile = match self.fetch_profile(player).await {
            Ok(Some(raw)) => Arc::new(resolved_from_mojang(raw)),
            Ok(None) => Arc::new(ResolvedSkin::fallback(
                player,
                FallbackReason::PlayerNotFound,
            )),
            Err(error) => {
                warn!(
                    player = %player.display_name(),
                    error = %error,
                    "mojang lookup failed, serving steve fallback"
                );
                Arc::new(ResolvedSkin::fallback(
                    player,
                    FallbackReason::UpstreamUnavailable,
                ))
            }
        };

        self.cache.put_profile_l2(&key, &profile).await;
        profile
    }

    async fn fetch_profile(&self, player: &PlayerId) -> Result<Option<MojangProfile>, MojangError> {
        match player {
            PlayerId::Username(username) => self.mojang.resolve_username(username).await,
            PlayerId::Uuid(uuid) => self.mojang.resolve_uuid(uuid).await,
        }
    }

    async fn texture_for(
        &self,
        profile: &ResolvedSkin,
    ) -> (Arc<SkinTexture>, Option<TextureFailure>) {
        let Some(url) = profile.skin_url.as_deref() else {
            return (self.fallback.clone(), None);
        };

        let url_digest = blake3::hash(url.as_bytes()).to_hex().to_string();
        let key = format!("texture:v1:{}", &url_digest[..32]);
        let load_key = key.clone();
        let cache = &self.cache;
        let mojang = &self.mojang;
        let result = cache
            .textures()
            .try_get_with(key, async move {
                if let Some(texture) = cache.get_texture_l2(&load_key).await {
                    return Ok::<_, TextureFailure>(texture);
                }
                let bytes = mojang
                    .fetch_texture(url)
                    .await
                    .map_err(|error| match error {
                        MojangError::Http(_) | MojangError::Status { .. } => {
                            TextureFailure::Unavailable
                        }
                        MojangError::Payload(_) | MojangError::TextureTooLarge => {
                            TextureFailure::Invalid
                        }
                    })?;
                let texture =
                    Arc::new(SkinTexture::from_bytes(&bytes).map_err(|_| TextureFailure::Invalid)?);
                cache.put_texture_l2(&load_key, &bytes).await;
                Ok(texture)
            })
            .await;

        match result {
            Ok(texture) => (texture, None),
            Err(error) => {
                warn!(url, error = %error, "texture load failed, using steve fallback");
                (self.fallback.clone(), Some(*error))
            }
        }
    }

    async fn cape_for(&self, profile: &ResolvedSkin) -> Option<Arc<CapeTexture>> {
        let url = profile.cape_url.as_deref()?;
        let url_digest = blake3::hash(url.as_bytes()).to_hex().to_string();
        let key = format!("cape:v1:{}", &url_digest[..32]);
        let load_key = key.clone();
        let cache = &self.cache;
        let mojang = &self.mojang;
        let result = cache
            .capes()
            .try_get_with(key, async move {
                if let Some(cape) = cache.get_cape_l2(&load_key).await {
                    return Ok::<_, String>(cape);
                }
                let bytes = mojang
                    .fetch_texture(url)
                    .await
                    .map_err(|error| error.to_string())?;
                let cape =
                    Arc::new(CapeTexture::from_bytes(&bytes).map_err(|error| error.to_string())?);
                cache.put_cape_l2(&load_key, &bytes).await;
                Ok(cape)
            })
            .await;

        match result {
            Ok(cape) => Some(cape),
            Err(error) => {
                warn!(url, error = %error, "cape load failed, rendering without cape");
                None
            }
        }
    }
}

fn resolved_from_mojang(profile: MojangProfile) -> ResolvedSkin {
    let resolved = ResolvedSkin {
        id: Some(profile.id),
        name: profile.name,
        model: profile.model,
        skin_url: profile.skin_url,
        cape_url: profile.cape_url,
        timestamp: profile.timestamp,
        fallback: false,
        fallback_reason: None,
    };
    if resolved.skin_url.is_some() {
        return resolved;
    }
    resolved.with_missing_skin()
}

fn fallback_for_texture_failure(failure: TextureFailure) -> FallbackReason {
    match failure {
        TextureFailure::Unavailable => FallbackReason::TextureUnavailable,
        TextureFailure::Invalid => FallbackReason::InvalidTexture,
    }
}

fn image_cache_key(
    texture_hash: &str,
    cape_hash: &str,
    model: SkinModel,
    kind: RenderKind,
    options: RenderOptions,
) -> String {
    format!(
        "image:{RENDER_CACHE_VERSION}:{texture_hash}:{cape_hash}:{}:{}:{}:{}:{}:{}:{}",
        model.as_str(),
        kind.as_str(),
        options.size,
        options.overlay,
        options.shading,
        options.rotate_x,
        options.rotate_y
    )
}

fn etag_for(key: &str) -> String {
    let digest = blake3::hash(key.as_bytes()).to_hex();
    format!("\"{}\"", &digest[..24])
}
