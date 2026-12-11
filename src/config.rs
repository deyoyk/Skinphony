use std::{env, fmt::Display, net::SocketAddr, str::FromStr, time::Duration};

use anyhow::{Result, bail};

#[derive(Clone, Debug)]
pub struct Config {
    pub bind: SocketAddr,
    pub redis: RedisConfig,
    pub cache: CacheConfig,
    pub mojang: MojangConfig,
    pub render: RenderConfig,
    pub responses: ResponseConfig,
}

#[derive(Clone, Debug)]
pub struct RedisConfig {
    pub enabled: bool,
    pub url: String,
    pub prefix: String,
}

#[derive(Clone, Debug)]
pub struct CacheConfig {
    pub profile_capacity: u64,
    pub texture_capacity: u64,
    pub image_capacity: u64,
    pub profile_ttl: Duration,
    pub texture_ttl: Duration,
    pub image_ttl: Duration,
}

#[derive(Clone, Debug)]
pub struct MojangConfig {
    pub api_base: String,
    pub session_base: String,
    pub timeout: Duration,
    pub connect_timeout: Duration,
    pub retries: u32,
    pub user_agent: String,
}

#[derive(Clone, Debug)]
pub struct RenderConfig {
    pub default_head_size: u32,
    pub default_bust_size: u32,
    pub default_full_size: u32,
    pub max_size: u32,
    pub min_size: u32,
}

#[derive(Clone, Debug)]
pub struct ResponseConfig {
    pub profile_cache_control: Duration,
    pub image_cache_control: Duration,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            bind: SocketAddr::from(([0, 0, 0, 0], 8080)),
            redis: RedisConfig::default(),
            cache: CacheConfig::default(),
            mojang: MojangConfig::default(),
            render: RenderConfig::default(),
            responses: ResponseConfig::default(),
        }
    }
}

impl Default for RedisConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            url: "redis://127.0.0.1:6379/0".to_string(),
            prefix: "skinfony:v1:".to_string(),
        }
    }
}

impl Default for CacheConfig {
    fn default() -> Self {
        Self {
            profile_capacity: 10_000,
            texture_capacity: 2_000,
            image_capacity: 4_000,
            profile_ttl: Duration::from_secs(300),
            texture_ttl: Duration::from_secs(86_400),
            image_ttl: Duration::from_secs(86_400),
        }
    }
}

impl Default for MojangConfig {
    fn default() -> Self {
        Self {
            api_base: "https://api.mojang.com".to_string(),
            session_base: "https://sessionserver.mojang.com".to_string(),
            timeout: Duration::from_secs(5),
            connect_timeout: Duration::from_secs(2),
            retries: 1,
            user_agent: format!("skinfony/{}", env!("CARGO_PKG_VERSION")),
        }
    }
}

impl Default for RenderConfig {
    fn default() -> Self {
        Self {
            default_head_size: 512,
            default_bust_size: 512,
            default_full_size: 512,
            max_size: 1024,
            min_size: 8,
        }
    }
}

impl Default for ResponseConfig {
    fn default() -> Self {
        Self {
            profile_cache_control: Duration::from_secs(60),
            image_cache_control: Duration::from_secs(300),
        }
    }
}

