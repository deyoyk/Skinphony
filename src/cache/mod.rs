use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow};
use bytes::Bytes;
use moka::future::Cache as MokaCache;
use redis::{
    AsyncCommands,
    aio::{ConnectionManager, ConnectionManagerConfig},
};
use tracing::{debug, info, warn};

use crate::{
    config::{CacheConfig, Config, RedisConfig},
    skin::{CapeTexture, ResolvedSkin, SkinTexture},
};

pub struct Cache {
    profiles: MokaCache<String, Arc<ResolvedSkin>>,
    textures: MokaCache<String, Arc<SkinTexture>>,
    capes: MokaCache<String, Arc<CapeTexture>>,
    images: MokaCache<String, Bytes>,
    redis: Option<RedisCache>,
    redis_enabled: bool,
    redis_ready: AtomicBool,
    redis_retry_at: Mutex<Option<Instant>>,
    config: CacheConfig,
}

struct RedisCache {
    connection: ConnectionManager,
    prefix: String,
}

impl Cache {
    pub async fn new(config: &Config) -> Self {
        let profiles = MokaCache::builder()
            .max_capacity(config.cache.profile_capacity)
            .time_to_live(config.cache.profile_ttl)
            .build();
        let textures = MokaCache::builder()
            .max_capacity(config.cache.texture_capacity)
            .time_to_live(config.cache.texture_ttl)
            .build();
        let capes = MokaCache::builder()
            .max_capacity(config.cache.texture_capacity)
            .time_to_live(config.cache.texture_ttl)
            .build();
        let images = MokaCache::builder()
            .max_capacity(config.cache.image_capacity)
            .time_to_live(config.cache.image_ttl)
            .build();

        let redis = if config.redis.enabled {
            match RedisCache::connect(&config.redis).await {
                Ok(redis) => {
                    info!(url = %config.redis.url, "redis cache connected");
                    Some(redis)
                }
                Err(error) => {
                    warn!(url = %config.redis.url, error = %error, "redis unavailable, using in-memory cache only");
                    None
                }
            }
        } else {
            info!("redis disabled, using in-memory cache only");
            None
        };

        let redis_ready = redis.is_some();
        Self {
            profiles,
            textures,
            capes,
            images,
            redis,
            redis_enabled: config.redis.enabled,
            redis_ready: AtomicBool::new(redis_ready),
            redis_retry_at: Mutex::new(None),
            config: config.cache.clone(),
        }
    }

    pub fn profiles(&self) -> &MokaCache<String, Arc<ResolvedSkin>> {
        &self.profiles
    }

    pub fn textures(&self) -> &MokaCache<String, Arc<SkinTexture>> {
        &self.textures
    }

    pub fn capes(&self) -> &MokaCache<String, Arc<CapeTexture>> {
        &self.capes
    }

    pub fn images(&self) -> &MokaCache<String, Bytes> {
        &self.images
    }

    pub async fn get_profile_l2(&self, key: &str) -> Option<Arc<ResolvedSkin>> {
        let bytes = self.redis_get(key).await?;
        match serde_json::from_slice::<ResolvedSkin>(&bytes) {
            Ok(profile) => {
                debug!(key, "profile redis hit");
                Some(Arc::new(profile))
            }
            Err(error) => {
                warn!(key, error = %error, "discarding corrupt cached profile");
                None
            }
        }
    }

    pub async fn put_profile_l2(&self, key: &str, profile: &ResolvedSkin) {
        if let Ok(bytes) = serde_json::to_vec(profile) {
            self.redis_set(key, &bytes, self.config.profile_ttl).await;
        }
    }

    pub async fn get_texture_l2(&self, key: &str) -> Option<Arc<SkinTexture>> {
        let bytes = self.redis_get(key).await?;
        match SkinTexture::from_bytes(&bytes) {
            Ok(texture) => {
                debug!(key, "texture redis hit");
                Some(Arc::new(texture))
            }
            Err(error) => {
                warn!(key, error = %error, "discarding corrupt cached texture");
                None
            }
        }
    }

    pub async fn put_texture_l2(&self, key: &str, bytes: &Bytes) {
        self.redis_set(key, bytes, self.config.texture_ttl).await;
    }

