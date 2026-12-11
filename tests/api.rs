use std::time::Duration;

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
    response::Response,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use bytes::Bytes;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use skinfony::{app, config::Config, service::SkinService, state::AppState};
use tower::ServiceExt;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

const UUID: &str = "069a79f4-44e9-4726-a5be-fca90e38aaf5";
const UUID_COMPACT: &str = "069a79f444e94726a5befca90e38aaf5";
const STEVE_PNG: &[u8] = include_bytes!("../assets/steve.png");
const ALEX_PNG: &[u8] = include_bytes!("../assets/alex.png");

struct Fixture {
    server: MockServer,
    app: Router,
}

async fn fixture() -> Fixture {
    let server = MockServer::start().await;
    let app = build_app(&server).await;
    Fixture { server, app }
}

async fn build_app(server: &MockServer) -> Router {
    let mut config = Config::default();
    config.redis.enabled = false;
    config.mojang.api_base = server.uri();
    config.mojang.session_base = server.uri();
    config.mojang.retries = 0;
    config.mojang.timeout = Duration::from_secs(2);
    config.mojang.connect_timeout = Duration::from_secs(1);
    let service = SkinService::new(config).await.unwrap();
    app::router(AppState::new(service))
}

async fn mount_player(
    server: &MockServer,
    username: &str,
    model: &str,
    skin_path: &str,
    skin_bytes: &'static [u8],
) {
    mount_player_with_cape(server, username, model, skin_path, skin_bytes, None).await;
}

async fn mount_player_with_cape(
    server: &MockServer,
    username: &str,
    model: &str,
    skin_path: &str,
    skin_bytes: &'static [u8],
    cape: Option<(&str, Vec<u8>)>,
) {
    let mut textures = json!({
        "SKIN": {
            "url": format!("{}{}", server.uri(), skin_path),
            "metadata": { "model": model }
        }
    });
    if let Some((cape_path, _)) = &cape {
        textures["CAPE"] = json!({
            "url": format!("{}{}", server.uri(), cape_path)
        });
    }
    let payload = json!({
        "timestamp": 1_700_000_000_000_i64,
        "profileName": username,
        "textures": textures
    });
    let texture_value =
        STANDARD.encode(serde_json::to_vec(&payload).expect("texture payload serializes"));

    Mock::given(method("GET"))
        .and(path(format!("/users/profiles/minecraft/{username}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": UUID_COMPACT,
            "name": username
        })))
        .mount(server)
        .await;

    Mock::given(method("GET"))
        .and(path(format!("/session/minecraft/profile/{UUID}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": UUID_COMPACT,
            "name": username,
            "properties": [
                {
                    "name": "textures",
                    "value": texture_value
                }
            ]
        })))
        .mount(server)
        .await;

    Mock::given(method("GET"))
        .and(path(skin_path.to_string()))
        .respond_with(ResponseTemplate::new(200).set_body_raw(skin_bytes, "image/png"))
        .mount(server)
        .await;

    if let Some((cape_path, cape_bytes)) = cape {
        Mock::given(method("GET"))
            .and(path(cape_path.to_string()))
            .respond_with(ResponseTemplate::new(200).set_body_raw(cape_bytes, "image/png"))
            .mount(server)
            .await;
    }
}

async fn get(app: &Router, uri: &str) -> Response {
    app.clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(uri)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
}

async fn get_with_header(app: &Router, uri: &str, name: &str, value: &str) -> Response {
    app.clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(uri)
                .header(name, value)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
}

async fn body_bytes(response: Response) -> Bytes {
    response.into_body().collect().await.unwrap().to_bytes()
}

fn header(response: &Response, name: &str) -> String {
    response
        .headers()
        .get(name)
        .unwrap_or_else(|| panic!("missing header {name}"))
        .to_str()
        .unwrap()
        .to_string()
}

async fn assert_png(response: Response, width: u32, height: u32) {
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(header(&response, "content-type"), "image/png");
    let bytes = body_bytes(response).await;
    let image = image::load_from_memory(&bytes).expect("response is a png");
    assert_eq!(image.width(), width);
    assert_eq!(image.height(), height);
}

