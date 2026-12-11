use axum::{
    Json,
    body::Body,
    extract::{Path, Query, State, rejection::QueryRejection},
    http::{
        HeaderMap, HeaderValue, StatusCode,
        header::{CACHE_CONTROL, CONTENT_TYPE, ETAG, IF_NONE_MATCH},
    },
    response::{IntoResponse, Response},
};
use serde::Deserialize;

use crate::{
    error::ApiError,
    player::PlayerId,
    service::SkinService,
    skin::{RenderKind, RenderOptions, ResolvedSkin},
    state::AppState,
};

#[derive(Debug, Deserialize)]
pub struct RenderQuery {
    size: Option<u32>,
    overlay: Option<bool>,
    shading: Option<bool>,
    cape: Option<bool>,
    x: Option<f32>,
    y: Option<f32>,
}

pub async fn profile(
    State(state): State<AppState>,
    Path(player): Path<String>,
) -> Result<Response, ApiError> {
    let player = parse_player(&player)?;
    let profile = state.service.resolve(&player).await;
    let mut response = Json(profile.as_ref()).into_response();
    set_profile_cache_headers(response.headers_mut(), &state.service);
    set_identity_headers(response.headers_mut(), &profile);
    Ok(response)
}

pub async fn head(
    State(state): State<AppState>,
    Path(player): Path<String>,
    headers: HeaderMap,
    query: Result<Query<RenderQuery>, QueryRejection>,
) -> Result<Response, ApiError> {
    render(state, player, RenderKind::Head, headers, query).await
}

pub async fn bust(
    State(state): State<AppState>,
    Path(player): Path<String>,
    headers: HeaderMap,
    query: Result<Query<RenderQuery>, QueryRejection>,
) -> Result<Response, ApiError> {
    render(state, player, RenderKind::Bust, headers, query).await
}

pub async fn full(
    State(state): State<AppState>,
    Path(player): Path<String>,
    headers: HeaderMap,
    query: Result<Query<RenderQuery>, QueryRejection>,
) -> Result<Response, ApiError> {
    render(state, player, RenderKind::Full, headers, query).await
}

async fn render(
    state: AppState,
    player: String,
    kind: RenderKind,
    request_headers: HeaderMap,
    query: Result<Query<RenderQuery>, QueryRejection>,
) -> Result<Response, ApiError> {
    let query = query
        .map_err(|_| ApiError::bad_request("invalid query parameters"))?
        .0;
    let player = parse_player(&player)?;
    let render_config = &state.service.config().render;
    let size = query
        .size
        .unwrap_or_else(|| kind.default_size(render_config));
    if size < render_config.min_size || size > render_config.max_size {
        return Err(ApiError::bad_request(format!(
            "size must be between {} and {}",
            render_config.min_size, render_config.max_size
        )));
    }
    let overlay = query.overlay.unwrap_or(true);
    let shading = query.shading.unwrap_or(true);
    let cape = query.cape.unwrap_or(false);
    let rotate_x = query.x.unwrap_or(0.0);
    let rotate_y = query.y.unwrap_or(0.0);
    if !(0.0..=360.0).contains(&rotate_x) || !(0.0..=360.0).contains(&rotate_y) {
        return Err(ApiError::bad_request(
            "x and y must be between 0 and 360 degrees",
        ));
    }
    let options = RenderOptions {
        size,
        overlay,
        shading,
        rotate_x,
        rotate_y,
    };
    let rendered = state.service.render(&player, kind, options, cape).await;
    let rendered = rendered?;

    let not_modified = if_none_match(&request_headers, &rendered.etag);
    let mut response = if not_modified {
        Response::builder()
            .status(StatusCode::NOT_MODIFIED)
            .body(Body::empty())
            .map_err(|error| ApiError::internal(error.to_string()))?
    } else {
        Response::builder()
            .status(StatusCode::OK)
            .header(CONTENT_TYPE, "image/png")
            .body(Body::from(rendered.bytes))
            .map_err(|error| ApiError::internal(error.to_string()))?
    };

    let headers = response.headers_mut();
    set_image_cache_headers(headers, &state.service);
    if let Ok(value) = HeaderValue::from_str(&rendered.etag) {
        headers.insert(ETAG, value);
    }
    headers.insert(
        "x-skin-fallback",
        HeaderValue::from_static(if rendered.fallback { "true" } else { "false" }),
    );
    if let Some(reason) = &rendered.fallback_reason
        && let Ok(value) = HeaderValue::from_str(reason.as_str())
    {
        headers.insert("x-skin-fallback-reason", value);
    }
    if let Ok(value) = HeaderValue::from_str(rendered.model.as_str()) {
        headers.insert("x-skin-model", value);
    }
    if let Some(id) = &rendered.profile.id
        && let Ok(value) = HeaderValue::from_str(id)
    {
        headers.insert("x-skin-id", value);
    }
    if let Ok(value) = HeaderValue::from_str(&rendered.profile.name) {
        headers.insert("x-skin-name", value);
    }
    Ok(response)
}

fn parse_player(input: &str) -> Result<PlayerId, ApiError> {
    PlayerId::parse(input).map_err(|error| ApiError::bad_request(error.to_string()))
}

fn set_profile_cache_headers(headers: &mut HeaderMap, service: &SkinService) {
    let seconds = service.config().responses.profile_cache_control.as_secs();
    if let Ok(value) = HeaderValue::from_str(&format!(
        "public, max-age={seconds}, stale-while-revalidate=300"
    )) {
        headers.insert(CACHE_CONTROL, value);
    }
}

fn set_image_cache_headers(headers: &mut HeaderMap, service: &SkinService) {
    let seconds = service.config().responses.image_cache_control.as_secs();
    if let Ok(value) = HeaderValue::from_str(&format!(
        "public, max-age={seconds}, stale-while-revalidate=86400"
    )) {
        headers.insert(CACHE_CONTROL, value);
    }
}

fn set_identity_headers(headers: &mut HeaderMap, profile: &ResolvedSkin) {
    headers.insert(
        "x-skin-fallback",
        HeaderValue::from_static(if profile.fallback { "true" } else { "false" }),
    );
    if let Some(reason) = &profile.fallback_reason
        && let Ok(value) = HeaderValue::from_str(reason.as_str())
    {
        headers.insert("x-skin-fallback-reason", value);
    }
    if let Ok(value) = HeaderValue::from_str(profile.model.as_str()) {
        headers.insert("x-skin-model", value);
    }
    if let Some(id) = &profile.id
        && let Ok(value) = HeaderValue::from_str(id)
    {
        headers.insert("x-skin-id", value);
    }
    if let Ok(value) = HeaderValue::from_str(&profile.name) {
        headers.insert("x-skin-name", value);
    }
}

fn if_none_match(headers: &HeaderMap, etag: &str) -> bool {
    let Some(value) = headers
        .get(IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    value.split(',').any(|candidate| {
        let candidate = candidate.trim();
        candidate == "*" || candidate == etag || candidate.strip_prefix("W/") == Some(etag)
    })
}
