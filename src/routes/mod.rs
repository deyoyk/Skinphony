pub mod skins;
pub mod web;

use axum::{Json, extract::State};
use serde_json::{Value, json};

use crate::{error::ApiError, skin::RenderKind, state::AppState};

pub async fn api_info(State(state): State<AppState>) -> Json<Value> {
    let render = &state.service.config().render;
    let head = format!(
        "/v1/skins/{{player}}/head?size={}&overlay=true&shading=true&x=0&y=0",
        render.default_head_size
    );
    let bust = format!(
        "/v1/skins/{{player}}/bust?size={}&overlay=true&shading=true&cape=false&x=0&y=0",
        render.default_bust_size
    );
    let full = format!(
        "/v1/skins/{{player}}/full?size={}&overlay=true&shading=true&cape=false&x=0&y=0",
        render.default_full_size
    );
    let fullbody = format!(
        "/v1/skins/{{player}}/fullbody?size={}&overlay=true&shading=true&cape=false&x=0&y=0",
        render.default_full_size
    );

    Json(json!({
        "name": "skinfony",
        "version": env!("CARGO_PKG_VERSION"),
        "description": "3D Minecraft skin API with head, bust and full-body renders",
        "player": "Minecraft username (3-16 letters, numbers, underscores) or UUID",
        "parameters": {
            "size": {
                "type": "integer",
                "min": render.min_size,
                "max": render.max_size,
                "defaults": {
                    "head": render.default_head_size,
                    "bust": render.default_bust_size,
                    "full": render.default_full_size
                },
                "description": "Output width in pixels. Head and bust are square; full height is round(size * 869 / 512)."
            },
            "overlay": {
                "type": "boolean",
                "default": true,
                "description": "Include hat, jacket, sleeve and pants layers."
            },
            "shading": {
                "type": "boolean",
                "default": true,
                "description": "Apply face lighting and ambient shading."
            },
            "cape": {
                "type": "boolean",
                "default": false,
                "description": "Render the player's cape when present. Applies to bust and full; ignored for head."
            },
            "x": {
                "type": "number",
                "default": 0,
                "min": 0,
                "max": 360,
                "description": "Rotate the view around the X axis in degrees."
            },
            "y": {
                "type": "number",
                "default": 0,
                "min": 0,
                "max": 360,
                "description": "Rotate the view around the Y axis in degrees."
            }
        },
        "endpoints": {
            "profile": "/v1/skins/{player}",
            "head": head,
            "bust": bust,
            "full": full,
            "fullbody": fullbody,
            "health": "/health"
        },
        "renders": {
            "head": {
                "width": render.default_head_size,
                "height": render.default_head_size,
                "aspect": "1:1"
            },
            "bust": {
                "width": render.default_bust_size,
                "height": render.default_bust_size,
                "aspect": "1:1",
                "note": "Top square crop of the full-body render."
            },
            "full": {
                "width": render.default_full_size,
                "height": RenderKind::full_height(render.default_full_size),
                "aspect": "512:869"
            },
            "fullbody": {
                "aliasOf": "full"
            }
        },
        "headers": {
            "ETag": "Stable image cache key; send it in If-None-Match for 304.",
            "Cache-Control": "Browser and CDN caching policy.",
            "X-Skin-Fallback": "true when the Steve fallback was used.",
            "X-Skin-Fallback-Reason": "Machine-readable fallback reason.",
            "X-Skin-Model": "classic or slim.",
            "X-Skin-Id": "Resolved Mojang UUID when available.",
            "X-Skin-Name": "Resolved player name."
        },
        "fallbackReasons": [
            "player_not_found",
            "upstream_unavailable",
            "skin_missing",
            "texture_unavailable",
            "invalid_texture"
        ]
    }))
}

pub async fn health(State(state): State<AppState>) -> Json<Value> {
    Json(json!({
        "status": "ok",
        "version": env!("CARGO_PKG_VERSION"),
        "uptimeSeconds": state.started.elapsed().as_secs(),
        "redis": {
            "enabled": state.redis_enabled(),
            "available": state.redis_available()
        }
    }))
}

pub async fn not_found() -> ApiError {
    ApiError::NotFound
}