impl Config {
    pub fn from_env() -> Result<Self> {
        dotenvy::dotenv().ok();
        let mut config = Self::default();
        config.bind = parse_env("SKINFONY_BIND", config.bind)?;
        config.redis.enabled = parse_bool("SKINFONY_REDIS_ENABLED", config.redis.enabled)?;
        config.redis.url = parse_env("SKINFONY_REDIS_URL", config.redis.url)?;
        config.redis.prefix = parse_env("SKINFONY_REDIS_PREFIX", config.redis.prefix)?;
        config.cache.profile_capacity = parse_env(
            "SKINFONY_PROFILE_CACHE_CAPACITY",
            config.cache.profile_capacity,
        )?;
        config.cache.texture_capacity = parse_env(
            "SKINFONY_TEXTURE_CACHE_CAPACITY",
            config.cache.texture_capacity,
        )?;
        config.cache.image_capacity =
            parse_env("SKINFONY_IMAGE_CACHE_CAPACITY", config.cache.image_capacity)?;
        config.cache.profile_ttl = Duration::from_secs(parse_env(
            "SKINFONY_PROFILE_TTL_SECS",
            config.cache.profile_ttl.as_secs(),
        )?);
        config.cache.texture_ttl = Duration::from_secs(parse_env(
            "SKINFONY_TEXTURE_TTL_SECS",
            config.cache.texture_ttl.as_secs(),
        )?);
        config.cache.image_ttl = Duration::from_secs(parse_env(
            "SKINFONY_IMAGE_TTL_SECS",
            config.cache.image_ttl.as_secs(),
        )?);
        config.mojang.api_base = parse_env("SKINFONY_MOJANG_API_BASE", config.mojang.api_base)?;
        config.mojang.session_base =
            parse_env("SKINFONY_MOJANG_SESSION_BASE", config.mojang.session_base)?;
        config.mojang.timeout = Duration::from_millis(parse_env(
            "SKINFONY_HTTP_TIMEOUT_MS",
            config.mojang.timeout.as_millis() as u64,
        )?);
        config.mojang.connect_timeout = Duration::from_millis(parse_env(
            "SKINFONY_HTTP_CONNECT_TIMEOUT_MS",
            config.mojang.connect_timeout.as_millis() as u64,
        )?);
        config.mojang.retries = parse_env("SKINFONY_HTTP_RETRIES", config.mojang.retries)?;
        config.mojang.user_agent = parse_env("SKINFONY_USER_AGENT", config.mojang.user_agent)?;
        config.render.default_head_size = parse_env(
            "SKINFONY_DEFAULT_HEAD_SIZE",
            config.render.default_head_size,
        )?;
        config.render.default_bust_size = parse_env(
            "SKINFONY_DEFAULT_BUST_SIZE",
            config.render.default_bust_size,
        )?;
        config.render.default_full_size = parse_env(
            "SKINFONY_DEFAULT_FULL_SIZE",
            config.render.default_full_size,
        )?;
        config.render.max_size = parse_env("SKINFONY_MAX_SIZE", config.render.max_size)?;
        config.render.min_size = parse_env("SKINFONY_MIN_SIZE", config.render.min_size)?;
        config.responses.profile_cache_control = Duration::from_secs(parse_env(
            "SKINFONY_PROFILE_CACHE_CONTROL_SECS",
            config.responses.profile_cache_control.as_secs(),
        )?);
        config.responses.image_cache_control = Duration::from_secs(parse_env(
            "SKINFONY_IMAGE_CACHE_CONTROL_SECS",
            config.responses.image_cache_control.as_secs(),
        )?);
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<()> {
        if self.cache.profile_capacity == 0 {
            bail!("SKINFONY_PROFILE_CACHE_CAPACITY must be greater than zero");
        }
        if self.cache.texture_capacity == 0 {
            bail!("SKINFONY_TEXTURE_CACHE_CAPACITY must be greater than zero");
        }
        if self.cache.image_capacity == 0 {
            bail!("SKINFONY_IMAGE_CACHE_CAPACITY must be greater than zero");
        }
        if self.cache.profile_ttl.is_zero() {
            bail!("SKINFONY_PROFILE_TTL_SECS must be greater than zero");
        }
        if self.cache.texture_ttl.is_zero() {
            bail!("SKINFONY_TEXTURE_TTL_SECS must be greater than zero");
        }
        if self.cache.image_ttl.is_zero() {
            bail!("SKINFONY_IMAGE_TTL_SECS must be greater than zero");
        }
        if self.mojang.timeout.is_zero() {
            bail!("SKINFONY_HTTP_TIMEOUT_MS must be greater than zero");
        }
        if self.mojang.connect_timeout.is_zero() {
            bail!("SKINFONY_HTTP_CONNECT_TIMEOUT_MS must be greater than zero");
        }
        if self.mojang.user_agent.trim().is_empty() {
            bail!("SKINFONY_USER_AGENT must not be empty");
        }
        if self.render.min_size == 0 {
            bail!("SKINFONY_MIN_SIZE must be greater than zero");
        }
        if self.render.max_size > 1024 {
            bail!("SKINFONY_MAX_SIZE must not exceed 1024");
        }
        if self.render.min_size > self.render.max_size {
            bail!("SKINFONY_MIN_SIZE must not exceed SKINFONY_MAX_SIZE");
        }
        for (name, size) in [
            ("SKINFONY_DEFAULT_HEAD_SIZE", self.render.default_head_size),
            ("SKINFONY_DEFAULT_BUST_SIZE", self.render.default_bust_size),
            ("SKINFONY_DEFAULT_FULL_SIZE", self.render.default_full_size),
        ] {
            if size < self.render.min_size || size > self.render.max_size {
                bail!("{name} must be between SKINFONY_MIN_SIZE and SKINFONY_MAX_SIZE");
            }
        }
        if self.redis.enabled && self.redis.url.trim().is_empty() {
            bail!("SKINFONY_REDIS_URL must not be empty when Redis is enabled");
        }
        Ok(())
    }
}

fn env_value(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn parse_env<T>(name: &str, default: T) -> Result<T>
where
    T: FromStr,
    T::Err: Display,
{
    match env_value(name) {
        Some(value) => value
            .parse()
            .map_err(|error| anyhow::anyhow!("invalid {name}: {error}")),
        None => Ok(default),
    }
}

fn parse_bool(name: &str, default: bool) -> Result<bool> {
    match env_value(name) {
        Some(value) => match value.to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Ok(true),
            "0" | "false" | "no" | "off" => Ok(false),
            _ => bail!("invalid {name}: expected true or false"),
        },
        None => Ok(default),
    }
}