    pub async fn get_cape_l2(&self, key: &str) -> Option<Arc<CapeTexture>> {
        let bytes = self.redis_get(key).await?;
        match CapeTexture::from_bytes(&bytes) {
            Ok(cape) => {
                debug!(key, "cape redis hit");
                Some(Arc::new(cape))
            }
            Err(error) => {
                warn!(key, error = %error, "discarding corrupt cached cape");
                None
            }
        }
    }

    pub async fn put_cape_l2(&self, key: &str, bytes: &Bytes) {
        self.redis_set(key, bytes, self.config.texture_ttl).await;
    }

    pub async fn get_image_l2(&self, key: &str) -> Option<Bytes> {
        let bytes = self.redis_get(key).await?;
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            warn!(key, "discarding corrupt cached image");
            return None;
        }
        debug!(key, "image redis hit");
        Some(Bytes::from(bytes))
    }

    pub async fn put_image_l2(&self, key: &str, bytes: &Bytes) {
        self.redis_set(key, bytes, self.config.image_ttl).await;
    }

    pub fn redis_enabled(&self) -> bool {
        self.redis_enabled
    }

    pub fn redis_available(&self) -> bool {
        self.redis_ready.load(Ordering::Relaxed)
    }

    async fn redis_get(&self, key: &str) -> Option<Vec<u8>> {
        let redis = self.redis.as_ref()?;
        if self.redis_circuit_open() {
            return None;
        }
        let mut connection = redis.connection.clone();
        let full_key = redis.full_key(key);
        match tokio::time::timeout(
            Duration::from_millis(300),
            connection.get::<_, Option<Vec<u8>>>(&full_key),
        )
        .await
        {
            Ok(Ok(value)) => {
                self.mark_redis_up();
                value
            }
            Ok(Err(error)) => {
                self.mark_redis_down();
                debug!(key, error = %error, "redis get failed");
                None
            }
            Err(_) => {
                self.mark_redis_down();
                debug!(key, "redis get timed out");
                None
            }
        }
    }

    async fn redis_set(&self, key: &str, value: &[u8], ttl: Duration) {
        let Some(redis) = self.redis.as_ref() else {
            return;
        };
        if self.redis_circuit_open() {
            return;
        }
        let mut connection = redis.connection.clone();
        let full_key = redis.full_key(key);
        let result = tokio::time::timeout(
            Duration::from_millis(300),
            connection.set_ex::<_, _, ()>(&full_key, value, ttl.as_secs()),
        )
        .await;
        match result {
            Ok(Ok(())) => self.mark_redis_up(),
            Ok(Err(error)) => {
                self.mark_redis_down();
                debug!(key, error = %error, "redis set failed");
            }
            Err(_) => {
                self.mark_redis_down();
                debug!(key, "redis set timed out");
            }
        }
    }

    fn redis_circuit_open(&self) -> bool {
        let retry_at = self
            .redis_retry_at
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        retry_at.is_some_and(|retry_at| Instant::now() < retry_at)
    }

    fn mark_redis_up(&self) {
        self.redis_ready.store(true, Ordering::Relaxed);
        let mut retry_at = self
            .redis_retry_at
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *retry_at = None;
    }

    fn mark_redis_down(&self) {
        self.redis_ready.store(false, Ordering::Relaxed);
        let mut retry_at = self
            .redis_retry_at
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *retry_at = Some(Instant::now() + Duration::from_secs(5));
    }
}

impl RedisCache {
    async fn connect(config: &RedisConfig) -> Result<Self> {
        let client = redis::Client::open(config.url.as_str())
            .with_context(|| format!("invalid redis url {}", config.url))?;
        let manager_config = ConnectionManagerConfig::new()
            .set_connection_timeout(Some(Duration::from_millis(500)))
            .set_response_timeout(Some(Duration::from_millis(300)))
            .set_number_of_retries(1);
        let connection = tokio::time::timeout(
            Duration::from_millis(750),
            ConnectionManager::new_with_config(client, manager_config),
        )
        .await
        .map_err(|_| anyhow!("redis connection timed out"))?
        .context("redis connection failed")?;
        Ok(Self {
            connection,
            prefix: config.prefix.clone(),
        })
    }

    fn full_key(&self, key: &str) -> String {
        format!("{}{}", self.prefix, key)
    }
}
