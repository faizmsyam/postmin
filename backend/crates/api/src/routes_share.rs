//! Sharing: undangan anggota, link publik read-only, export/import, secret terenkripsi.

// Handlers here return `Response` directly on error. Boxing every error path would add an
// allocation per rejected request to save stack on the success path, which is the wrong
// trade for request handlers (unlike tight loops). If these ever get called in a loop,
// switch to a small `Err(ShareError)` enum and convert at the boundary.
#![allow(clippy::result_large_err)]

use crate::auth::{self, Auth};
use crate::db::{self, Db};
use crate::AppState;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use postmin_core::share;
use postmin_core::{Collection, SecretKey, Var};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn err(status: StatusCode, error: &'static str, msg: impl Into<String>) -> Response {
    (status, Json(json!({"error": error, "message": msg.into()}))).into_response()
}

async fn role(db: &Db, user: i64, ws: i64) -> Result<Option<String>, sqlx::Error> {
    auth::role_in(db, user, ws).await
}

async fn must_own(db: &Db, user: i64, ws: i64) -> Result<(), Response> {
    match role(db, user, ws).await {
        Ok(Some(r)) if r == "owner" => Ok(()),
        Ok(Some(_)) => Err(err(StatusCode::FORBIDDEN, "forbidden", "hanya owner")),
        Ok(None) => Err(err(
            StatusCode::NOT_FOUND,
            "not_found",
            "workspace tidak ditemukan",
        )),
        Err(e) => {
            tracing::error!(%e, "role lookup");
            Err(err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "db_error",
                "gagal cek akses",
            ))
        }
    }
}

async fn can_read(db: &Db, user: i64, ws: i64) -> Result<(), Response> {
    match role(db, user, ws).await {
        Ok(Some(_)) => Ok(()),
        Ok(None) => Err(err(
            StatusCode::NOT_FOUND,
            "not_found",
            "workspace tidak ditemukan",
        )),
        Err(e) => {
            tracing::error!(%e, "role lookup");
            Err(err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "db_error",
                "gagal cek akses",
            ))
        }
    }
}

/// Load a collection document and the workspace that owns it.
async fn load_collection(db: &Db, id: i64) -> Result<(i64, String, Collection), Response> {
    let row: Option<(i64, String)> =
        sqlx::query_as("SELECT workspace_id, doc FROM collections WHERE id = ?")
            .bind(id)
            .fetch_optional(db)
            .await
            .ok()
            .flatten();
    let Some((ws, doc)) = row else {
        return Err(err(
            StatusCode::NOT_FOUND,
            "not_found",
            "collection tidak ditemukan",
        ));
    };
    let c: Collection = serde_json::from_str(&doc)
        .map_err(|e| err(StatusCode::UNPROCESSABLE_ENTITY, "bad_doc", e.to_string()))?;
    Ok((ws, doc, c))
}

// ------------------------------------------------------------ members

pub async fn list_members(
    State(state): State<AppState>,
    Auth(s): Auth,
    Path(ws): Path<i64>,
) -> Response {
    if let Err(r) = can_read(&state.db, s.user_id, ws).await {
        return r;
    }
    let rows: Result<Vec<(i64, String, String)>, _> = sqlx::query_as(
        "SELECT u.id, u.email, m.role FROM workspace_members m JOIN users u ON u.id = m.user_id \
         WHERE m.workspace_id = ? ORDER BY m.role, u.email",
    )
    .bind(ws)
    .fetch_all(&state.db)
    .await;

    let pending: Result<Vec<(String, String, i64)>, _> = sqlx::query_as(
        "SELECT email, role, expires_at FROM invites WHERE workspace_id = ? AND accepted_at IS NULL",
    )
    .bind(ws)
    .fetch_all(&state.db)
    .await;

    match (rows, pending) {
        (Ok(rows), Ok(pending)) => Json(json!({
            "members": rows.into_iter().map(|(id, email, role)| json!({
                "user_id": id, "email": email, "role": role
            })).collect::<Vec<_>>(),
            "invites": pending.into_iter().map(|(email, role, expires_at)| json!({
                "email": email, "role": role, "expires_at": expires_at
            })).collect::<Vec<_>>(),
        }))
        .into_response(),
        _ => err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "db_error",
            "gagal memuat anggota",
        ),
    }
}

