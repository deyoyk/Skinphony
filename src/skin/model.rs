use serde::{Deserialize, Serialize};

use crate::{config::RenderConfig, player::PlayerId};

pub const FULL_HEIGHT_NUMERATOR: u32 = 869;
pub const FULL_HEIGHT_DENOMINATOR: u32 = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SkinModel {
    Classic,
    Slim,
}

impl SkinModel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Slim => "slim",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RenderKind {
    Head,
    Bust,
    Full,
}

impl RenderKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Head => "head",
            Self::Bust => "bust",
            Self::Full => "full",
        }
    }

    pub fn default_size(self, config: &RenderConfig) -> u32 {
        match self {
            Self::Head => config.default_head_size,
            Self::Bust => config.default_bust_size,
            Self::Full => config.default_full_size,
        }
    }

    pub fn dimensions(self, width: u32) -> (u32, u32) {
        match self {
            Self::Head => (width, width),
            Self::Bust => (width, width),
            Self::Full => (width, Self::full_height(width)),
        }
    }

    pub fn full_height(width: u32) -> u32 {
        (width * FULL_HEIGHT_NUMERATOR + FULL_HEIGHT_DENOMINATOR / 2) / FULL_HEIGHT_DENOMINATOR
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderOptions {
    pub size: u32,
    pub overlay: bool,
    pub shading: bool,
    pub rotate_x: f32,
    pub rotate_y: f32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FallbackReason {
    PlayerNotFound,
    UpstreamUnavailable,
    SkinMissing,
    TextureUnavailable,
    InvalidTexture,
}

impl FallbackReason {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::PlayerNotFound => "player_not_found",
            Self::UpstreamUnavailable => "upstream_unavailable",
            Self::SkinMissing => "skin_missing",
            Self::TextureUnavailable => "texture_unavailable",
            Self::InvalidTexture => "invalid_texture",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedSkin {
    pub id: Option<String>,
    pub name: String,
    pub model: SkinModel,
    pub skin_url: Option<String>,
    pub cape_url: Option<String>,
    pub timestamp: Option<i64>,
    pub fallback: bool,
    pub fallback_reason: Option<FallbackReason>,
}

impl ResolvedSkin {
    pub fn fallback(player: &PlayerId, reason: FallbackReason) -> Self {
        Self {
            id: player.uuid().map(str::to_string),
            name: player
                .username()
                .map(str::to_string)
                .unwrap_or_else(|| "Unknown".to_string()),
            model: SkinModel::Classic,
            skin_url: None,
            cape_url: None,
            timestamp: None,
            fallback: true,
            fallback_reason: Some(reason),
        }
    }

    pub fn with_missing_skin(mut self) -> Self {
        self.model = SkinModel::Classic;
        self.skin_url = None;
        self.fallback = true;
        self.fallback_reason = Some(FallbackReason::SkinMissing);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_dimensions_match_reference_aspect() {
        assert_eq!(RenderKind::Full.dimensions(512), (512, 869));
        assert_eq!(RenderKind::Full.dimensions(64), (64, 109));
        assert_eq!(RenderKind::Bust.dimensions(512), (512, 512));
        assert_eq!(RenderKind::Head.dimensions(128), (128, 128));
    }
}
