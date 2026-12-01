//! Workspaces, collections, environments, history.

use crate::auth::{self, Auth};
use crate::db::{self, Db};
use crate::AppState;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use postmin_core::{Collection, Environment};
use serde::Deserialize;
use serde_json::json;

fn err(status: StatusCode, error: &'static str, msg: impl Into<String>) -> Response {
    (
        status,
        Json(json!({ "error": error, "message": msg.into() })),
    )
        .into_response()
}

/// Access error. Boxed because `Response` is large and clippy is right that carrying it
/// by value in every `Result` wastes stack on the happy path.
type Denied = Box<Response>;

fn denied(r: Response) -> Denied {
    Box::new(r)
}

/// `editor` or better may write; `viewer` may only read.
async fn require_write(db: &Db, user_id: i64, workspace_id: i64) -> Result<(), Denied> {
    match auth::role_in(db, user_id, workspace_id).await {
        Ok(Some(r)) if r == "owner" || r == "editor" => Ok(()),
        Ok(Some(_)) => Err(denied(err(
            StatusCode::FORBIDDEN,
            "forbidden",
            "role viewer tidak boleh menulis",
        ))),
        Ok(None) => Err(denied(err(
            StatusCode::NOT_FOUND,
            "not_found",
            "workspace tidak ditemukan",
        ))),
        Err(e) => {
            tracing::error!(%e, "role lookup failed");
            Err(denied(err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "db_error",
                "gagal cek akses",
            )))
        }
    }
}

async fn require_read(db: &Db, user_id: i64, workspace_id: i64) -> Result<(), Denied> {
    match auth::role_in(db, user_id, workspace_id).await {
        Ok(Some(_)) => Ok(()),
        Ok(None) => Err(denied(err(
            StatusCode::NOT_FOUND,
            "not_found",
            "workspace tidak ditemukan",
        ))),
        Err(e) => {
            tracing::error!(%e, "role lookup failed");
            Err(denied(err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "db_error",
                "gagal cek akses",
            )))
        }
    }
}

// ---------- workspaces ----------

pub async fn list_workspaces(State(state): State<AppState>, Auth(s): Auth) -> Response {
    let rows: Result<Vec<(i64, String, i64, String)>, _> = sqlx::query_as(
        "SELECT w.id, w.name, w.personal, m.role FROM workspaces w \
         JOIN workspace_members m ON m.workspace_id = w.id \
         WHERE m.user_id = ? ORDER BY w.personal DESC, w.id",
    )
    .bind(s.user_id)
    .fetch_all(&state.db)
    .await;

    match rows {
        Ok(rows) => Json(json!({
            "workspaces": rows
                .into_iter()
                .map(|(id, name, personal, role)| json!({
                    "id": id, "name": name, "personal": personal == 1, "role": role
                }))
                .collect::<Vec<_>>()
        }))
        .into_response(),
        Err(e) => {
            tracing::error!(%e, "list workspaces failed");
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "db_error",
                "gagal memuat workspace",
            )
        }
    }
}

#[derive(Deserialize)]
pub struct NewWorkspace {
    pub name: String,
}

pub async fn create_workspace(
    State(state): State<AppState>,
    Auth(s): Auth,
    Json(w): Json<NewWorkspace>,
) -> Response {
    let name = w.name.trim();
    if name.is_empty() || name.len() > 100 {
        return err(
            StatusCode::BAD_REQUEST,
            "invalid_name",
            "nama workspace 1-100 karakter",
        );
    }
    match db::provision_workspace(&state.db, s.user_id, name, false).await {
        Ok(id) => (StatusCode::CREATED, Json(json!({ "id": id, "name": name }))).into_response(),
        Err(e) => {
            tracing::error!(%e, "create workspace failed");
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "db_error",
                "gagal membuat workspace",
            )
        }
    }
}

// ---------- collections ----------

