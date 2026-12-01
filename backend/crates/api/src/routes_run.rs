//! `POST /api/collections/{id}/run` (+ `/api/run/{run_id}` to fetch a finished report).
//!
//! Runs happen in the background because a 200-request collection over slow upstreams
//! takes minutes; the UI polls. Reports are kept in memory for an hour: they are build
//! artifacts, not records. Anything durable belongs in version history or CI.

use crate::auth::{self, Auth};
use crate::db::Db;
use crate::AppState;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use postmin_core::Collection;
use postmin_proxy::runner::{self, Options, RunReport};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const KEEP_SECS: u64 = 3600;
const MAX_ROWS: usize = 500;

#[derive(Default)]
struct Store {
    runs: Mutex<Vec<Finished>>,
}

struct Finished {
    id: String,
    workspace_id: i64,
    user_id: i64,
    started: Instant,
    report: Arc<RunReport>,
}

fn store() -> &'static Store {
    static S: OnceLock<Store> = OnceLock::new();
    S.get_or_init(Store::default)
}

#[derive(Deserialize)]
pub struct RunRequest {
    /// CSV text or JSON array of data rows. Empty = single run with no data.
    #[serde(default)]
    pub data: String,
    #[serde(default)]
    pub data_format: Option<String>,
    /// Environment name to use; defaults to the workspace's first environment.
    #[serde(default)]
    pub environment: Option<String>,
    #[serde(default)]
    pub scripts: Option<bool>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

#[derive(Serialize)]
struct StartResponse {
    run_id: String,
    requests: usize,
    rows: usize,
}

async fn load(db: &Db, user: i64, collection_id: i64) -> Result<(Collection, i64), Box<Response>> {
    let row: Option<(i64, String)> =
        sqlx::query_as("SELECT workspace_id, doc FROM collections WHERE id = ?")
            .bind(collection_id)
            .fetch_optional(db)
            .await
            .ok()
            .flatten();
    let Some((ws, doc)) = row else {
        return Err(Box::new(err(
            StatusCode::NOT_FOUND,
            "not_found",
            "collection tidak ditemukan",
        )));
    };
    match auth::role_in(db, user, ws).await {
        Ok(Some(_)) => {}
        Ok(None) => {
            return Err(Box::new(err(
                StatusCode::NOT_FOUND,
                "not_found",
                "collection tidak ditemukan",
            )))
        }
        Err(e) => {
            tracing::error!(%e, "role lookup");
            return Err(Box::new(err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "db_error",
                "gagal cek akses",
            )));
        }
    }
    let c: Collection = serde_json::from_str(&doc).map_err(|e| {
        Box::new(err(
            StatusCode::UNPROCESSABLE_ENTITY,
            "bad_doc",
            e.to_string(),
        ))
    })?;
    Ok((c, ws))
}

