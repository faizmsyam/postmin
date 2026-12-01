//! HTTP surface. Fase 1: proxy. Fase 2: SPA. Fase 3: auth, workspaces, collections,
//! environments, history, variable rendering. Fase 5: scripts, runner, version history.

pub mod auth;
pub mod db;
pub mod rate;
pub mod render;
pub mod routes_auth;
pub mod routes_data;
pub mod routes_run;
pub mod routes_script;
pub mod routes_share;
pub mod send;

use axum::{
    extract::Request,
    http::{HeaderValue, StatusCode},
    middleware::{self, Next},
    response::Response,
    routing::{get, post},
    Json, Router,
};
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub client: Arc<postmin_proxy::Client>,
    pub cfg: Arc<Config>,
    pub limiter: Arc<rate::Limiter>,
    pub db: db::Db,
    /// AES-256-GCM key for at-rest secret encryption.
    pub secrets: Arc<postmin_core::SecretKey>,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub allow_private: bool,
    /// Allow `localhost`/127.0.0.1 while LAN ranges stay blocked. On by default: an API
    /// client that cannot reach a dev server on the user's own machine is not useful.
    pub allow_loopback: bool,
    /// Hostnames allowed to resolve privately, comma separated in `POSTMIN_ALLOW_HOSTS`.
    /// Default `host.docker.internal`: without it, a container cannot reach the host's dev
    /// server even though that is the documented way to do exactly that.
    pub allow_hosts: std::collections::BTreeSet<String>,
    pub max_response_bytes: u64,
    pub default_timeout_ms: u64,
    pub max_timeout_ms: u64,
    /// Largest JSON body any endpoint accepts. Axum defaults to 2 MB, which silently broke
    /// collection imports: a 5 MB Postman export got a bare 413 before any handler ran.
    pub max_body_bytes: usize,
    /// Serve the built SPA from here. None = API only (dev, when vite serves the UI).
    pub static_dir: Option<String>,
}

impl Config {
    pub fn from_env() -> Self {
        fn num(k: &str, d: u64) -> u64 {
            std::env::var(k)
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(d)
        }
        Config {
            allow_private: std::env::var("POSTMIN_ALLOW_PRIVATE")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false),
            allow_loopback: std::env::var("POSTMIN_ALLOW_LOOPBACK")
                .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
                .unwrap_or(true),
            allow_hosts: std::env::var("POSTMIN_ALLOW_HOSTS")
                .unwrap_or_else(|_| "host.docker.internal".into())
                .split(',')
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .collect(),
            max_response_bytes: num("POSTMIN_MAX_RESPONSE_BYTES", 50 * 1024 * 1024),
            default_timeout_ms: num("POSTMIN_TIMEOUT_MS", 30_000),
            max_timeout_ms: num("POSTMIN_MAX_TIMEOUT_MS", 120_000),
            max_body_bytes: num("POSTMIN_MAX_BODY_BYTES", 10 * 1024 * 1024) as usize,
            static_dir: std::env::var("POSTMIN_STATIC_DIR")
                .ok()
                .filter(|s| !s.is_empty()),
        }
    }
}

/// Security headers for every response, plus CSRF origin check on state-changing calls.
/// `max_body` is threaded in so the 413 message quotes the limit actually configured.
async fn harden(
    axum::extract::State(state): axum::extract::State<AppState>,
    req: Request,
    next: Next,
) -> Response {
    let method = req.method().clone();
    let headers = req.headers().clone();
    let mutating = matches!(
        method,
        axum::http::Method::POST
            | axum::http::Method::PUT
            | axum::http::Method::PATCH
            | axum::http::Method::DELETE
    );
    if mutating && !routes_auth::origin_ok(&headers) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "csrf", "message": "origin tidak cocok" })),
        )
            .into_response();
    }

    let mut res = next.run(req).await;
    // axum answers an oversized body with a bare `Payload Too Large` text body, which the UI
    // cannot show as an error. Turn it into the same JSON shape every other failure uses.
    if res.status() == StatusCode::PAYLOAD_TOO_LARGE {
        let mb = state.cfg.max_body_bytes as f64 / (1024.0 * 1024.0);
        res = (
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(serde_json::json!({
                "error": "payload_too_large",
                "message": format!(
                    "body melebihi batas {mb:.0} MB; naikkan POSTMIN_MAX_BODY_BYTES bila perlu"
                ),
            })),
        )
            .into_response();
    }
    let h = res.headers_mut();
    // `script-src` sengaja TIDAK di sini: SvelteKit menulis CSP sendiri sebagai <meta>
    // berisi hash script inline bootstrap-nya. Dua CSP digabung secara irisan, jadi
    // header ini tidak boleh lebih ketat dari hash yang tidak kita ketahui itu.
    // Header ini menutup hal yang tidak bisa diatur <meta>: framing dan base-uri.
    h.insert(
        "content-security-policy",
        HeaderValue::from_static("frame-ancestors 'none'; base-uri 'none'; form-action 'self'"),
    );
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    h.insert("referrer-policy", HeaderValue::from_static("same-origin"));
    h.insert("x-frame-options", HeaderValue::from_static("DENY"));
    res
}

pub use axum::response::IntoResponse;