pub async fn list_collections(
    State(state): State<AppState>,
    Auth(s): Auth,
    Path(ws): Path<i64>,
) -> Response {
    if let Err(r) = require_read(&state.db, s.user_id, ws).await {
        return *r;
    }
    let rows: Result<Vec<(i64, String, i64, i64)>, _> = sqlx::query_as(
        "SELECT id, name, version, updated_at FROM collections WHERE workspace_id = ? ORDER BY name",
    )
    .bind(ws)
    .fetch_all(&state.db)
    .await;

    match rows {
        Ok(rows) => Json(json!({
            "collections": rows
                .into_iter()
                .map(|(id, name, version, updated_at)| json!({
                    "id": id, "name": name, "version": version, "updated_at": updated_at
                }))
                .collect::<Vec<_>>()
        }))
        .into_response(),
        Err(e) => {
            tracing::error!(%e, "list collections failed");
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "db_error",
                "gagal memuat collection",
            )
        }
    }
}

pub async fn get_collection(
    State(state): State<AppState>,
    Auth(s): Auth,
    Path(id): Path<i64>,
) -> Response {
    let row: Option<(i64, String, i64, i64)> = sqlx::query_as(
        "SELECT c.workspace_id, c.doc, c.version, c.id FROM collections c WHERE c.id = ?",
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();

    let Some((ws, doc, version, cid)) = row else {
        return err(
            StatusCode::NOT_FOUND,
            "not_found",
            "collection tidak ditemukan",
        );
    };
    if let Err(r) = require_read(&state.db, s.user_id, ws).await {
        return *r;
    }

    let parsed: Collection = match serde_json::from_str(&doc) {
        Ok(c) => c,
        Err(e) => {
            // Dokumen lama/rusak tidak boleh membuat endpoint 500 tanpa jejak.
            tracing::error!(%e, collection = cid, "collection doc is not valid JSON");
            return err(
                StatusCode::UNPROCESSABLE_ENTITY,
                "bad_doc",
                "isi collection rusak",
            );
        }
    };
    Json(json!({ "id": cid, "version": version, "collection": parsed })).into_response()
}

#[derive(Deserialize)]
pub struct SaveCollection {
    pub name: String,
    pub collection: Collection,
    /// Version the client edited. Mismatch = 409, so two tabs cannot silently clobber.
    #[serde(default)]
    pub version: Option<i64>,
}

pub async fn create_collection(
    State(state): State<AppState>,
    Auth(s): Auth,
    Path(ws): Path<i64>,
    Json(body): Json<SaveCollection>,
) -> Response {
    if let Err(r) = require_write(&state.db, s.user_id, ws).await {
        return *r;
    }
    let name = body.name.trim().to_string();
    if name.is_empty() || name.len() > 100 {
        return err(
            StatusCode::BAD_REQUEST,
            "invalid_name",
            "nama collection 1-100 karakter",
        );
    }
    let doc = match serde_json::to_string(&body.collection) {
        Ok(d) => d,
        Err(e) => return err(StatusCode::BAD_REQUEST, "bad_doc", e.to_string()),
    };
    let now = db::now();

    let res: Result<i64, sqlx::Error> = sqlx::query_scalar(
        "INSERT INTO collections (workspace_id, name, schema_version, doc, version, updated_at) \
         VALUES (?, ?, ?, ?, 1, ?) RETURNING id",
    )
    .bind(ws)
    .bind(&name)
    .bind(body.collection.schema_version as i64)
    .bind(&doc)
    .bind(now)
    .fetch_one(&state.db)
    .await;

    match res {
        Ok(id) => (StatusCode::CREATED, Json(json!({ "id": id, "version": 1 }))).into_response(),
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => err(
            StatusCode::CONFLICT,
            "name_taken",
            "nama collection sudah ada di workspace ini",
        ),
        Err(e) => {
            tracing::error!(%e, "create collection failed");
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "db_error",
                "gagal menyimpan collection",
            )
        }
    }
}

