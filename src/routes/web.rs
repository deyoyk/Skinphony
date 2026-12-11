use axum::{
    body::Body,
    http::{
        StatusCode,
        header::{CACHE_CONTROL, CONTENT_TYPE},
    },
    response::Response,
};

fn static_response(content_type: &'static str, body: &'static str) -> Response {
    Response::builder()
        .status(StatusCode::OK)
        .header(CONTENT_TYPE, content_type)
        .header(CACHE_CONTROL, "no-cache")
        .body(Body::from(body))
        .expect("static web asset response must be valid")
}

pub async fn index() -> Response {
    static_response(
        "text/html; charset=utf-8",
        include_str!("../../assets/web/index.html"),
    )
}

pub async fn css() -> Response {
    static_response(
        "text/css; charset=utf-8",
        include_str!("../../assets/web/app.css"),
    )
}

pub async fn js() -> Response {
    static_response(
        "application/javascript; charset=utf-8",
        include_str!("../../assets/web/app.js"),
    )
}
