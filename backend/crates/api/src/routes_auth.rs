//! Email+password auth: register, login, logout, me.

use crate::auth::{self, Auth, Session};
use crate::db;
use crate::AppState;
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
pub struct Credentials {
    pub email: String,
    pub password: String,
}

fn bad(status: StatusCode, error: &'static str, msg: impl Into<String>) -> Response {
    (
        status,
        Json(json!({ "error": error, "message": msg.into() })),
    )
        .into_response()
}

/// Deliberately loose: one `@`, no spaces, length bound. Real proof is the email
/// verification step (Fase 4); strict RFC validation rejects valid addresses.
fn valid_email(s: &str) -> bool {
    let s = s.trim();
    s.len() >= 3 && s.len() <= 254 && !s.contains(char::is_whitespace) && s.split('@').count() == 2
}

fn session_response(token: String, user_id: i64, email: &str) -> Response {
    let mut res = Json(json!({ "user": { "id": user_id, "email": email } })).into_response();
    if let Ok(v) = axum::http::HeaderValue::from_str(&auth::cookie_header(&token)) {
        res.headers_mut().insert(header::SET_COOKIE, v);
    }
    res
}

pub async fn register(State(state): State<AppState>, Json(c): Json<Credentials>) -> Response {
    let email = c.email.trim().to_lowercase();
    if !valid_email(&email) {
        return bad(
            StatusCode::BAD_REQUEST,
            "invalid_email",
            "email tidak valid",
        );
    }
    if c.password.len() < 8 || c.password.len() > 200 {
        return bad(
            StatusCode::BAD_REQUEST,
            "weak_password",
            "password minimal 8 karakter",
        );
    }

    let hash = match auth::hash_password(&c.password) {
        Ok(h) => h,
        Err(e) => return bad(StatusCode::INTERNAL_SERVER_ERROR, "hash_failed", e),
    };

    let now = db::now();
    let inserted: Result<i64, sqlx::Error> = sqlx::query_scalar(
        "INSERT INTO users (email, password_hash, created_at) VALUES (?, ?, ?) RETURNING id",
    )
    .bind(&email)
    .bind(&hash)
    .bind(now)
    .fetch_one(&state.db)
    .await;

    let user_id = match inserted {
        Ok(id) => id,
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
            return bad(StatusCode::CONFLICT, "email_taken", "email sudah terdaftar")
        }
        Err(e) => {
            tracing::error!(%e, "register failed");
            return bad(
                StatusCode::INTERNAL_SERVER_ERROR,
                "db_error",
                "gagal menyimpan user",
            );
        }
    };

    // Every user gets a personal workspace so the UI has somewhere to write immediately.
    if let Err(e) = db::provision_workspace(&state.db, user_id, "Personal", true).await {
        tracing::error!(%e, user_id, "provisioning failed");
        return bad(
            StatusCode::INTERNAL_SERVER_ERROR,
            "db_error",
            "gagal membuat workspace",
        );
    }

    issue_session(&state, user_id, &email).await
}

pub async fn login(State(state): State<AppState>, Json(c): Json<Credentials>) -> Response {
    let email = c.email.trim().to_lowercase();
    let row: Option<(i64, Option<String>)> =
        sqlx::query_as("SELECT id, password_hash FROM users WHERE email = ?")
            .bind(&email)
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten();

    // Same response for unknown user and wrong password: no account enumeration.
    let Some((user_id, Some(hash))) = row else {
        return bad(
            StatusCode::UNAUTHORIZED,
            "bad_credentials",
            "email atau password salah",
        );
    };
    if !auth::verify_password(&c.password, &hash) {
        return bad(
            StatusCode::UNAUTHORIZED,
            "bad_credentials",
            "email atau password salah",
        );
    }
    issue_session(&state, user_id, &email).await
}

async fn issue_session(state: &AppState, user_id: i64, email: &str) -> Response {
    let token = auth::new_token();
    let now = db::now();
    let ok = sqlx::query(
        "INSERT INTO sessions (token, user_id, created_at, expires_at) VALUES (?, ?, ?, ?)",
    )
    .bind(&token)
    .bind(user_id)
    .bind(now)
    .bind(now + auth::TTL_SECS)
    .execute(&state.db)
    .await;

    match ok {
        Ok(_) => session_response(token, user_id, email),
        Err(e) => {
            tracing::error!(%e, "session insert failed");
            bad(
                StatusCode::INTERNAL_SERVER_ERROR,
                "db_error",
                "gagal membuat session",
            )
        }
    }
}

pub async fn logout(State(state): State<AppState>, Auth(s): Auth) -> Response {
    let _ = sqlx::query("DELETE FROM sessions WHERE token = ?")
        .bind(&s.token)
        .execute(&state.db)
        .await;
    let mut res = StatusCode::NO_CONTENT.into_response();
    if let Ok(v) = axum::http::HeaderValue::from_str(&auth::clear_cookie_header()) {
        res.headers_mut().insert(header::SET_COOKIE, v);
    }
    res
}

pub async fn me(Auth(Session { user_id, email, .. }): Auth) -> Response {
    Json(json!({ "user": { "id": user_id, "email": email } })).into_response()
}

/// CSRF defence for cookie auth: state-changing requests must come from our own origin.
/// `SameSite=Strict` already blocks cross-site form posts; this covers old browsers and
/// same-site subdomain attacks. Requests without Origin (curl, tests) are allowed.
pub fn origin_ok(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else {
        return true;
    };
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
        .is_some_and(|o| o == host)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn email_validation() {
        assert!(valid_email("a@b.c"));
        assert!(!valid_email("nope"));
        assert!(!valid_email("a b@c.d"));
        assert!(!valid_email("a@b@c"));
        assert!(!valid_email(""));
    }

    #[test]
    fn origin_must_match_host() {
        let mut h = HeaderMap::new();
        h.insert(header::HOST, HeaderValue::from_static("app.test"));
        h.insert(header::ORIGIN, HeaderValue::from_static("https://app.test"));
        assert!(origin_ok(&h));

        h.insert(
            header::ORIGIN,
            HeaderValue::from_static("https://evil.test"),
        );
        assert!(!origin_ok(&h));

        let empty = HeaderMap::new();
        assert!(
            origin_ok(&empty),
            "requests without Origin (curl/CI) stay allowed"
        );
    }
}
