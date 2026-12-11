use axum::{Router, routing::get};
use tower_http::{cors::CorsLayer, trace::TraceLayer};

use crate::{routes, state::AppState};

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/", get(routes::web::index))
        .route("/api", get(routes::api_info))
        .route("/app.css", get(routes::web::css))
        .route("/app.js", get(routes::web::js))
        .route("/health", get(routes::health))
        .route("/v1/skins/{player}", get(routes::skins::profile))
        .route("/v1/skins/{player}/head", get(routes::skins::head))
        .route("/v1/skins/{player}/bust", get(routes::skins::bust))
        .route("/v1/skins/{player}/full", get(routes::skins::full))
        .route("/v1/skins/{player}/fullbody", get(routes::skins::full))
        .fallback(routes::not_found)
        .layer(TraceLayer::new_for_http())
        .layer(CorsLayer::permissive())
        .with_state(state)
}
