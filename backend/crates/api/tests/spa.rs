// Integration test: SPA fallback + API di router yang sama (tanpa jaringan).

async fn test_state(dir: Option<String>) -> postmin_api::AppState {
    use std::sync::Arc;
    let mut cfg = postmin_api::Config::from_env();
    cfg.static_dir = dir;
    postmin_api::AppState {
        client: Arc::new(postmin_proxy::Client::new(false).unwrap()),
        limiter: Arc::new(postmin_api::rate::Limiter::new(1000, 1000)),
        cfg: Arc::new(cfg),
        db: postmin_api::db::connect("sqlite::memory:").await.unwrap(),
        secrets: Arc::new(postmin_core::SecretKey::from_bytes([42u8; 32])),
    }
}

#[tokio::test]
async fn spa_fallback_serves_index_and_api_still_works() {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    let dir = std::env::temp_dir().join(format!("postmin-spa-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("index.html"),
        "<!doctype html><title>postmin</title>",
    )
    .unwrap();
    std::fs::write(dir.join("app.js"), "console.log(1)").unwrap();

    let app = postmin_api::app(test_state(Some(dir.to_string_lossy().to_string())).await);

    // route klien yang tidak punya file -> index.html, bukan 404
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/collections/42")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
    assert!(String::from_utf8_lossy(&body).contains("postmin"));

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/app.js")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn security_headers_and_csrf_guard() {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    let app = postmin_api::app(test_state(None).await);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let h = res.headers();
    assert!(h.get("content-security-policy").is_some());
    assert_eq!(h.get("x-frame-options").unwrap(), "DENY");
    assert_eq!(h.get("x-content-type-options").unwrap(), "nosniff");

    // POST lintas origin ditolak sebelum handler mana pun jalan.
    let res = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header("host", "app.test")
                .header("origin", "https://evil.test")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"email":"a@b.c","password":"12345678"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn auth_flow_and_workspace_isolation() {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    let app = postmin_api::app(test_state(None).await);

    // register -> 200 + cookie
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/register")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"email":"a@b.c","password":"supersecret"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let cookie = res
        .headers()
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    assert!(cookie.starts_with("postmin_session="));

    // dua akun tidak boleh saling melihat workspace
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/register")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"email":"other@b.c","password":"supersecret"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let other_cookie = res
        .headers()
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();

    let list = |c: String| {
        let app = app.clone();
        async move {
            let res = app
                .oneshot(
                    Request::builder()
                        .uri("/api/workspaces")
                        .header("cookie", c)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            let status = res.status();
            let body = axum::body::to_bytes(res.into_body(), 8192).await.unwrap();
            (status, String::from_utf8_lossy(&body).to_string())
        }
    };

    let (s1, b1) = list(cookie.clone()).await;
    let (s2, b2) = list(other_cookie.clone()).await;
    assert_eq!(s1, StatusCode::OK);
    assert_eq!(s2, StatusCode::OK);
    assert!(b1.contains("Personal"));
    assert!(b2.contains("Personal"));

    // user kedua mencoba membaca workspace user pertama lewat id -> 404, bukan 200/403 bocor
    let ws_id: i64 = serde_json::from_str::<serde_json::Value>(&b1).unwrap()["workspaces"][0]["id"]
        .as_i64()
        .unwrap();
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/workspaces/{ws_id}/collections"))
                .header("cookie", other_cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);

    // tanpa cookie -> 401
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/workspaces")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}