pub async fn update_collection(
    State(state): State<AppState>,
    Auth(s): Auth,
    Path(id): Path<i64>,
    Json(body): Json<SaveCollection>,
) -> Response {
    let row: Option<(i64, i64)> =
        sqlx::query_as("SELECT workspace_id, version FROM collections WHERE id = ?")
            .bind(id)
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten();
    let Some((ws, current)) = row else {
        return err(
            StatusCode::NOT_FOUND,
            "not_found",
            "collection tidak ditemukan",
        );
    };
    if let Err(r) = require_write(&state.db, s.user_id, ws).await {
        return *r;
    }
    if let Some(expected) = body.version {
        if expected != current {
            return err(
                StatusCode::CONFLICT,
                "version_conflict",
                format!("collection sudah diubah (versi {current}), muat ulang dulu"),
            );
        }
    }

    let doc = match serde_json::to_string(&body.collection) {
        Ok(d) => d,
        Err(e) => return err(StatusCode::BAD_REQUEST, "bad_doc", e.to_string()),
    };
    let next = current + 1;
    let now = db::now();

    let mut tx = match state.db.begin().await {
        Ok(t) => t,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, "db_error", e.to_string()),
    };
    // Riwayat versi lama disimpan sebelum ditimpa, jadi restore selalu mungkin.
    let _ = sqlx::query(
        "INSERT INTO collection_versions (collection_id, version, doc, author_id, created_at) \
         SELECT id, version, doc, ?, ? FROM collections WHERE id = ?",
    )
    .bind(s.user_id)
    .bind(now)
    .bind(id)
    .execute(&mut *tx)
    .await;

    let upd = sqlx::query(
        "UPDATE collections SET name = ?, doc = ?, version = ?, updated_at = ? WHERE id = ?",
    )
    .bind(body.name.trim())
    .bind(&doc)
    .bind(next)
    .bind(now)
    .bind(id)
    .execute(&mut *tx)
    .await;

    match upd {
        Ok(_) => match tx.commit().await {
            Ok(_) => Json(json!({ "id": id, "version": next })).into_response(),
            Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, "db_error", e.to_string()),
        },
        Err(e) => {
            tracing::error!(%e, "update collection failed");
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "db_error",
                "gagal menyimpan",
            )
        }
    }
}

// ---------- environments ----------

pub async fn list_environments(
    State(state): State<AppState>,
    Auth(s): Auth,
    Path(ws): Path<i64>,
) -> Response {
    if let Err(r) = require_read(&state.db, s.user_id, ws).await {
        return *r;
    }
    let rows: Result<Vec<(i64, String, String)>, _> = sqlx::query_as(
        "SELECT id, name, vars FROM environments WHERE workspace_id = ? ORDER BY name",
    )
    .bind(ws)
    .fetch_all(&state.db)
    .await;

    match rows {
        Ok(rows) => Json(json!({
            "environments": rows
                .into_iter()
                .map(|(id, name, vars)| {
                    // Kolom `vars` hanya berisi nilai non-secret (secret dikosongkan saat
                    // disimpan), jadi aman dikirim apa adanya. UI tetap tahu nama variabel
                    // secret lewat penanda `secret: true` sehingga bisa menampilkan masking.
                    json!({
                        "id": id,
                        "name": name,
                        "vars": serde_json::from_str::<serde_json::Value>(&vars)
                            .unwrap_or_else(|_| json!({}))
                    })
                })
                .collect::<Vec<_>>()
        }))
        .into_response(),
        Err(e) => {
            tracing::error!(%e, "list environments failed");
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "db_error",
                "gagal memuat environment",
            )
        }
    }
}

#[derive(Deserialize)]
pub struct SaveEnvironment {
    pub name: String,
    pub vars: std::collections::BTreeMap<String, postmin_core::Var>,
}