pub async fn start(
    State(state): State<AppState>,
    Auth(s): Auth,
    Path(collection_id): Path<i64>,
    Json(body): Json<RunRequest>,
) -> Response {
    let (collection, ws) = match load(&state.db, s.user_id, collection_id).await {
        Ok(v) => v,
        Err(r) => return *r,
    };

    let rows = match parse_data(&body) {
        Ok(r) => r,
        Err(e) => return err(StatusCode::BAD_REQUEST, "bad_data", e),
    };
    if rows.len() > MAX_ROWS {
        return err(
            StatusCode::BAD_REQUEST,
            "too_many_rows",
            format!("maksimal {MAX_ROWS} baris data"),
        );
    }

    // Environment variables: secrets come from the encrypted store, everything else from
    // the `vars` column. Picking by name keeps two environments usable.
    let env_row: Option<(i64, String)> = match &body.environment {
        Some(name) => {
            sqlx::query_as("SELECT id, vars FROM environments WHERE workspace_id = ? AND name = ?")
                .bind(ws)
                .bind(name)
                .fetch_optional(&state.db)
                .await
                .ok()
                .flatten()
        }
        None => sqlx::query_as(
            "SELECT id, vars FROM environments WHERE workspace_id = ? ORDER BY id LIMIT 1",
        )
        .bind(ws)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten(),
    };
    let Some((env_id, vars_json)) = env_row else {
        return err(
            StatusCode::BAD_REQUEST,
            "no_environment",
            "workspace belum punya environment",
        );
    };
    let mut vars: BTreeMap<String, postmin_core::Var> =
        serde_json::from_str(&vars_json).unwrap_or_default();
    match crate::routes_share::load_secrets(&state.db, &state.secrets, env_id).await {
        Ok(secrets) => vars.extend(secrets),
        Err(e) => {
            tracing::error!(%e, "load secrets");
            return err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "db_error",
                "gagal memuat secret",
            );
        }
    }

    let opts = Options {
        timeout: Duration::from_millis(
            body.timeout_ms
                .unwrap_or(state.cfg.default_timeout_ms)
                .clamp(1, state.cfg.max_timeout_ms),
        ),
        max_response_bytes: state.cfg.max_response_bytes as usize,
        scripts: body.scripts.unwrap_or(true),
        ..Options::default()
    };

    let run_id = auth::new_token();
    let requests = collection.walk().len();
    let total_rows = rows.len().max(1);
    let client = state.client.clone();

    let report_id = run_id.clone();
    let user_id = s.user_id;
    tokio::spawn(async move {
        let report = runner::run_collection(&client, &collection, &vars, &rows, &opts).await;
        let st = store();
        let mut runs = st.runs.lock().unwrap();
        runs.retain(|f| f.started.elapsed().as_secs() < KEEP_SECS);
        runs.push(Finished {
            id: report_id,
            workspace_id: ws,
            user_id,
            started: Instant::now(),
            report: Arc::new(report),
        });
    });

    (
        StatusCode::ACCEPTED,
        Json(StartResponse {
            run_id,
            requests,
            rows: total_rows,
        }),
    )
        .into_response()
}

fn parse_data(body: &RunRequest) -> Result<Vec<BTreeMap<String, postmin_core::Var>>, String> {
    if body.data.trim().is_empty() {
        return Ok(Vec::new());
    }
    let json_hint = body
        .data_format
        .as_deref()
        .map(|f| f == "json")
        .unwrap_or_else(|| {
            body.data.trim_start().starts_with('[') || body.data.trim_start().starts_with('{')
        });
    if json_hint {
        postmin_core::csv::json_to_rows(&body.data)
    } else {
        let table = postmin_core::csv::parse(&body.data)?;
        Ok(postmin_core::csv::rows_to_vars(&table))
    }
}

/// Poll a run. 404 while it is still running is wrong: the UI needs "running" vs "done".
pub async fn get(
    State(state): State<AppState>,
    Auth(s): Auth,
    Path(run_id): Path<String>,
    axum::extract::Query(q): axum::extract::Query<Format>,
) -> Response {
    // Read the workspace out of the store without holding the lock across the DB call.
    let found: Option<(i64, i64, Arc<RunReport>)> = {
        let st = store();
        let runs = st.runs.lock().unwrap();
        runs.iter()
            .find(|f| f.id == run_id)
            .map(|f| (f.workspace_id, f.user_id, f.report.clone()))
    };
    let Some((ws, runner_id, report)) = found else {
        // Unknown id: still running, or garbage. 202 keeps the UI's poll loop simple.
        return (StatusCode::ACCEPTED, Json(json!({ "status": "running" }))).into_response();
    };
    if runner_id != s.user_id {
        // Another member of the same workspace may read the report; nobody else can.
        match auth::role_in(&state.db, s.user_id, ws).await {
            Ok(Some(_)) => {}
            _ => {
                return (StatusCode::ACCEPTED, Json(json!({ "status": "running" }))).into_response()
            }
        }
    }

    if q.format.as_deref() == Some("junit") {
        let xml = runner::to_junit(&report);
        return (
            [
                (
                    axum::http::header::CONTENT_TYPE,
                    "application/xml; charset=utf-8",
                ),
                (
                    axum::http::header::CONTENT_DISPOSITION,
                    "attachment; filename=\"junit.xml\"",
                ),
            ],
            xml,
        )
            .into_response();
    }
    Json(json!({
        "status": "done",
        "ok": report.ok(),
        "report": report,
        "failures": runner::failures(&report),
    }))
    .into_response()
}

#[derive(Deserialize, Default)]
pub struct Format {
    pub format: Option<String>,
}

fn err(status: StatusCode, error: &'static str, msg: impl Into<String>) -> Response {
    (
        status,
        Json(json!({ "error": error, "message": msg.into() })),
    )
        .into_response()
}
