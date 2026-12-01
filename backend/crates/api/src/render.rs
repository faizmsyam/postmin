//! `POST /api/render`: resolve `{{vars}}` without sending. Always masked.
//!
//! There is deliberately no "reveal" mode: a resolved secret leaving the process over
//! HTTP is a leak no matter who asked. The real values are only ever used inside
//! `/proxy/send`, on the way out to the target.

use crate::AppState;
use axum::{extract::State, response::IntoResponse, response::Response, Json};
use postmin_core::{Request as CoreRequest, Var};
use serde::Deserialize;
use serde_json::json;
use std::collections::BTreeMap;

#[derive(Deserialize)]
pub struct RenderBody {
    pub request: CoreRequest,
    #[serde(default)]
    pub vars: BTreeMap<String, Var>,
    /// Load secret values from this workspace's environment before resolving.
    #[serde(default)]
    pub workspace_id: Option<i64>,
}

pub async fn render(State(state): State<AppState>, Json(body): Json<RenderBody>) -> Response {
    let mut vars = body.vars;
    // Secret values are absent from the client payload by design; fetch them here.
    if let Some(ws) = body.workspace_id {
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

    let scopes: Vec<&BTreeMap<String, Var>> = vec![&vars];
    // Masked resolution: the mask is applied while substituting, so the real value is
    // never materialised into the response string at all.
    let rendered = postmin_core::render_masked(&body.request, &scopes);

    Json(json!({
        "url": rendered.url,
        "headers": rendered.headers,
        "missing": rendered.missing,
    }))
    .into_response()
}