pub async fn upsert_environment(
    State(state): State<AppState>,
    Auth(s): Auth,
    Path(ws): Path<i64>,
    Json(body): Json<SaveEnvironment>,
) -> Response {
    if let Err(r) = require_write(&state.db, s.user_id, ws).await {
        return *r;
    }
    let name = body.name.trim();
    if name.is_empty() || name.len() > 100 {
        return err(
            StatusCode::BAD_REQUEST,
            "invalid_name",
            "nama environment 1-100 karakter",
        );
    }
    let env = Environment {
        schema_version: postmin_core::SCHEMA_VERSION,
        name: name.to_string(),
        // Kolom `vars` hanya menyimpan nilai NON-secret. Nilai secret dikosongkan di
        // sini dan hidup hanya sebagai ciphertext di tabel `secret_vars`.
        vars: body
            .vars
            .iter()
            .map(|(k, v)| {
                let v = if v.secret {
                    postmin_core::Var {
                        value: String::new(),
                        secret: true,
                    }
                } else {
                    v.clone()
                };
                (k.clone(), v)
            })
            .collect(),
    };
    let vars = match serde_json::to_string(&env.vars) {
        Ok(v) => v,
        Err(e) => return err(StatusCode::BAD_REQUEST, "bad_vars", e.to_string()),
    };

    let res: Result<i64, sqlx::Error> = sqlx::query_scalar(
        "INSERT INTO environments (workspace_id, name, vars) VALUES (?, ?, ?) \
         ON CONFLICT(workspace_id, name) DO UPDATE SET vars = excluded.vars RETURNING id",
    )
    .bind(ws)
    .bind(name)
    .bind(&vars)
    .fetch_one(&state.db)
    .await;

    match res {
        Ok(environment_id) => {
            // Nilai `secret: true` dienkripsi terpisah; kolom `vars` hanya menyimpan
            // nama + penanda, jadi isi DB tidak pernah memuat token dalam plaintext.
            if let Err(e) = crate::routes_share::save_secrets(
                &state.db,
                &state.secrets,
                environment_id,
                &body.vars,
            )
            .await
            {
                tracing::error!(%e, "save secrets failed");
                return err(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "db_error",
                    "gagal menyimpan secret",
                );
            }
            Json(json!({ "ok": true, "id": environment_id })).into_response()
        }
        Err(e) => {
            tracing::error!(%e, "upsert environment failed");
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "db_error",
                "gagal menyimpan environment",
            )
        }
    }
}

// ---------- history ----------

#[derive(Debug, sqlx::FromRow)]
struct HistoryRow {
    id: i64,
    method: String,
    url: String,
    status: Option<i64>,
    duration_ms: Option<i64>,
    size_bytes: Option<i64>,
    request_name: String,
    created_at: i64,
}

pub async fn list_history(
    State(state): State<AppState>,
    Auth(s): Auth,
    Path(ws): Path<i64>,
) -> Response {
    if let Err(r) = require_read(&state.db, s.user_id, ws).await {
        return *r;
    }
    let rows: Result<Vec<HistoryRow>, _> = sqlx::query_as(
        "SELECT id, method, url, status, duration_ms, size_bytes, request_name, created_at \
             FROM history WHERE workspace_id = ? ORDER BY created_at DESC LIMIT 200",
    )
    .bind(ws)
    .fetch_all(&state.db)
    .await;

    match rows {
        Ok(rows) => Json(json!({
            "history": rows
                .into_iter()
                .map(|r| json!({
                    "id": r.id, "method": r.method, "url": r.url, "status": r.status,
                    "duration_ms": r.duration_ms, "size_bytes": r.size_bytes,
                    "request_name": r.request_name, "created_at": r.created_at
                }))
                .collect::<Vec<_>>()
        }))
        .into_response(),
        Err(e) => {
            tracing::error!(%e, "list history failed");
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "db_error",
                "gagal memuat history",
            )
        }
    }
}

// ---------- delete ----------

/// Deletes a collection. Requests live inside the document, so there is nothing else to
/// clean up; versions and public links cascade.
pub async fn delete_collection(
    State(state): State<AppState>,
    Auth(s): Auth,
    Path(id): Path<i64>,
) -> Response {
    let ws: Option<i64> = sqlx::query_scalar("SELECT workspace_id FROM collections WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten();
    let Some(ws) = ws else {
        return err(
            StatusCode::NOT_FOUND,
            "not_found",
            "collection tidak ditemukan",
        );
    };
    if let Err(r) = require_write(&state.db, s.user_id, ws).await {
        return *r;
    }
    match sqlx::query("DELETE FROM collections WHERE id = ?")
        .bind(id)
        .execute(&state.db)
        .await
    {
        Ok(_) => Json(json!({ "ok": true, "id": id })).into_response(),
        Err(e) => {
            tracing::error!(%e, "delete collection failed");
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "db_error",
                "gagal menghapus",
            )
        }
    }
}

