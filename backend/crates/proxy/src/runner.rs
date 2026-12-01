//! Collection Runner: executes every request of a collection, honouring variables,
//! pre-request scripts, tests, and data rows (CSV/JSON of variables).
//!
//! Shared by the HTTP API (`POST /api/collections/{id}/run`) and the CLI, so a CI run and
//! a UI run produce byte-identical reports.
//!
//! The runner is deliberately linear: requests go one at a time in collection order, the
//! way a human reads them. Variables set by a script are visible to the next request in
//! the same row (request chaining) and are reported, never silently persisted.

use crate::guard::check_url;
use crate::{send, Client, Prepared, SendError};
use postmin_core::script::{self, Host, TestResult};
use postmin_core::{Collection, Defaults, Request, Var};
use serde::Serialize;
use std::collections::BTreeMap;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub struct Options {
    pub timeout: Duration,
    pub max_response_bytes: usize,
    pub scripts: bool,
    pub follow_redirects: bool,
    pub verify_tls: bool,
    pub script_timeout: Duration,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            timeout: Duration::from_secs(30),
            max_response_bytes: 50 * 1024 * 1024,
            scripts: true,
            follow_redirects: true,
            verify_tls: true,
            script_timeout: Duration::from_secs(5),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RequestOutcome {
    pub name: String,
    /// Folder chain, e.g. ["users", "admin"]. Empty for root requests.
    pub path: Vec<String>,
    pub method: String,
    pub url: String,
    pub status: Option<u16>,
    pub ms: u64,
    pub size: usize,
    pub tests: Vec<TestResult>,
    pub logs: Vec<script::LogLine>,
    /// Names of variables the script wrote (values stay out of the report).
    pub set_vars: Vec<String>,
    pub error: Option<String>,
}

impl RequestOutcome {
    pub fn passed(&self) -> bool {
        self.error.is_none() && self.tests.iter().all(|t| t.passed)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RowReport {
    /// 1-based data row number; 1 with no data file.
    pub row: usize,
    /// Values this row supplied, as strings (secrets never land here: callers mask first).
    pub data: BTreeMap<String, String>,
    pub requests: Vec<RequestOutcome>,
}

impl RowReport {
    pub fn passed(&self) -> bool {
        self.requests.iter().all(RequestOutcome::passed)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RunReport {
    pub collection: String,
    pub started_at: u64,
    pub duration_ms: u64,
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub rows: Vec<RowReport>,
}

impl RunReport {
    pub fn ok(&self) -> bool {
        self.failed == 0
    }
}

/// One request plus the variable scopes that apply to it, lowest priority first.
struct Step<'a> {
    path: Vec<String>,
    scopes: Vec<&'a BTreeMap<String, Var>>,
    /// Header + auth koleksi yang diwarisi request ini.
    defaults: Defaults,
    request: &'a Request,
}

fn steps<'a>(c: &'a Collection) -> Vec<Step<'a>> {
    fn go<'a>(
        folder: &'a postmin_core::Folder,
        path: &mut Vec<String>,
        scopes: &mut Vec<&'a BTreeMap<String, Var>>,
        defaults: Defaults,
        out: &mut Vec<Step<'a>>,
    ) {
        scopes.push(&folder.vars);
        // Folder menyumbang header/auth ke dirinya sendiri dan semua turunannya.
        let here = defaults.push(
            &folder.headers,
            folder.headers_enabled,
            &folder.auth,
            folder.auth_enabled,
        );
        for r in &folder.requests {
            out.push(Step {
                path: path.clone(),
                scopes: scopes.clone(),
                defaults: here.clone(),
                request: r,
            });
        }
        for sub in &folder.folders {
            path.push(sub.name.clone());
            go(sub, path, scopes, here.clone(), out);
            path.pop();
        }
        scopes.pop();
    }

    let collection_defaults = c.defaults();
    let mut out = Vec::new();
    for r in &c.requests {
        out.push(Step {
            path: Vec::new(),
            scopes: vec![&c.vars],
            defaults: collection_defaults.clone(),
            request: r,
        });
    }
    for f in &c.folders {
        let mut path = vec![f.name.clone()];
        let mut scopes = vec![&c.vars];
        go(
            f,
            &mut path,
            &mut scopes,
            collection_defaults.clone(),
            &mut out,
        );
    }
    out
}

/// Runs the collection once per data row. `base` holds the environment variables
/// (lowest priority); a row overrides them for its own run.
pub async fn run_collection(
    client: &Client,
    collection: &Collection,
    base: &BTreeMap<String, Var>,
    rows: &[BTreeMap<String, Var>],
    opts: &Options,
) -> RunReport {
    let started = Instant::now();
    let plan = steps(collection);
    let data_rows: Vec<BTreeMap<String, Var>> = if rows.is_empty() {
        vec![BTreeMap::new()]
    } else {
        rows.to_vec()
    };

    let mut report = RunReport {
        collection: collection.name.clone(),
        started_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        duration_ms: 0,
        total: 0,
        passed: 0,
        failed: 0,
        rows: Vec::new(),
    };

    for (i, row) in data_rows.iter().enumerate() {
        // Row values win over the environment, but keep the secret flag of a same-named
        // environment variable so masking and DB handling stay consistent.
        let mut scoped: BTreeMap<String, Var> = base.clone();
        for (k, v) in row {
            let secret = scoped.get(k).map(|x| x.secret).unwrap_or(false);
            scoped.insert(
                k.clone(),
                Var {
                    value: v.value.clone(),
                    secret,
                },
            );
        }

        let mut row_report = RowReport {
            row: i + 1,
            data: row
                .iter()
                .map(|(k, v)| (k.clone(), mask_if(&scoped, k, &v.value)))
                .collect(),
            requests: Vec::new(),
        };

        for step in &plan {
            let mut r = run_step(client, step, &mut scoped, opts).await;
            r.path = step.path.clone();
            row_report.requests.push(r);
        }
        report.rows.push(row_report);
    }

    for row in &report.rows {
        for r in &row.requests {
            report.total += 1;
            if r.passed() {
                report.passed += 1;
            } else {
                report.failed += 1;
            }
        }
    }
    report.duration_ms = started.elapsed().as_millis() as u64;
    report
}

fn mask_if(scopes: &BTreeMap<String, Var>, name: &str, value: &str) -> String {
    match scopes.get(name) {
        Some(v) if v.secret => "••••".to_string(),
        _ => value.to_string(),
    }
}

async fn run_step(
    client: &Client,
    step: &Step<'_>,
    vars: &mut BTreeMap<String, Var>,
    opts: &Options,
) -> RequestOutcome {
    let req = step.request;
    let mut outcome = RequestOutcome {
        name: req.name.clone(),
        path: Vec::new(),
        method: req.method.as_str().to_string(),
        url: String::new(),
        status: None,
        ms: 0,
        size: 0,
        tests: Vec::new(),
        logs: Vec::new(),
        set_vars: Vec::new(),
        error: None,
    };

    let mut scopes: Vec<&BTreeMap<String, Var>> = step.scopes.clone();
    scopes.push(vars);

    if opts.scripts && !req.pre_request_script.trim().is_empty() {
        let host = Host {
            method: req.method.as_str().into(),
            url: req.url.clone(),
            ..Default::default()
        };
        let pre = script::run(&req.pre_request_script, &host, vars, opts.script_timeout);
        if let Some(e) = &pre.error {
            outcome.error = Some(format!("pre-request: {e}"));
            return outcome;
        }
        record_writes(&pre, vars, &mut outcome.set_vars);
        outcome.logs.extend(pre.logs.iter().cloned());
        // Script writes must affect this very request, so rebuild the top scope.
        scopes = step.scopes.clone();
        scopes.push(vars);
    }

    let rendered = postmin_core::render_with_defaults(req, &scopes, Some(&step.defaults));
    outcome.url = postmin_core::mask_url(&rendered.url);
    if !rendered.missing.is_empty() {
        outcome.error = Some(format!(
            "variabel tidak terdefinisi: {}",
            rendered.missing.join(", ")
        ));
        return outcome;
    }

    let prepared = Prepared {
        method: req.method.as_str().to_string(),
        url: rendered.url.clone(),
        headers: rendered.headers,
        body: rendered.body,
        timeout: opts.timeout,
        follow_redirects: opts.follow_redirects,
        verify_tls: opts.verify_tls,
    };

    // Pre-flight guard so a blocked target is reported as such, not as a transport error.
    if let Ok(url) = reqwest::Url::parse(&prepared.url) {
        if let Err(e) = check_url(
            &url,
            client.allow_private,
            client.allow_loopback,
            &client.allow_hosts,
        ) {
            outcome.error = Some(format!("blocked: {e}"));
            return outcome;
        }
    }

    let started = Instant::now();
    let (resp, _timings, _audit) = match send(client, &prepared).await {
        Ok(v) => v,
        Err(e @ SendError::Guard(_)) => {
            outcome.error = Some(format!("blocked: {e}"));
            return outcome;
        }
        Err(e) => {
            outcome.error = Some(e.to_string());
            outcome.ms = started.elapsed().as_millis() as u64;
            return outcome;
        }
    };

    outcome.status = Some(resp.status().as_u16());
    let status = outcome.status;
    let headers: BTreeMap<String, String> = resp
        .headers()
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or_default().to_string()))
        .collect();

    let mut body: Vec<u8> = Vec::new();
    let mut truncated = false;
    let mut resp = resp;
    loop {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                if body.len() + chunk.len() > opts.max_response_bytes {
                    let room = opts.max_response_bytes.saturating_sub(body.len());
                    body.extend_from_slice(&chunk[..room]);
                    truncated = true;
                    break;
                }
                body.extend_from_slice(&chunk);
            }
            Ok(None) => break,
            Err(e) => {
                outcome.error = Some(format!("membaca response: {e}"));
                break;
            }
        }
    }
    outcome.ms = started.elapsed().as_millis() as u64;
    outcome.size = body.len();

    if opts.scripts && !req.tests.trim().is_empty() {
        let host = Host {
            method: req.method.as_str().into(),
            url: postmin_core::mask_url(&rendered.url),
            status,
            headers: headers.clone(),
            body: String::from_utf8_lossy(&body).into_owned(),
            ms: outcome.ms,
        };
        let post = script::run(&req.tests, &host, vars, opts.script_timeout);
        if let Some(e) = &post.error {
            outcome.error = Some(format!("tests: {e}"));
        }
        outcome.tests = post.tests.clone();
        record_writes(&post, vars, &mut outcome.set_vars);
        outcome.logs.extend(post.logs.iter().cloned());
    }

    if truncated {
        outcome.logs.push(script::LogLine {
            level: "warn".into(),
            message: format!("body dipotong di {} byte", opts.max_response_bytes),
        });
    }
    outcome
}