#[tokio::test]
async fn profile_returns_mojang_metadata() {
    let fixture = fixture().await;
    mount_player(
        &fixture.server,
        "TestUser",
        "slim",
        "/texture.png",
        ALEX_PNG,
    )
    .await;

    let response = get(&fixture.app, "/v1/skins/TestUser").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(header(&response, "content-type"), "application/json");
    assert_eq!(header(&response, "x-skin-fallback"), "false");
    assert_eq!(header(&response, "x-skin-model"), "slim");
    assert_eq!(header(&response, "x-skin-id"), UUID);
    let bytes = body_bytes(response).await;
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(value["id"], UUID);
    assert_eq!(value["name"], "TestUser");
    assert_eq!(value["model"], "slim");
    assert_eq!(value["fallback"], false);
    assert_eq!(
        value["skinUrl"],
        format!("{}/texture.png", fixture.server.uri())
    );
    assert_eq!(value["timestamp"], 1_700_000_000_000_i64);
}

#[tokio::test]
async fn head_bust_and_full_render_expected_dimensions() {
    let fixture = fixture().await;
    mount_player(
        &fixture.server,
        "TestUser",
        "slim",
        "/texture.png",
        ALEX_PNG,
    )
    .await;

    let head = get(&fixture.app, "/v1/skins/TestUser/head?size=64").await;
    assert_eq!(header(&head, "x-skin-model"), "slim");
    assert_eq!(header(&head, "x-skin-fallback"), "false");
    assert_png(head, 64, 64).await;

    let bust = get(&fixture.app, "/v1/skins/TestUser/bust?size=64").await;
    assert_png(bust, 64, 64).await;

    let full = get(&fixture.app, "/v1/skins/TestUser/full?size=64").await;
    assert_png(full, 64, 109).await;
}

#[tokio::test]
async fn uuid_lookup_skips_username_endpoint() {
    let fixture = fixture().await;
    mount_player(
        &fixture.server,
        "TestUser",
        "classic",
        "/texture.png",
        STEVE_PNG,
    )
    .await;

    let response = get(&fixture.app, &format!("/v1/skins/{UUID}/full?size=96")).await;
    assert_eq!(header(&response, "x-skin-fallback"), "false");
    assert_eq!(header(&response, "x-skin-name"), "TestUser");
    assert_png(response, 96, 163).await;
}