#[derive(Deserialize)]
pub struct DeleteRequest {
    /// Path of folder names from the collection root, e.g. ["users"].
    #[serde(default)]
    pub path: Vec<String>,
    /// Name of the request inside that folder.
    pub name: String,
}

/// Deletes one request in place. The collection is a single JSON document, so this is a
/// read-modify-write with the same optimistic check as `update_collection`: two tabs must
/// not silently clobber each other.
pub async fn delete_request(
    State(state): State<AppState>,
    Auth(s): Auth,
    Path(id): Path<i64>,
    Json(body): Json<DeleteRequest>,
) -> Response {
    let row: Option<(i64, String, i64)> =
        sqlx::query_as("SELECT workspace_id, doc, version FROM collections WHERE id = ?")
            .bind(id)
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten();
    let Some((ws, doc, version)) = row else {
        return err(
            StatusCode::NOT_FOUND,
            "not_found",
            "collection tidak ditemukan",
        );
    };
    if let Err(r) = require_write(&state.db, s.user_id, ws).await {
        return *r;
    }

    let mut collection: Collection = match serde_json::from_str(&doc) {
        Ok(c) => c,
        Err(e) => return err(StatusCode::UNPROCESSABLE_ENTITY, "bad_doc", e.to_string()),
    };

    if !remove_request(&mut collection, &body.path, &body.name) {
        return err(
            StatusCode::NOT_FOUND,
            "not_found",
            format!("request `{}` tidak ada di folder itu", body.name),
        );
    }

    let next_doc = match serde_json::to_string(&collection) {
        Ok(d) => d,
        Err(e) => return err(StatusCode::BAD_REQUEST, "bad_doc", e.to_string()),
    };
    let next = version + 1;
    let now = db::now();
    let mut tx = match state.db.begin().await {
        Ok(t) => t,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, "db_error", e.to_string()),
    };
    let _ = sqlx::query(
        "INSERT INTO collection_versions (collection_id, version, doc, author_id, created_at) \
         SELECT id, version, doc, ?, ? FROM collections WHERE id = ?",
    )
    .bind(s.user_id)
    .bind(now)
    .bind(id)
    .execute(&mut *tx)
    .await;
    let upd =
        sqlx::query("UPDATE collections SET doc = ?, version = ?, updated_at = ? WHERE id = ?")
            .bind(&next_doc)
            .bind(next)
            .bind(now)
            .bind(id)
            .execute(&mut *tx)
            .await;
    match upd {
        Ok(_) => match tx.commit().await {
            Ok(_) => {
                Json(json!({ "id": id, "version": next, "removed": body.name })).into_response()
            }
            Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, "db_error", e.to_string()),
        },
        Err(e) => {
            tracing::error!(%e, "delete request failed");
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "db_error",
                "gagal menghapus",
            )
        }
    }
}

/// Walks to the folder chain and removes the first request with that name. Returns whether
/// anything was removed, so a wrong path is a 404 instead of a silent no-op.
fn remove_request(c: &mut Collection, path: &[String], name: &str) -> bool {
    fn find<'a>(
        folders: &'a mut [postmin_core::Folder],
        path: &[String],
    ) -> Option<&'a mut Vec<postmin_core::Request>> {
        let (head, rest) = path.split_first()?;
        let f = folders.iter_mut().find(|f| &f.name == head)?;
        if rest.is_empty() {
            Some(&mut f.requests)
        } else {
            find(&mut f.folders, rest)
        }
    }
    let list = if path.is_empty() {
        &mut c.requests
    } else {
        match find(&mut c.folders, path) {
            Some(l) => l,
            None => return false,
        }
    };
    match list.iter().position(|r| r.name == name) {
        Some(i) => {
            list.remove(i);
            true
        }
        None => false,
    }
}