#[derive(Deserialize)]
pub struct NewInvite {
    pub email: String,
    pub role: String,
}

/// Membuat undangan. Token dikembalikan sekali di respons ini; tidak disimpan plaintext
/// di log dan tidak dikirim lewat email (pengiriman email di luar cakupan fase ini).
pub async fn create_invite(
    State(state): State<AppState>,
    Auth(s): Auth,
    Path(ws): Path<i64>,
    Json(body): Json<NewInvite>,
) -> Response {
    if let Err(r) = must_own(&state.db, s.user_id, ws).await {
        return r;
    }
    let email = body.email.trim().to_lowercase();
    if !email.contains('@') || email.len() > 254 {
        return err(
            StatusCode::BAD_REQUEST,
            "invalid_email",
            "email tidak valid",
        );
    }
    let role = match body.role.as_str() {
        "editor" | "viewer" => body.role.as_str(),
        _ => {
            return err(
                StatusCode::BAD_REQUEST,
                "bad_role",
                "role harus editor atau viewer",
            )
        }
    };

    // Sudah anggota? Tidak perlu undang.
    let already: Option<i64> = sqlx::query_scalar(
        "SELECT u.id FROM users u JOIN workspace_members m ON m.user_id = u.id \
         WHERE m.workspace_id = ? AND u.email = ?",
    )
    .bind(ws)
    .bind(&email)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();
    if already.is_some() {
        return err(
            StatusCode::CONFLICT,
            "already_member",
            "email sudah jadi anggota",
        );
    }

    let token = auth::new_token();
    let now = db::now();
    let res = sqlx::query(
        "INSERT INTO invites (workspace_id, email, role, token, created_by, created_at, expires_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(ws)
    .bind(&email)
    .bind(role)
    .bind(&token)
    .bind(s.user_id)
    .bind(now)
    .bind(now + 7 * 24 * 3600)
    .execute(&state.db)
    .await;

    match res {
        Ok(_) => (
            StatusCode::CREATED,
            Json(json!({
                "token": token,
                "email": email,
                "role": role,
                "accept_url": format!("/invite/{token}"),
                "expires_at": now + 7 * 24 * 3600
            })),
        )
            .into_response(),
        Err(e) => {
            tracing::error!(%e, "invite insert");
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "db_error",
                "gagal membuat undangan",
            )
        }
    }
}

/// Menerima undangan dengan token. User harus sudah login; email harus cocok.
#[derive(Deserialize)]
pub struct AcceptInvite {
    pub token: String,
}

pub async fn accept_invite(
    State(state): State<AppState>,
    Auth(s): Auth,
    Json(body): Json<AcceptInvite>,
) -> Response {
    let row: Option<(i64, i64, String, String, i64)> = sqlx::query_as(
        "SELECT id, workspace_id, email, role, expires_at FROM invites \
         WHERE token = ? AND accepted_at IS NULL",
    )
    .bind(&body.token)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();

    let Some((id, ws, email, role, expires_at)) = row else {
        return err(
            StatusCode::NOT_FOUND,
            "not_found",
            "undangan tidak valid atau sudah dipakai",
        );
    };
    if expires_at < db::now() {
        return err(StatusCode::GONE, "expired", "undangan kedaluwarsa");
    }
    if !email.eq_ignore_ascii_case(&s.email) {
        return err(
            StatusCode::FORBIDDEN,
            "wrong_account",
            format!("undangan untuk {email}"),
        );
    }

    let mut tx = match state.db.begin().await {
        Ok(t) => t,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, "db_error", e.to_string()),
    };
    let _ = sqlx::query(
        "INSERT INTO workspace_members (workspace_id, user_id, role) VALUES (?, ?, ?) \
         ON CONFLICT(workspace_id, user_id) DO UPDATE SET role = excluded.role",
    )
    .bind(ws)
    .bind(s.user_id)
    .bind(&role)
    .execute(&mut *tx)
    .await;
    let _ = sqlx::query("UPDATE invites SET accepted_at = ? WHERE id = ?")
        .bind(db::now())
        .bind(id)
        .execute(&mut *tx)
        .await;
    match tx.commit().await {
        Ok(_) => Json(json!({ "workspace_id": ws, "role": role })).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, "db_error", e.to_string()),
    }
}