pub fn app(state: AppState) -> Router {
    let api = Router::new()
        .route("/health", get(health))
        .route("/openapi.json", get(openapi))
        .route("/proxy/send", post(send::send))
        .route("/render", post(render::render))
        .route("/auth/register", post(routes_auth::register))
        .route("/auth/login", post(routes_auth::login))
        .route("/auth/logout", post(routes_auth::logout))
        .route("/auth/me", get(routes_auth::me))
        .route(
            "/workspaces",
            get(routes_data::list_workspaces).post(routes_data::create_workspace),
        )
        .route(
            "/workspaces/{id}/collections",
            get(routes_data::list_collections).post(routes_data::create_collection),
        )
        .route(
            "/collections/{id}",
            get(routes_data::get_collection)
                .put(routes_data::update_collection)
                .delete(routes_data::delete_collection),
        )
        .route(
            "/collections/{id}/requests/delete",
            post(routes_data::delete_request),
        )
        .route(
            "/workspaces/{id}/environments",
            get(routes_data::list_environments).post(routes_data::upsert_environment),
        )
        .route("/workspaces/{id}/history", get(routes_data::list_history))
        .route("/workspaces/{id}/members", get(routes_share::list_members))
        .route(
            "/workspaces/{id}/invites",
            post(routes_share::create_invite),
        )
        .route("/invites/accept", post(routes_share::accept_invite))
        .route("/collections/{id}/links", post(routes_share::create_link))
        .route("/collections/{id}/export", get(routes_share::export))
        .route("/workspaces/{id}/import", post(routes_share::import))
        .route("/script/run", post(routes_script::run_script))
        .route("/collections/{id}/run", post(routes_run::start))
        .route("/runs/{run_id}", get(routes_run::get))
        .route(
            "/collections/{id}/versions",
            get(routes_data::list_versions).post(routes_data::restore_version),
        )
        // Endpoint publik (tanpa session). Di bawah /api karena /p/{token} dipakai SPA
        // untuk halaman manusia; kalau keduanya di path yang sama, JSON menang dan
        // halamannya tidak pernah dirender.
        .route("/public/{token}", get(routes_share::get_public));

    // Anything under /api that no route matched is a client bug, not a page. This lives on
    // the nested router so it only catches /api/*; the SPA fallback below handles the rest.
    let router = Router::new().nest("/api", api.fallback(unknown_api));

    let router = match &state.cfg.static_dir {
        // SPA: file yang tidak ada jatuh ke index.html supaya routing klien tetap jalan.
        // `fallback`, bukan `not_found_service`: yang kedua memaksa status 404.
        //
        // This only applies to non-API paths: `/api/...` is answered above, and a request
        // for a host that is not this app comes back as JSON with a hint instead of a
        // silently successful page.
        Some(dir) => {
            let dir = dir.clone();
            router.fallback_service(tower_http::services::ServeDir::new(&dir).fallback(
                tower_http::services::ServeFile::new(format!("{dir}/index.html")),
            ))
        }
        None => router,
    };

    router
        .layer(axum::extract::DefaultBodyLimit::max(
            state.cfg.max_body_bytes,
        ))
        .layer(middleware::from_fn_with_state(state.clone(), harden))
        .with_state(state)
}

/// 404 in the same JSON shape as every other API error, with a hint for the common mistake
/// of pointing a request at postmin itself instead of the target API.
async fn unknown_api(req: axum::extract::Request) -> Response {
    let path = req.uri().path().to_string();
    let host = req
        .headers()
        .get(axum::http::header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    (
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({
            "error": "not_found",
            "message": format!("endpoint tidak ada: {path}"),
            "hint": format!(
                "Kalau ini request ke API lain, jangan arahkan ke postmin ({host}). \
                 Dari container, host-mu adalah host.docker.internal, bukan localhost."
            ),
        })),
    )
        .into_response()
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "status": "ok",
        "name": "postmin-api",
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

/// Minimal OpenAPI 3 document. Kept as a literal until utoipa's annotations are worth
/// the dependency (when the endpoint count justifies codegen).
async fn openapi() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "openapi": "3.0.3",
        "info": { "title": "postmin API", "version": env!("CARGO_PKG_VERSION") },
        "paths": {
            "/api/health": { "get": { "summary": "Liveness probe" } },
            "/api/proxy/send": { "post": { "summary": "Send through the SSRF-guarded proxy" } },
            "/api/render": { "post": { "summary": "Resolve variables without sending" } },
            "/api/auth/register": { "post": { "summary": "Create account, sets session cookie" } },
            "/api/auth/login": { "post": { "summary": "Sign in" } },
            "/api/auth/logout": { "post": { "summary": "Sign out" } },
            "/api/auth/me": { "get": { "summary": "Current user" } },
            "/api/workspaces": {
                "get": { "summary": "List my workspaces" },
                "post": { "summary": "Create workspace" }
            },
            "/api/workspaces/{id}/collections": {
                "get": { "summary": "List collections" },
                "post": { "summary": "Create collection" }
            },
            "/api/collections/{id}": {
                "get": { "summary": "Read collection" },
                "put": { "summary": "Update collection (optimistic version check)" }
            },
            "/api/workspaces/{id}/environments": {
                "get": { "summary": "List environments" },
                "post": { "summary": "Create or replace environment" }
            },
            "/api/workspaces/{id}/history": { "get": { "summary": "Recent request history" } }
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_defaults_are_safe_server_mode() {
        let c = Config::from_env();
        assert!(!c.allow_private);
        assert_eq!(c.max_response_bytes, 50 * 1024 * 1024);
    }
}
