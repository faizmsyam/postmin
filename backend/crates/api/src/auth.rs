//! Password hashing (argon2id), opaque session tokens, and session lookup.

use crate::db::Db;
use argon2::password_hash::{
    rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString,
};
use argon2::Argon2;
use axum::extract::FromRequestParts;
use axum::http::{request::Parts, StatusCode};
use axum::response::{IntoResponse, Response};

pub const COOKIE: &str = "postmin_session";
pub const TTL_SECS: i64 = 60 * 60 * 24 * 30;

pub fn hash_password(pw: &str) -> Result<String, String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(pw.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| e.to_string())
}

pub fn verify_password(pw: &str, hash: &str) -> bool {
    PasswordHash::new(hash)
        .map(|h| Argon2::default().verify_password(pw.as_bytes(), &h).is_ok())
        .unwrap_or(false)
}

/// 256-bit hex from the OS RNG. Opaque: no user data inside the token.
pub fn new_token() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn cookie_header(token: &str) -> String {
    // SameSite=Strict + HttpOnly: token tidak bisa dibaca JS dan tidak ikut cross-site.
    format!("{COOKIE}={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={TTL_SECS}")
}

pub fn clear_cookie_header() -> String {
    format!("{COOKIE}=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0")
}

fn parse_cookie(header: &str) -> Option<&str> {
    header.split(';').find_map(|part| {
        let (k, v) = part.split_once('=')?;
        (k.trim() == COOKIE).then(|| v.trim())
    })
}

pub struct Session {
    pub token: String,
    pub user_id: i64,
    pub email: String,
}

/// Extractor: 401 kalau tidak ada session valid.
pub struct Auth(pub Session);

/// `Option<Auth>` works too: the proxy endpoint serves anonymous users and just
/// skips history attribution for them.
impl axum::extract::OptionalFromRequestParts<crate::AppState> for Auth {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &crate::AppState,
    ) -> Result<Option<Self>, Self::Rejection> {
        Ok(
            <Auth as FromRequestParts<crate::AppState>>::from_request_parts(parts, state)
                .await
                .ok(),
        )
    }
}

impl FromRequestParts<crate::AppState> for Auth {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &crate::AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = parts
            .headers
            .get(axum::http::header::COOKIE)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_cookie)
            .map(str::to_string)
            .ok_or_else(|| unauthorized("no session"))?;

        let row: Option<(i64, String)> = sqlx::query_as(
            "SELECT s.user_id, u.email FROM sessions s JOIN users u ON u.id = s.user_id \
             WHERE s.token = ? AND s.expires_at > ?",
        )
        .bind(&token)
        .bind(crate::db::now())
        .fetch_optional(&state.db)
        .await
        .map_err(|e| {
            tracing::error!(%e, "session lookup failed");
            (StatusCode::INTERNAL_SERVER_ERROR, "db error").into_response()
        })?;

        let (user_id, email) = row.ok_or_else(|| unauthorized("invalid or expired session"))?;
        Ok(Auth(Session {
            token,
            user_id,
            email,
        }))
    }
}

fn unauthorized(msg: &str) -> Response {
    (
        StatusCode::UNAUTHORIZED,
        axum::Json(serde_json::json!({ "error": "unauthorized", "message": msg })),
    )
        .into_response()
}

/// Role of `user` in `workspace`, or None if not a member.
pub async fn role_in(
    db: &Db,
    user_id: i64,
    workspace_id: i64,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT role FROM workspace_members WHERE workspace_id = ? AND user_id = ?")
        .bind(workspace_id)
        .bind(user_id)
        .fetch_optional(db)
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_roundtrip_and_rejection() {
        let h = hash_password("s3cret!").unwrap();
        assert!(h.starts_with("$argon2id$"));
        assert!(verify_password("s3cret!", &h));
        assert!(!verify_password("wrong", &h));
        assert!(!verify_password("s3cret!", "not-a-hash"));
    }

    #[test]
    fn tokens_are_unique_and_opaque() {
        let a = new_token();
        let b = new_token();
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn cookie_parse_ignores_other_cookies() {
        assert_eq!(
            parse_cookie("a=1; postmin_session=deadbeef; b=2"),
            Some("deadbeef")
        );
        assert_eq!(parse_cookie("a=1"), None);
        assert!(cookie_header("t").contains("HttpOnly"));
        assert!(cookie_header("t").contains("SameSite=Strict"));
    }
}
