//! `POST /api/proxy/send`: SSRF-guarded, rate-limited, streaming proxy.
//! Fase 3: the client sends a structured request + environment; the server resolves
//! `{{vars}}` so secret values never travel back and forth through the browser.

use crate::auth::Auth;
use crate::db;
use crate::AppState;
use axum::{
    body::Body,
    extract::{ConnectInfo, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use futures_util::StreamExt;
use postmin_core::{
    Auth as CoreAuth, Body as CoreBody, Method, MultipartField as CoreMultipartField,
    Request as CoreRequest, Var,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::time::Duration;

#[derive(Debug, Deserialize)]
pub struct SendRequest {
    pub method: String,
    pub url: String,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    #[serde(default)]
    pub body: Option<String>,
    /// Body type from the editor (`json`, `raw`, `graphql`, `form_urlencoded`). The body
    /// itself already arrives as text; this only decides the Content-Type to derive.
    #[serde(default)]
    pub body_type: Option<String>,
    /// Form fields sent *unencoded* so `apply_body` can resolve `{{vars}}` first and then
    /// encode. Pre-encoding them in the browser hid the placeholders (%7B%7Btoken%7D%7D)
    /// from the resolver, so environment values never reached the target.
    #[serde(default)]
    pub body_fields: Option<BTreeMap<String, String>>,
    /// Multipart fields, dikirim terstruktur (bukan teks) supaya server bisa me-resolve
    /// `{{var}}` per field dan menghitung boundary dari isi.
    #[serde(default)]
    pub multipart: Option<Vec<CoreMultipartField>>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    #[serde(default = "yes")]
    pub follow_redirects: bool,
    #[serde(default = "yes")]
    pub verify_tls: bool,
    /// Variables from the active environment. `secret: true` values are used here and
    /// never echoed; the client keeps them masked.
    #[serde(default)]
    pub vars: BTreeMap<String, Var>,
    /// Workspace to record history in; omitted = no history (e.g. unsaved request).
    #[serde(default)]
    pub workspace_id: Option<i64>,
    #[serde(default)]
    pub request_name: String,
    /// Auth is applied server-side so the derived header (and any secret in it) never
    /// round-trips through the browser.
    #[serde(default)]
    pub auth: Option<CoreAuth>,
    /// Header + auth level koleksi. Request yang sedang diedit bisa belum tersimpan, jadi
    /// browser mengirim default koleksi yang aktif dan server menggabungkannya di sini.
    #[serde(default)]
    pub collection_headers: BTreeMap<String, String>,
    #[serde(default)]
    pub collection_auth: CoreAuth,
    /// Run `pre_request` before sending. The script's `pm.environment.set` values are
    /// returned in `x-postmin-script` so the UI can persist them deliberately.
    #[serde(default)]
    pub pre_request: String,
    /// Skip scripts entirely (still allowed, but nothing executes).
    #[serde(default = "yes")]
    pub scripts: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Serialize)]
pub struct ApiError {
    pub error: &'static str,
    pub message: String,
}

fn err(status: StatusCode, error: &'static str, message: impl Into<String>) -> Response {
    (
        status,
        Json(ApiError {
            error,
            message: message.into(),
        }),
    )
        .into_response()
}

fn client_key(addr: &SocketAddr, headers: &HeaderMap) -> String {
    headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| addr.ip().to_string())
}

pub async fn send(
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    auth: Option<Auth>,
    headers: HeaderMap,
    Json(req): Json<SendRequest>,
) -> Response {
    let key = client_key(&addr, &headers);
    if !state.limiter.allow(&key) {
        return err(StatusCode::TOO_MANY_REQUESTS, "rate_limited", "slow down");
    }

    let method = req.method.to_uppercase();
    let method_enum = match method.as_str() {
        "GET" => Method::Get,
        "POST" => Method::Post,
        "PUT" => Method::Put,
        "PATCH" => Method::Patch,
        "DELETE" => Method::Delete,
        "HEAD" => Method::Head,
        "OPTIONS" => Method::Options,
        other => {
            return err(
                StatusCode::BAD_REQUEST,
                "bad_method",
                format!("unsupported method {other}"),
            )
        }
    };
    if req.url.len() > 8192 {
        return err(StatusCode::BAD_REQUEST, "bad_url", "url too long");
    }

    // Secret values never travel through the browser: the client sends `secret: true`
    // with an empty value, and we decrypt the real one from `secret_vars`.
    let mut vars = req.vars.clone();
    if vars.values().any(|v| v.secret && v.value.is_empty()) {
        if let Some(ws) = req.workspace_id {
            let env_id: Option<i64> = sqlx::query_scalar(
                "SELECT id FROM environments WHERE workspace_id = ? ORDER BY id LIMIT 1",
            )
            .bind(ws)
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten();
            if let Some(env_id) = env_id {
                if let Ok(secrets) =
                    crate::routes_share::load_secrets(&state.db, &state.secrets, env_id).await
                {
                    for (k, v) in secrets {
                        vars.insert(k, v);
                    }
                }
            }
        }
    }

    // A pre-request script may set variables (auth tokens, request ids). It runs before
    // rendering so its writes apply to this very request. Nothing it does can escape:
    // no network, no filesystem, memory and time are capped.
    let mut script_result = None;
    if req.scripts && !req.pre_request.trim().is_empty() {
        let host = postmin_core::Host {
            method: method.clone(),
            url: postmin_core::mask_url(&req.url),
            ..Default::default()
        };
        let out = postmin_core::script::run(&req.pre_request, &host, &vars, Duration::from_secs(5));
        if let Some(e) = &out.error {
            return err(StatusCode::BAD_REQUEST, "script_error", e.clone());
        }
        out.apply_to(&mut vars);
        script_result = Some(out);
    }

    // Resolve `{{var}}` server-side.
    let mut core_req = CoreRequest {
        name: req.request_name.clone(),
        method: method_enum,
        url: req.url.clone(),
        headers: req.headers.iter().cloned().collect(),
        auth: req.auth.clone(),
        body: match (req.body_type.as_deref(), &req.body_fields) {
            // Resolve then encode, per field, so `{{token}}` from the environment lands in
            // the value instead of staying percent-encoded in the browser.
            (Some("form_urlencoded"), Some(fields)) if !fields.is_empty() => {
                Some(CoreBody::FormUrlencoded {
                    fields: fields.clone(),
                })
            }
            (Some("multipart"), _) => Some(CoreBody::Multipart {
                fields: req.multipart.clone().unwrap_or_default(),
            }),
            _ => req
                .body
                .as_ref()
                .map(|b| CoreBody::Raw { content: b.clone() }),
        },
        ..Default::default()
    };
    // The client already encoded the body for its type (`buildBody` in the UI); only the
    // Content-Type was missing, because every body arrived as `Raw`. An explicit header wins.
    let derived = match req.body_type.as_deref() {
        Some("json") | Some("graphql") => Some("application/json"),
        Some("form_urlencoded") => Some("application/x-www-form-urlencoded"),
        _ => None,
    };
    if let (Some(ct), true, false) = (
        derived,
        req.body.is_some() || req.body_fields.as_ref().is_some_and(|f| !f.is_empty()),
        req.headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("content-type")),
    ) {
        core_req
            .headers
            .insert("content-type".to_string(), ct.to_string());
    }
    let rendered = postmin_core::render_with_defaults(
        &core_req,
        &[&vars],
        Some(&postmin_core::Defaults {
            headers: req.collection_headers.clone(),
            auth: req.collection_auth.clone(),
        }),
    );

    let timeout_ms = req
        .timeout_ms
        .unwrap_or(state.cfg.default_timeout_ms)
        .clamp(1, state.cfg.max_timeout_ms);

    let prepared = postmin_proxy::Prepared {
        method: method.clone(),
        url: rendered.url.clone(),
        headers: rendered.headers.clone(),
        body: rendered.body.clone(),
        timeout: Duration::from_millis(timeout_ms),
        follow_redirects: req.follow_redirects,
        verify_tls: req.verify_tls,
    };

    let started = std::time::Instant::now();
    let (resp, timings, audit) = match postmin_proxy::send(&state.client, &prepared).await {
        Ok(v) => v,
        Err(e @ postmin_proxy::SendError::Guard(_)) => {
            tracing::warn!(target: "audit", %e, "blocked outbound request");
            return err(StatusCode::FORBIDDEN, "blocked_target", e.to_string());
        }
        Err(e) => return err(StatusCode::BAD_GATEWAY, "upstream_error", e.to_string()),
    };
    for a in &audit {
        tracing::info!(target: "audit", method = %a.method, host = %a.host, status = a.status,
            redirects = a.redirects, elapsed_ms = a.elapsed_ms, "proxy send");
    }

    let status = resp.status();
    let upstream = resp.headers().clone();
    let size_hint = resp.content_length();
    let max = state.cfg.max_response_bytes;

    // Byte budget applies to the body actually read, not the declared Content-Length.
    let stream = resp.bytes_stream().scan(0u64, move |seen, chunk| {
        *seen += chunk.as_ref().map(|c| c.len() as u64).unwrap_or(0);
        let stop = *seen > max;
        std::future::ready((!stop).then(|| chunk.map_err(|e| std::io::Error::other(e.to_string()))))
    });

    // History is best-effort: a logging failure must never break the response.
    if let Some(ws) = req.workspace_id {
        let user_id = auth.map(|a| a.0.user_id);
        let method_s = method.clone();
        let url = postmin_core::mask_url(&rendered.url);
        let name = req.request_name.clone();
        let db = state.db.clone();
        let status_code = status.as_u16() as i64;
        let duration = started.elapsed().as_millis() as i64;
        let size = size_hint.map(|s| s as i64);
        tokio::spawn(async move {
            let _ = sqlx::query(
                "INSERT INTO history (workspace_id, user_id, method, url, status, duration_ms, \
                 size_bytes, request_name, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(ws)
            .bind(user_id)
            .bind(method_s)
            .bind(url)
            .bind(status_code)
            .bind(duration)
            .bind(size)
            .bind(name)
            .bind(db::now())
            .execute(&db)
            .await;
        });
    }

    let mut out = Response::new(Body::from_stream(stream));
    *out.status_mut() = status;
    let h = out.headers_mut();
    for (k, v) in upstream.iter() {
        if matches!(
            k.as_str(),
            "content-length" | "transfer-encoding" | "connection" | "content-encoding"
        ) {
            continue;
        }
        h.insert(k.clone(), v.clone());
    }
    let meta = serde_json::json!({
        "status": status.as_u16(),
        "size": size_hint,
        "size_limit": max,
        "timings": timings,
        "missing_vars": rendered.missing,
    });
    if let Ok(v) = HeaderValue::from_str(&meta.to_string()) {
        h.insert("x-postmin-meta", v);
    }
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Some(out) = &script_result {
        // A script can write a variable the environment marks as secret. That value must not
        // travel back to the browser: report the name, drop the value.
        //
        // Header values are ISO-8859-1 on the wire, so a `bullet` mask cannot be used here:
        // clients decode those bytes as latin-1 and render mojibake. Secret names go into
        // `masked` instead, which is pure ASCII and unambiguous.
        let mut set: BTreeMap<&String, &String> = BTreeMap::new();
        let mut masked: Vec<&String> = Vec::new();
        for (k, v) in &out.set {
            if vars.get(k).map(|x| x.secret).unwrap_or(false) {
                masked.push(k);
            } else {
                set.insert(k, v);
            }
        }
        let payload = serde_json::json!({
            "set": set,
            "masked": masked,
            "unset": out.unset,
            "logs": out.logs,
        });
        if let Ok(v) = HeaderValue::from_str(&payload.to_string()) {
            h.insert("x-postmin-script", v);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addr() -> SocketAddr {
        "1.2.3.4:5000".parse().unwrap()
    }

    #[test]
    fn forwarded_for_wins_over_peer() {
        let mut h = HeaderMap::new();
        h.insert(
            "x-forwarded-for",
            HeaderValue::from_static("9.9.9.9, 10.0.0.1"),
        );
        assert_eq!(client_key(&addr(), &h), "9.9.9.9");
        assert_eq!(client_key(&addr(), &HeaderMap::new()), "1.2.3.4");
    }

    #[test]
    fn request_defaults_keep_redirects_and_tls_on() {
        let r: SendRequest =
            serde_json::from_str(r#"{"method":"GET","url":"https://x.test"}"#).unwrap();
        assert!(r.follow_redirects && r.verify_tls && r.body.is_none());
        assert!(r.vars.is_empty());
    }
}