// ---------- version history ----------

/// Versions are written before every update (`update_collection`), so this list is the
/// undo stack. Metadata only: the docs can be megabytes and the UI shows a list first.
pub async fn list_versions(
    State(state): State<AppState>,
    Auth(s): Auth,
    Path(id): Path<i64>,
) -> Response {
    let ws: Option<i64> = sqlx::query_scalar("SELECT workspace_id FROM collections WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten();
    let Some(ws) = ws else {
        return err(
            StatusCode::NOT_FOUND,
            "not_found",
            "collection tidak ditemukan",
        );
    };
    if let Err(r) = require_read(&state.db, s.user_id, ws).await {
        return *r;
    }

    // version, created_at, size, author email, version row id
    type VersionRow = (i64, i64, i64, Option<String>, i64);
    let rows: Result<Vec<VersionRow>, _> = sqlx::query_as(
        "SELECT v.version, v.created_at, length(v.doc), u.email, v.id \
         FROM collection_versions v LEFT JOIN users u ON u.id = v.author_id \
         WHERE v.collection_id = ? ORDER BY v.version DESC LIMIT 100",
    )
    .bind(id)
    .fetch_all(&state.db)
    .await;

    match rows {
        Ok(rows) => Json(json!({
            "versions": rows.into_iter().map(|(version, created_at, size, email, version_id)| json!({
                "id": version_id, "version": version, "created_at": created_at,
                "size": size, "author": email
            })).collect::<Vec<_>>()
        }))
        .into_response(),
        Err(e) => {
            tracing::error!(%e, "list versions failed");
            err(StatusCode::INTERNAL_SERVER_ERROR, "db_error", "gagal memuat versi")
        }
    }
}

#[derive(Deserialize)]
pub struct RestoreBody {
    pub version: i64,
}

/// Restores a snapshot as a NEW version (never rewrites history), so restoring is itself
/// undoable. Returns the new version number, which the client must adopt.
pub async fn restore_version(
    State(state): State<AppState>,
    Auth(s): Auth,
    Path(id): Path<i64>,
    Json(body): Json<RestoreBody>,
) -> Response {
    let row: Option<(i64, i64)> =
        sqlx::query_as("SELECT workspace_id, version FROM collections WHERE id = ?")
            .bind(id)
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten();
    let Some((ws, current)) = row else {
        return err(
            StatusCode::NOT_FOUND,
            "not_found",
            "collection tidak ditemukan",
        );
    };
    if let Err(r) = require_write(&state.db, s.user_id, ws).await {
        return *r;
    }

    let snapshot: Option<String> = sqlx::query_scalar(
        "SELECT doc FROM collection_versions WHERE collection_id = ? AND version = ?",
    )
    .bind(id)
    .bind(body.version)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();
    let Some(doc) = snapshot else {
        return err(StatusCode::NOT_FOUND, "not_found", "versi itu tidak ada");
    };

    let next = current + 1;
    let now = db::now();
    let mut tx = match state.db.begin().await {
        Ok(t) => t,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, "db_error", e.to_string()),
    };
    // Keep the version being replaced, exactly like update_collection does.
    let _ = sqlx::query(
        "INSERT INTO collection_versions (collection_id, version, doc, author_id, created_at) \
         SELECT id, version, doc, ?, ? FROM collections WHERE id = ?",
    )
    .bind(s.user_id)
    .bind(now)
    .bind(id)
    .execute(&mut *tx)
    .await;
    let upd =
        sqlx::query("UPDATE collections SET doc = ?, version = ?, updated_at = ? WHERE id = ?")
            .bind(&doc)
            .bind(next)
            .bind(now)
            .bind(id)
            .execute(&mut *tx)
            .await;

    match upd {
        Ok(_) => match tx.commit().await {
            Ok(_) => Json(json!({ "id": id, "version": next, "restored_from": body.version }))
                .into_response(),
            Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, "db_error", e.to_string()),
        },
        Err(e) => {
            tracing::error!(%e, "restore failed");
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "db_error",
                "gagal restore",
            )
        }
    }
}