#[tokio::test]
async fn missing_player_uses_steve_fallback() {
    let fixture = fixture().await;
    Mock::given(method("GET"))
        .and(path("/users/profiles/minecraft/Ghost"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&fixture.server)
        .await;

    let head = get(&fixture.app, "/v1/skins/Ghost/head?size=64").await;
    assert_eq!(head.status(), StatusCode::OK);
    assert_eq!(header(&head, "x-skin-fallback"), "true");
    assert_eq!(header(&head, "x-skin-fallback-reason"), "player_not_found");
    assert_eq!(header(&head, "x-skin-model"), "classic");
    assert_png(head, 64, 64).await;

    let profile = get(&fixture.app, "/v1/skins/Ghost").await;
    let value: Value = serde_json::from_slice(&body_bytes(profile).await).unwrap();
    assert_eq!(value["name"], "Ghost");
    assert_eq!(value["fallback"], true);
    assert_eq!(value["fallbackReason"], "player_not_found");
    assert!(value["id"].is_null());
    assert!(value["skinUrl"].is_null());
}

#[tokio::test]
async fn upstream_failure_uses_steve_fallback() {
    let fixture = fixture().await;
    Mock::given(method("GET"))
        .and(path("/users/profiles/minecraft/Break"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&fixture.server)
        .await;

    let response = get(&fixture.app, "/v1/skins/Break/full?size=48").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(header(&response, "x-skin-fallback"), "true");
    assert_eq!(
        header(&response, "x-skin-fallback-reason"),
        "upstream_unavailable"
    );
    assert_png(response, 48, 81).await;
}

#[tokio::test]
async fn invalid_texture_uses_steve_fallback() {
    let fixture = fixture().await;
    mount_player(
        &fixture.server,
        "BadSkin",
        "classic",
        "/bad.png",
        b"not a png",
    )
    .await;

    let response = get(&fixture.app, "/v1/skins/BadSkin/bust?size=64").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(header(&response, "x-skin-fallback"), "true");
    assert_eq!(
        header(&response, "x-skin-fallback-reason"),
        "invalid_texture"
    );
    assert_eq!(header(&response, "x-skin-model"), "classic");
    assert_png(response, 64, 64).await;
}

#[tokio::test]
async fn second_render_is_served_from_cache_after_upstream_disappears() {
    let fixture = fixture().await;
    mount_player(
        &fixture.server,
        "TestUser",
        "classic",
        "/texture.png",
        STEVE_PNG,
    )
    .await;

    let first = get(&fixture.app, "/v1/skins/TestUser/head?size=64").await;
    assert_eq!(header(&first, "x-skin-fallback"), "false");
    let first_bytes = body_bytes(first).await;
    assert_eq!(image::load_from_memory(&first_bytes).unwrap().width(), 64);

    fixture.server.reset().await;

    let second = get(&fixture.app, "/v1/skins/TestUser/full?size=64").await;
    assert_eq!(header(&second, "x-skin-fallback"), "false");
    assert_eq!(header(&second, "x-skin-model"), "classic");
    assert_png(second, 64, 109).await;
}

#[tokio::test]
async fn matching_etag_returns_not_modified() {
    let fixture = fixture().await;
    mount_player(
        &fixture.server,
        "TestUser",
        "classic",
        "/texture.png",
        STEVE_PNG,
    )
    .await;

    let first = get(&fixture.app, "/v1/skins/TestUser/head?size=64").await;
    assert_eq!(first.status(), StatusCode::OK);
    let etag = header(&first, "etag");
    assert!(!etag.is_empty());

    let second = get_with_header(
        &fixture.app,
        "/v1/skins/TestUser/head?size=64",
        "if-none-match",
        &etag,
    )
    .await;
    assert_eq!(second.status(), StatusCode::NOT_MODIFIED);
    assert_eq!(header(&second, "etag"), etag);
    assert_eq!(header(&second, "x-skin-fallback"), "false");
    assert!(body_bytes(second).await.is_empty());
}

#[tokio::test]
async fn invalid_player_and_size_are_rejected() {
    let fixture = fixture().await;

    let bad_player = get(&fixture.app, "/v1/skins/bad%20name").await;
    assert_eq!(bad_player.status(), StatusCode::BAD_REQUEST);
    let value: Value = serde_json::from_slice(&body_bytes(bad_player).await).unwrap();
    assert_eq!(value["error"]["code"], "bad_request");

    let bad_size = get(&fixture.app, "/v1/skins/TestUser/head?size=9999").await;
    assert_eq!(bad_size.status(), StatusCode::BAD_REQUEST);

    let bad_query = get(&fixture.app, "/v1/skins/TestUser/head?size=nope").await;
    assert_eq!(bad_query.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn capes_are_fetched_and_rendered() {
    let fixture = fixture().await;
    let cape_image = image::RgbaImage::from_pixel(64, 32, image::Rgba([255, 0, 255, 255]));
    let cape_bytes = skinfony::skin::encode_png(&cape_image).unwrap().to_vec();
    mount_player_with_cape(
        &fixture.server,
        "CapeUser",
        "classic",
        "/texture.png",
        STEVE_PNG,
        Some(("/cape.png", cape_bytes)),
    )
    .await;

    let default_render = get(&fixture.app, "/v1/skins/CapeUser/full?size=128").await;
    assert_eq!(header(&default_render, "x-skin-fallback"), "false");
    let default_image = image::load_from_memory(&body_bytes(default_render).await)
        .unwrap()
        .to_rgba8();
    assert!(
        !default_image
            .pixels()
            .any(|pixel| pixel[0] > 150 && pixel[2] > 150 && pixel[1] < 100),
        "cape should be hidden by default"
    );

    let with_cape = get(&fixture.app, "/v1/skins/CapeUser/full?size=128&cape=true").await;
    assert_eq!(header(&with_cape, "x-skin-fallback"), "false");
    let cape_image = image::load_from_memory(&body_bytes(with_cape).await)
        .unwrap()
        .to_rgba8();
    assert!(
        cape_image
            .pixels()
            .any(|pixel| pixel[0] > 150 && pixel[2] > 150 && pixel[1] < 100),
        "expected magenta cape pixels"
    );
}

#[tokio::test]
async fn rotations_change_the_render() {
    let fixture = fixture().await;
    mount_player(
        &fixture.server,
        "RotateUser",
        "classic",
        "/texture.png",
        STEVE_PNG,
    )
    .await;

    let front = get(&fixture.app, "/v1/skins/RotateUser/full?size=128").await;
    let rotated = get(
        &fixture.app,
        "/v1/skins/RotateUser/full?size=128&x=24&y=180",
    )
    .await;
    let front_bytes = body_bytes(front).await;
    let rotated_bytes = body_bytes(rotated).await;
    assert_ne!(front_bytes, rotated_bytes);
    let image = image::load_from_memory(&rotated_bytes).unwrap();
    assert_eq!((image.width(), image.height()), (128, 217));

    let invalid_x = get(&fixture.app, "/v1/skins/RotateUser/full?x=361").await;
    assert_eq!(invalid_x.status(), StatusCode::BAD_REQUEST);
    let invalid_y = get(&fixture.app, "/v1/skins/RotateUser/full?y=-1").await;
    assert_eq!(invalid_y.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn web_api_health_and_unknown_routes_respond() {
    let fixture = fixture().await;

    let index = get(&fixture.app, "/").await;
    assert_eq!(index.status(), StatusCode::OK);
    assert!(header(&index, "content-type").starts_with("text/html"));
    let index_body = body_bytes(index).await;
    let index_text = String::from_utf8(index_body.to_vec()).unwrap();
    assert!(index_text.contains("Skinfony"));
    assert!(index_text.to_lowercase().contains("download png"));
    assert!(index_text.contains("data-type=\"full\""));

    let css = get(&fixture.app, "/app.css").await;
    assert_eq!(css.status(), StatusCode::OK);
    assert!(header(&css, "content-type").starts_with("text/css"));

    let js = get(&fixture.app, "/app.js").await;
    assert_eq!(js.status(), StatusCode::OK);
    assert!(header(&js, "content-type").starts_with("application/javascript"));

    let api = get(&fixture.app, "/api").await;
    assert_eq!(api.status(), StatusCode::OK);
    let value: Value = serde_json::from_slice(&body_bytes(api).await).unwrap();
    assert_eq!(value["name"], "skinfony");
    assert_eq!(value["parameters"]["size"]["defaults"]["head"], 512);
    assert_eq!(value["parameters"]["size"]["min"], 8);
    assert_eq!(value["parameters"]["size"]["max"], 1024);
    assert_eq!(value["parameters"]["overlay"]["default"], true);
    assert_eq!(value["parameters"]["shading"]["default"], true);
    assert_eq!(value["parameters"]["cape"]["default"], false);
    assert_eq!(value["parameters"]["x"]["default"], 0);
    assert_eq!(value["parameters"]["x"]["min"], 0);
    assert_eq!(value["parameters"]["x"]["max"], 360);
    assert_eq!(value["parameters"]["y"]["default"], 0);
    assert_eq!(value["parameters"]["y"]["min"], 0);
    assert_eq!(value["parameters"]["y"]["max"], 360);
    assert_eq!(value["renders"]["full"]["height"], 869);
    assert!(
        value["endpoints"]["fullbody"]
            .as_str()
            .unwrap()
            .contains("x=0&y=0")
    );

    let health = get(&fixture.app, "/health").await;
    assert_eq!(health.status(), StatusCode::OK);
    let value: Value = serde_json::from_slice(&body_bytes(health).await).unwrap();
    assert_eq!(value["status"], "ok");
    assert_eq!(value["redis"]["enabled"], false);

    let missing = get(&fixture.app, "/nope").await;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    let value: Value = serde_json::from_slice(&body_bytes(missing).await).unwrap();
    assert_eq!(value["error"]["code"], "not_found");
}