fn record_writes(out: &script::Outcome, vars: &mut BTreeMap<String, Var>, names: &mut Vec<String>) {
    out.apply_to(vars);
    for n in out.set.keys().chain(out.unset.iter()) {
        if !names.contains(n) {
            names.push(n.clone());
        }
    }
}

// ----------------------------------------------------------------- reporters

/// JUnit XML: one testsuite per row, one testcase per request, failures carry the detail.
/// Requests without tests still appear (a transport error is a failure), so CI sees them.
pub fn to_junit(report: &RunReport) -> String {
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let total: usize = report.rows.iter().map(|r| r.requests.len()).sum();
    let failures: usize = report
        .rows
        .iter()
        .flat_map(|r| r.requests.iter())
        .filter(|r| !r.passed())
        .count();
    s.push_str(&format!(
        "<testsuites name=\"{}\" tests=\"{total}\" failures=\"{failures}\" time=\"{:.3}\">\n",
        esc(&report.collection),
        report.duration_ms as f64 / 1000.0
    ));
    for row in &report.rows {
        let row_fail = row.requests.iter().filter(|r| !r.passed()).count();
        s.push_str(&format!(
            "  <testsuite name=\"{} [row {}]\" tests=\"{}\" failures=\"{row_fail}\">\n",
            esc(&report.collection),
            row.row,
            row.requests.len()
        ));
        for r in &row.requests {
            let class = if r.path.is_empty() {
                "root".to_string()
            } else {
                r.path.join(".")
            };
            s.push_str(&format!(
                "    <testcase classname=\"{}\" name=\"{}\" time=\"{:.3}\">",
                esc(&class),
                esc(&r.name),
                r.ms as f64 / 1000.0
            ));
            if r.passed() {
                s.push_str("</testcase>\n");
            } else {
                let mut msg: Vec<String> = Vec::new();
                if let Some(e) = &r.error {
                    msg.push(e.clone());
                }
                for t in r.tests.iter().filter(|t| !t.passed) {
                    msg.push(format!("{}: {}", t.name, t.error));
                }
                s.push_str(&format!(
                    "<failure message=\"{}\">{}</failure></testcase>\n",
                    esc(&msg.join("; ")),
                    esc(&msg.join("\n"))
                ));
            }
        }
        s.push_str("  </testsuite>\n");
    }
    s.push_str("</testsuites>\n");
    s
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// One line per failure for a terminal: honest, greppable, no decoration.
pub fn failures(report: &RunReport) -> Vec<String> {
    let mut out = Vec::new();
    for row in &report.rows {
        for r in &row.requests {
            if r.passed() {
                continue;
            }
            let where_ = if r.path.is_empty() {
                r.name.clone()
            } else {
                format!("{}/{}", r.path.join("/"), r.name)
            };
            let why = match (&r.error, r.tests.iter().find(|t| !t.passed)) {
                (Some(e), _) => e.clone(),
                (None, Some(t)) => format!("{}: {}", t.name, t.error),
                _ => "gagal".into(),
            };
            out.push(format!("row {} · {where_} · {why}", row.row));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use postmin_core::{Method, Request};

    fn req(name: &str, url: &str) -> Request {
        Request {
            name: name.into(),
            method: Method::Get,
            url: url.into(),
            ..Default::default()
        }
    }

    #[test]
    fn steps_flatten_folders_in_order_with_scopes() {
        let mut c = Collection::new("demo");
        c.requests.push(req("root", "https://x.test/"));
        let mut sub = postmin_core::Folder {
            name: "users".into(),
            ..Default::default()
        };
        sub.vars.insert(
            "id".into(),
            Var {
                value: "1".into(),
                secret: false,
            },
        );
        sub.requests.push(req("detail", "https://x.test/u"));
        c.folders.push(sub);

        let plan = steps(&c);
        assert_eq!(plan.len(), 2);
        assert_eq!(plan[0].path, Vec::<String>::new());
        assert_eq!(plan[1].path, vec!["users".to_string()]);
        // collection scope + folder scope
        assert_eq!(plan[1].scopes.len(), 2);
        assert!(plan[1].scopes[1].contains_key("id"));
    }

    #[test]
    fn junit_escapes_and_reports_failures() {
        let report = RunReport {
            collection: "A & B".into(),
            started_at: 0,
            duration_ms: 1500,
            total: 1,
            passed: 0,
            failed: 1,
            rows: vec![RowReport {
                row: 1,
                data: BTreeMap::new(),
                requests: vec![RequestOutcome {
                    name: "<get>".into(),
                    path: vec!["p".into()],
                    method: "GET".into(),
                    url: "https://x.test/".into(),
                    status: Some(500),
                    ms: 20,
                    size: 3,
                    tests: vec![TestResult {
                        name: "status".into(),
                        passed: false,
                        error: "diharapkan 500 = 200".into(),
                    }],
                    logs: vec![],
                    set_vars: vec![],
                    error: None,
                }],
            }],
        };
        let xml = to_junit(&report);
        assert!(xml.contains("A &amp; B"));
        assert!(xml.contains("name=\"&lt;get&gt;\""));
        assert!(xml.contains("<failure"));
        assert_eq!(failures(&report).len(), 1);
        assert!(!report.ok());
    }
}