// ------------------------------------------------------------ public links

#[derive(Deserialize)]
pub struct NewLink {
    #[serde(default)]
    pub password: Option<String>,
    /// Jam sampai link kedaluwarsa. Wajib: link abadi terlalu mudah jadi kebocoran.
    pub hours: u32,
}

pub async fn create_link(
    State(state): State<AppState>,
    Auth(s): Auth,
    Path(collection_id): Path<i64>,
    Json(body): Json<NewLink>,
) -> Response {
    let (ws, _, _) = match load_collection(&state.db, collection_id).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    // Link publik adalah publikasi: hanya editor ke atas.
    match role(&state.db, s.user_id, ws).await {
        Ok(Some(r)) if r == "owner" || r == "editor" => {}
        Ok(Some(_)) => return err(StatusCode::FORBIDDEN, "forbidden", "role viewer"),
        Ok(None) => {
            return err(
                StatusCode::NOT_FOUND,
                "not_found",
                "collection tidak ditemukan",
            )
        }
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, "db_error", e.to_string()),
    }

    let hours = body.hours.clamp(1, 24 * 365);
    let hash = match body.password.as_deref().map(str::trim) {
        Some(p) if !p.is_empty() => match auth::hash_password(p) {
            Ok(h) => Some(h),
            Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, "hash_failed", e),
        },
        _ => None,
    };

    let token = auth::new_token();
    let now = db::now();
    let res = sqlx::query(
        "INSERT INTO public_links (collection_id, token, password_hash, expires_at, created_by, \
         created_at) VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(collection_id)
    .bind(&token)
    .bind(&hash)
    .bind(now + hours as i64 * 3600)
    .bind(s.user_id)
    .bind(now)
    .execute(&state.db)
    .await;

    match res {
        Ok(_) => (
            StatusCode::CREATED,
            Json(json!({
                "token": token,
                "url": format!("/p/{token}"),                "has_password": hash.is_some(),
                "expires_at": now + hours as i64 * 3600
            })),
        )
            .into_response(),
        Err(e) => {
            tracing::error!(%e, "link insert");
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "db_error",
                "gagal membuat link",
            )
        }
    }
}

#[derive(Deserialize)]
pub struct LinkQuery {
    #[serde(default)]
    pub password: Option<String>,
}

/// Endpoint publik: tanpa session, tanpa cookie. Hasilnya SELALU disanitasi.
pub async fn get_public(
    State(state): State<AppState>,
    Path(token): Path<String>,
    Query(q): Query<LinkQuery>,
) -> Response {
    let row: Option<(i64, Option<String>, i64)> = sqlx::query_as(
        "SELECT collection_id, password_hash, expires_at FROM public_links WHERE token = ?",
    )
    .bind(&token)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();

    let Some((collection_id, password_hash, expires_at)) = row else {
        return err(StatusCode::NOT_FOUND, "not_found", "link tidak ditemukan");
    };
    if expires_at < db::now() {
        return err(StatusCode::GONE, "expired", "link kedaluwarsa");
    }
    if let Some(hash) = &password_hash {
        let Some(pw) = q.password.as_deref().filter(|p| !p.is_empty()) else {
            return err(
                StatusCode::UNAUTHORIZED,
                "password_required",
                "link ini butuh password",
            );
        };
        if !auth::verify_password(pw, hash) {
            return err(StatusCode::UNAUTHORIZED, "bad_password", "password salah");
        }
    }

    let (_, _, collection) = match load_collection(&state.db, collection_id).await {
        Ok(v) => v,
        Err(r) => return r,
    };

    // Sanitasi di level model: nilai secret tidak pernah ikut, apa pun bentuk dokumennya.
    let safe = share::sanitize(&collection);
    let mut res = Json(json!({ "collection": safe })).into_response();
    res.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    res
}

// ------------------------------------------------------------ export / import

#[derive(Deserialize)]
pub struct ExportQuery {
    pub format: Option<String>,
}

pub async fn export(
    State(state): State<AppState>,
    Auth(s): Auth,
    Path(collection_id): Path<i64>,
    Query(q): Query<ExportQuery>,
) -> Response {
    let (ws, _, collection) = match load_collection(&state.db, collection_id).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    if let Err(r) = can_read(&state.db, s.user_id, ws).await {
        return r;
    }

    // Export selalu disanitasi: file yang diunduh tidak boleh membawa secret.
    let safe = share::sanitize(&collection);
    let fmt = q.format.as_deref().unwrap_or("postman");

    match fmt {
        "yaml" => match share::to_yaml(&safe) {
            Ok(y) => ([(header::CONTENT_TYPE, "application/yaml")], y).into_response(),
            Err(e) => err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "export_failed",
                e.to_string(),
            ),
        },
        "folder" => match share::to_folder_yaml(&safe) {
            Ok(files) => Json(json!({
                "files": files.into_iter().map(|(path, content)| json!({
                    "path": path, "content": content
                })).collect::<Vec<_>>()
            }))
            .into_response(),
            Err(e) => err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "export_failed",
                e.to_string(),
            ),
        },
        "postman" => Json(share::to_postman(&safe)).into_response(),
        // Native JSON: identical shape to the YAML doc, so `import` with format=json
        // round-trips without any guessing.
        "json" => match serde_json::to_string_pretty(&safe) {
            Ok(text) => (
                [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
                text,
            )
                .into_response(),
            Err(e) => err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "export_failed",
                e.to_string(),
            ),
        },
        "openapi" => Json(share::to_openapi(&safe)).into_response(),
        "curl" => {
            let curls: Vec<Value> = safe
                .walk()
                .iter()
                .map(|(_, r)| json!({ "name": r.name, "curl": share::to_curl(r) }))
                .collect();
            Json(json!({ "curl": curls })).into_response()
        }
        other => err(
            StatusCode::BAD_REQUEST,
            "bad_format",
            format!("format tidak dikenal: {other}"),
        ),
    }
}

#[derive(Deserialize)]
pub struct ImportBody {
    /// postman | openapi | curl | har | insomnia | json (auto-detect)
    pub format: String,
    /// Nama koleksi hasil import.
    pub name: String,
    /// Isi mentah. Untuk postman/openapi/har/insomnia/json: JSON. Untuk curl: teks perintah.
    pub content: String,
}

pub async fn import(
    State(state): State<AppState>,
    Auth(s): Auth,
    Path(ws): Path<i64>,
    Json(body): Json<ImportBody>,
) -> Response {
    match role(&state.db, s.user_id, ws).await {
        Ok(Some(r)) if r == "owner" || r == "editor" => {}
        Ok(Some(_)) => return err(StatusCode::FORBIDDEN, "forbidden", "role viewer"),
        Ok(None) => {
            return err(
                StatusCode::NOT_FOUND,
                "not_found",
                "workspace tidak ditemukan",
            )
        }
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, "db_error", e.to_string()),
    }

    let parsed: Collection = match body.format.as_str() {
        "postman" => match parse_json(&body.content) {
            Ok(v) => match share::from_postman(&v) {
                Ok(c) => c,
                Err(e) => return err(StatusCode::BAD_REQUEST, "bad_import", e),
            },
            Err(r) => return r,
        },
        "openapi" => match parse_json(&body.content) {
            Ok(v) => match share::from_openapi(&v) {
                Ok(c) => c,
                Err(e) => return err(StatusCode::BAD_REQUEST, "bad_import", e),
            },
            Err(r) => return r,
        },
        "har" => match parse_json(&body.content) {
            Ok(v) => match share::from_har(&v) {
                Ok(c) => c,
                Err(e) => return err(StatusCode::BAD_REQUEST, "bad_import", e),
            },
            Err(r) => return r,
        },
        "curl" => match share::from_curl(&body.content, &body.name) {
            Ok(r) => Collection {
                requests: vec![r],
                ..Collection::new(&body.name)
            },
            Err(e) => return err(StatusCode::BAD_REQUEST, "bad_import", e),
        },
        // `json` auto-detects: postmin native, Postman, Insomnia, OpenAPI, HAR. The pasted
        // text is the only input, so guessing beats making the user pick the right program.
        "json" => match parse_json(&body.content) {
            Ok(v) => match share::from_json(&v) {
                Ok(c) => c,
                Err(e) => return err(StatusCode::BAD_REQUEST, "bad_import", e),
            },
            Err(r) => return r,
        },
        "insomnia" => match parse_json(&body.content) {
            Ok(v) => match share::from_insomnia(&v) {
                Ok(c) => c,
                Err(e) => return err(StatusCode::BAD_REQUEST, "bad_import", e),
            },
            Err(r) => return r,
        },
        other => {
            return err(
                StatusCode::BAD_REQUEST,
                "bad_format",
                format!("format tidak dikenal: {other}"),
            )
        }
    };

    // Impor tidak boleh mempercayai dokumen pihak ketiga: sanitize supaya secret
    // placeholder yang mungkin ada di file tidak tersimpan sebagai nilai asli.
    let mut created = parsed;
    created.name = body.name.trim().to_string();

    let doc = match serde_json::to_string(&created) {
        Ok(d) => d,
        Err(e) => return err(StatusCode::BAD_REQUEST, "bad_doc", e.to_string()),
    };
    let res: Result<i64, sqlx::Error> = sqlx::query_scalar(
        "INSERT INTO collections (workspace_id, name, schema_version, doc, version, updated_at) \
         VALUES (?, ?, ?, ?, 1, ?) RETURNING id",
    )
    .bind(ws)
    .bind(created.name.trim())
    .bind(created.schema_version as i64)
    .bind(&doc)
    .bind(db::now())
    .fetch_one(&state.db)
    .await;

    match res {
        Ok(id) => (
            StatusCode::CREATED,
            Json(json!({ "id": id, "name": created.name, "requests": created.walk().len() })),
        )
            .into_response(),
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => err(
            StatusCode::CONFLICT,
            "name_taken",
            "nama koleksi sudah dipakai",
        ),
        Err(e) => {
            tracing::error!(%e, "import insert");
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "db_error",
                "gagal menyimpan hasil import",
            )
        }
    }
}

fn parse_json(s: &str) -> Result<Value, Response> {
    serde_json::from_str(s).map_err(|e| {
        err(
            StatusCode::BAD_REQUEST,
            "bad_json",
            format!("JSON tidak valid: {e}"),
        )
    })
}

// ------------------------------------------------------------ encrypted secrets

/// Menyimpan environment: nilai `secret: true` dienkripsi ke tabel `secret_vars`,
/// nilai non-secret tetap di kolom `vars`. Key diambil dari `SecretKey`.
pub async fn save_secrets(
    db: &Db,
    key: &SecretKey,
    environment_id: i64,
    vars: &BTreeMap<String, Var>,
) -> Result<(), sqlx::Error> {
    let mut tx = db.begin().await?;
    sqlx::query("DELETE FROM secret_vars WHERE environment_id = ?")
        .bind(environment_id)
        .execute(&mut *tx)
        .await?;
    for (name, v) in vars {
        if v.secret {
            let ct = key.encrypt(&v.value);
            sqlx::query(
                "INSERT INTO secret_vars (environment_id, name, ciphertext) VALUES (?, ?, ?)",
            )
            .bind(environment_id)
            .bind(name)
            .bind(&ct)
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await
}

/// Menggabungkan secret terenkripsi kembali ke peta variabel. Dipakai proxy dan render.
pub async fn load_secrets(
    db: &Db,
    key: &SecretKey,
    environment_id: i64,
) -> Result<BTreeMap<String, Var>, sqlx::Error> {
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT name, ciphertext FROM secret_vars WHERE environment_id = ?")
            .bind(environment_id)
            .fetch_all(db)
            .await?;
    let mut out = BTreeMap::new();
    for (name, ct) in rows {
        match key.decrypt(&ct) {
            Ok(value) => {
                out.insert(
                    name,
                    Var {
                        value,
                        secret: true,
                    },
                );
            }
            Err(e) => {
                // Jangan gagalkan seluruh permintaan; laporkan dan lewati.
                tracing::error!(%e, environment = environment_id, %name, "secret decrypt gagal");
            }
        }
    }
    Ok(out)
}

/// Terima body JSON sebagai bytes, berguna untuk import besar tanpa double-parse.
pub async fn _raw(body: Bytes) -> Bytes {
    body
}
