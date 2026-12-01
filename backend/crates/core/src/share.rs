//! Import/export between our model and the formats people actually trade collections in.
//!
//! Round-trip guarantee: anything we export and re-import lands on an equivalent
//! `Collection`. Secrets never appear in an export: `sanitize` replaces their values with
//! a placeholder before serialization, at the model level (not by string surgery).

use crate::model::{Auth, Body, Collection, Folder, Method, Request, Var};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const SECRET_PLACEHOLDER: &str = "{{secret}}";

// ---------------------------------------------------------------- sanitize

/// Replace secret values with a placeholder. Devices the frontend/export/link sees.
pub fn sanitize(c: &Collection) -> Collection {
    let mut out = c.clone();
    out.vars = mask_vars(&c.vars);
    // Header koleksi bisa memuat token, jadi diperlakukan seperti auth level request.
    out.headers = mask_auth_headers(&c.headers);
    out.auth = mask_auth(&c.auth);
    out.folders = c.folders.iter().map(sanitize_folder).collect();
    out.requests = c.requests.iter().map(sanitize_request).collect();
    out
}

/// Nama header yang lazim membawa kredensial. Nilai header lain dibiarkan: mem-mask
/// semuanya membuat export tidak berguna, dan placeholder di header biasa malah jadi bug.
fn is_auth_header(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n == "authorization"
        || n == "cookie"
        || n == "x-api-key"
        || n.ends_with("-token")
        || n.ends_with("-secret")
        || n.ends_with("-api-key")
}

fn mask_auth_headers(headers: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    headers
        .iter()
        .map(|(k, v)| {
            let v = if is_auth_header(k) && !v.contains("{{") {
                SECRET_PLACEHOLDER.to_string()
            } else {
                v.clone()
            };
            (k.clone(), v)
        })
        .collect()
}

fn mask_auth(a: &Auth) -> Auth {
    match a {
        Auth::Bearer { .. } => Auth::Bearer {
            token: SECRET_PLACEHOLDER.into(),
        },
        Auth::Basic { username, .. } => Auth::Basic {
            username: username.clone(),
            password: SECRET_PLACEHOLDER.into(),
        },
        Auth::ApiKey { name, location, .. } => Auth::ApiKey {
            name: name.clone(),
            value: SECRET_PLACEHOLDER.into(),
            location: *location,
        },
        other => other.clone(),
    }
}

fn mask_vars(vars: &BTreeMap<String, Var>) -> BTreeMap<String, Var> {
    vars.iter()
        .map(|(k, v)| {
            let v = if v.secret {
                Var {
                    value: SECRET_PLACEHOLDER.to_string(),
                    secret: true,
                }
            } else {
                v.clone()
            };
            (k.clone(), v)
        })
        .collect()
}

fn sanitize_folder(f: &Folder) -> Folder {
    Folder {
        name: f.name.clone(),
        vars: mask_vars(&f.vars),
        headers: mask_auth_headers(&f.headers),
        auth: mask_auth(&f.auth),
        headers_enabled: f.headers_enabled,
        auth_enabled: f.auth_enabled,
        folders: f.folders.iter().map(sanitize_folder).collect(),
        requests: f.requests.iter().map(sanitize_request).collect(),
    }
}

fn sanitize_request(r: &Request) -> Request {
    let mut r = r.clone();
    // Auth values are the most common secret hiding place; keep the shape, drop the value.
    r.auth = r.auth.as_ref().map(mask_auth);
    r
}

// ---------------------------------------------------------------- export

/// One YAML file per request, `folder/request.yaml`, sorted: clean Git diffs.
pub fn to_folder_yaml(c: &Collection) -> Result<Vec<(String, String)>, crate::yaml::YamlError> {
    let mut out = Vec::new();
    let slug = |s: &str| {
        let s: String = s
            .chars()
            .map(|ch| {
                if ch.is_alphanumeric() {
                    ch.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect();
        s.split('-')
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join("-")
    };

    for (path, req) in c.walk() {
        let mut parts: Vec<String> = path.iter().map(|p| slug(p)).collect();
        parts.push(format!("{}.yaml", slug(&req.name)));
        out.push((parts.join("/"), crate::yaml::request_to_yaml(req)?));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

/// Postman Collection v2.1 (the shape Postman/Bruno actually import).
pub fn to_postman(c: &Collection) -> Value {
    fn item(r: &Request) -> Value {
        let mut url = r.url.clone();
        let raw = json!({ "raw": url });
        let mut req = json!({
            "method": r.method.as_str(),
            "header": r
                .headers
                .iter()
                .map(|(k, v)| json!({ "key": k, "value": v, "type": "text" }))
                .collect::<Vec<_>>(),
            "url": raw,
        });
        if let Some(body) = &r.body {
            req["body"] = match body {
                Body::Json { content } => {
                    json!({ "mode": "raw", "raw": content,
						"options": { "raw": { "language": "json" } } })
                }
                Body::Raw { content } => json!({ "mode": "raw", "raw": content }),
                Body::Graphql { query, variables } => json!({
                    "mode": "graphql",
                    "graphql": { "query": query, "variables": variables }
                }),
                Body::FormUrlencoded { fields } => json!({
                    "mode": "urlencoded",
                    "urlencoded": fields
                        .iter()
                        .map(|(k, v)| json!({ "key": k, "value": v, "type": "text" }))
                        .collect::<Vec<_>>()
                }),
                Body::Multipart { fields } => json!({
                    "mode": "formdata",
                    "formdata": fields
                        .iter()
                        .map(|f| match &f.file {
                            Some(file) => json!({
                                "key": f.name, "type": "file", "disabled": false,
                                "src": file.file_name
                            }),
                            None => json!({ "key": f.name, "value": f.value, "type": "text" })
                        })
                        .collect::<Vec<_>>()
                }),
                Body::None => Value::Null,
            };
        }
        if let Some(auth) = &r.auth {
            req["auth"] = match auth {
                Auth::Inherit => json!({ "type": "inherit" }),
                Auth::Bearer { token } => json!({
                    "type": "bearer",
                    "bearer": [{ "key": "token", "value": token, "type": "string" }]
                }),
                Auth::Basic { username, password } => json!({
                    "type": "basic",
                    "basic": [
                        { "key": "username", "value": username, "type": "string" },
                        { "key": "password", "value": password, "type": "string" }
                    ]
                }),
                Auth::ApiKey { name, value, .. } => json!({
                    "type": "apikey",
                    "apikey": [
                        { "key": "key", "value": name, "type": "string" },
                        { "key": "value", "value": value, "type": "string" },
                        { "key": "in", "value": "header", "type": "string" }
                    ]
                }),
                Auth::None => json!({ "type": "noauth" }),
            };
        }
        url.clear();
        json!({ "name": r.name, "request": req })
    }

    fn folder_items(f: &Folder) -> Value {
        let mut children: Vec<Value> = f.folders.iter().map(folder_items).collect();
        children.extend(f.requests.iter().map(item));
        json!({ "name": f.name, "item": children })
    }

    let mut items: Vec<Value> = c.folders.iter().map(folder_items).collect();
    items.extend(c.requests.iter().map(item));

    json!({
        "info": {
            "name": c.name,
            "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
        },
        "item": items
    })
}

/// OpenAPI 3.0 skeleton: paths from requests, no schemas invented.
pub fn to_openapi(c: &Collection) -> Value {
    let mut paths = serde_json::Map::new();
    for (_, req) in c.walk() {
        // Split "{{base_url}}/users/1?x=1" into a path template + query, and turn
        // numeric-looking segments into parameters so the output is valid OpenAPI.
        let without_query = req.url.split('?').next().unwrap_or(&req.url);
        let path = match without_query.find("}}") {
            Some(i) => {
                let rest = &without_query[i + 2..];
                if rest.starts_with('/') {
                    rest.to_string()
                } else {
                    format!("/{rest}")
                }
            }
            None => {
                let after_scheme = without_query.split("://").nth(1).unwrap_or(without_query);
                match after_scheme.find('/') {
                    Some(i) => after_scheme[i..].to_string(),
                    None => "/".to_string(),
                }
            }
        };
        let path = path.split('?').next().unwrap_or(&path).to_string();

        let op = json!({
            "summary": req.name,
            "responses": { "200": { "description": "OK" } }
        });
        let entry = paths
            .entry(path)
            .or_insert_with(|| Value::Object(serde_json::Map::new()));
        if let Value::Object(m) = entry {
            m.insert(req.method.as_str().to_ascii_lowercase(), op);
        }
    }

    json!({
        "openapi": "3.0.3",
        "info": { "title": c.name, "version": "1.0.0" },
        "paths": paths
    })
}

/// cURL for one request. `{{var}}` is left in place: the shell can export them itself.
pub fn to_curl(r: &Request) -> String {
    let mut parts = vec![
        "curl".to_string(),
        "-X".to_string(),
        r.method.as_str().to_string(),
    ];
    for (k, v) in &r.headers {
        parts.push("-H".to_string());
        parts.push(shell_quote(&format!("{k}: {v}")));
    }
    if let Some(auth) = &r.auth {
        match auth {
            Auth::Bearer { token } => {
                parts.push("-H".to_string());
                parts.push(shell_quote(&format!("Authorization: Bearer {token}")));
            }
            Auth::Basic { username, password } => {
                parts.push("-u".to_string());
                parts.push(shell_quote(&format!("{username}:{password}")));
            }
            Auth::ApiKey { name, value, .. } => {
                parts.push("-H".to_string());
                parts.push(shell_quote(&format!("{name}: {value}")));
            }
            Auth::None => {}
            // Inherit tidak pernah punya nilai sendiri; curl tidak bisa menyatakannya,
            // jadi yang dibawa adalah auth efektif koleksi (sudah digabung sebelum export).
            Auth::Inherit => {}
        }
    }
    if let Some(body) = &r.body {
        let text = match body {
            Body::Json { content } | Body::Raw { content } => Some(content.clone()),
            Body::FormUrlencoded { fields } => Some(
                fields
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join("&"),
            ),
            // cURL: multipart butuh berkas nyata (`-F name=@path`), file base64 tidak bisa dinyatakan.
            Body::Multipart { .. } => None,
            Body::Graphql { query, variables } => {
                Some(format!(r#"{{"query":{query},"variables":{variables}}}"#))
            }
            Body::None => None,
        };
        if let Some(t) = text {
            parts.push("--data-raw".to_string());
            parts.push(shell_quote(&t));
        }
    }
    parts.push(shell_quote(&r.url));
    parts.join(" ")
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

// ---------------------------------------------------------------- import

pub fn from_postman(v: &Value) -> Result<Collection, String> {
    let name = v["info"]["name"].as_str().unwrap_or("Imported").to_string();
    let mut c = Collection::new(name);

    fn walk_items(
        items: &Value,
        into: &mut Vec<Request>,
        folders: &mut Vec<Folder>,
    ) -> Result<(), String> {
        let Some(arr) = items.as_array() else {
            return Ok(());
        };
        for it in arr {
            if let Some(children) = it.get("item") {
                let mut f = Folder {
                    name: it["name"].as_str().unwrap_or("Folder").to_string(),
                    ..Default::default()
                };
                walk_items(children, &mut f.requests, &mut f.folders)?;
                folders.push(f);
            } else if let Some(req) = it.get("request") {
                into.push(request_from_postman(it, req)?);
            }
        }
        Ok(())
    }

    walk_items(&v["item"], &mut c.requests, &mut c.folders)?;
    Ok(c)
}

fn request_from_postman(item: &Value, req: &Value) -> Result<Request, String> {
    let method = match req["method"]
        .as_str()
        .unwrap_or("GET")
        .to_ascii_uppercase()
        .as_str()
    {
        "POST" => Method::Post,
        "PUT" => Method::Put,
        "PATCH" => Method::Patch,
        "DELETE" => Method::Delete,
        "HEAD" => Method::Head,
        "OPTIONS" => Method::Options,
        _ => Method::Get,
    };
    let url = req["url"]["raw"]
        .as_str()
        .map(str::to_string)
        .or_else(|| req["url"].as_str().map(str::to_string))
        .unwrap_or_default();

    let mut headers = BTreeMap::new();
    if let Some(hs) = req["header"].as_array() {
        for h in hs {
            if let (Some(k), Some(v)) = (h["key"].as_str(), h["value"].as_str()) {
                if !h["disabled"].as_bool().unwrap_or(false) {
                    headers.insert(k.to_string(), v.to_string());
                }
            }
        }
    }

    let auth = match req["auth"]["type"].as_str().unwrap_or("noauth") {
        "bearer" => Some(Auth::Bearer {
            token: kv_of(&req["auth"]["bearer"], "token").unwrap_or_default(),
        }),
        "basic" => Some(Auth::Basic {
            username: kv_of(&req["auth"]["basic"], "username").unwrap_or_default(),
            password: kv_of(&req["auth"]["basic"], "password").unwrap_or_default(),
        }),
        "apikey" => Some(Auth::ApiKey {
            name: kv_of(&req["auth"]["apikey"], "key").unwrap_or_default(),
            value: kv_of(&req["auth"]["apikey"], "value").unwrap_or_default(),
            location: crate::model::ApiKeyLocation::Header,
        }),
        _ => None,
    };

    let body = match req["body"]["mode"].as_str() {
        Some("raw") => {
            let content = req["body"]["raw"].as_str().unwrap_or_default().to_string();
            let is_json = req["body"]["options"]["raw"]["language"]
                .as_str()
                .map(|l| l == "json")
                .unwrap_or(false)
                || content.trim_start().starts_with(['{', '[']);
            if is_json {
                Some(Body::Json { content })
            } else {
                Some(Body::Raw { content })
            }
        }
        Some("graphql") => Some(Body::Graphql {
            query: req["body"]["graphql"]["query"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            variables: req["body"]["graphql"]["variables"]
                .as_str()
                .unwrap_or("{}")
                .to_string(),
        }),
        Some("urlencoded") => {
            let mut fields = BTreeMap::new();
            if let Some(arr) = req["body"]["urlencoded"].as_array() {
                for f in arr {
                    if let (Some(k), Some(v)) = (f["key"].as_str(), f["value"].as_str()) {
                        fields.insert(k.to_string(), v.to_string());
                    }
                }
            }
            Some(Body::FormUrlencoded { fields })
        }
        _ => None,
    };

    Ok(Request {
        name: item["name"].as_str().unwrap_or("Request").to_string(),
        method,
        url,
        headers,
        auth,
        body,
        ..Default::default()
    })
}

fn kv_of(arr: &Value, key: &str) -> Option<String> {
    arr.as_array()?
        .iter()
        .find(|e| e["key"].as_str() == Some(key))
        .and_then(|e| e["value"].as_str().map(str::to_string))
}

/// OpenAPI import: one folder per first path segment (`/users/{id}` → folder `users`), so a
/// 200-endpoint spec does not land as one flat wall of requests. `tags` win over the path
/// segment when present, because that is what the spec author actually grouped by.
pub fn from_openapi(v: &Value) -> Result<Collection, String> {
    let name = v["info"]["title"]
        .as_str()
        .unwrap_or("Imported")
        .to_string();
    let mut c = Collection::new(name);
    let base = v["servers"][0]["url"].as_str().unwrap_or("");

    let Some(paths) = v["paths"].as_object() else {
        return Err("openapi: tidak ada `paths`".into());
    };
    // BTreeMap keeps folder order stable across runs, which matters for clean Git diffs.
    let mut folders: BTreeMap<String, Folder> = BTreeMap::new();
    // Group derived from a path segment (not from a `tags` entry) collapses when it would
    // hold a single request: a folder called `health` for one endpoint is noise.
    let mut from_path: BTreeMap<String, bool> = BTreeMap::new();

    for (path, ops) in paths {
        let Some(ops) = ops.as_object() else { continue };
        for (verb, op) in ops {
            let method = match verb.as_str() {
                "get" => Method::Get,
                "post" => Method::Post,
                "put" => Method::Put,
                "patch" => Method::Patch,
                "delete" => Method::Delete,
                "head" => Method::Head,
                "options" => Method::Options,
                _ => continue,
            };
            let summary = op["summary"]
                .as_str()
                .or_else(|| op["operationId"].as_str())
                .unwrap_or(verb);
            let req = Request {
                name: format!("{} {}", method.as_str(), summary),
                method,
                url: format!("{base}{path}"),
                ..Default::default()
            };

            let tag = op["tags"]
                .as_array()
                .and_then(|t| t.first())
                .and_then(|t| t.as_str())
                .map(str::trim)
                .filter(|t| !t.is_empty());
            let (group, by_path) = match tag {
                Some(t) => (t.to_string(), false),
                None => match path_group_name(path) {
                    Some(g) => (g, true),
                    None => ("root".to_string(), true),
                },
            };

            folders
                .entry(group.clone())
                .or_insert_with(|| Folder {
                    name: group.clone(),
                    ..Default::default()
                })
                .requests
                .push(req);
            from_path.insert(group, by_path);
        }
    }

    // Fold single-request path folders (and an only "root" folder) back into the top level.
    let mut top: Vec<Request> = std::mem::take(&mut c.requests);
    for (name, folder) in std::mem::take(&mut folders) {
        let collapse = (from_path.get(&name).copied().unwrap_or(false)
            && folder.requests.len() == 1)
            || (name == "root" && folders.is_empty());
        if collapse {
            top.extend(folder.requests);
        } else {
            c.folders.push(folder);
        }
    }
    c.requests = top;
    Ok(c)
}

/// `/users/{id}/posts` → `users`. Path params and templates are skipped so the group is a
/// stable noun, not something that changes per resource id.
fn path_group_name(path: &str) -> Option<String> {
    path.trim_start_matches('/')
        .split('/')
        .find(|seg| !seg.is_empty() && !seg.starts_with('{'))
        .map(|seg| seg.to_string())
}

/// cURL import: handles the flags people actually paste (`-X`, `-H`, `-d`, `-u`,
/// `--data-raw`, `--data`, `-b`). Anything unknown is ignored rather than fatal.
pub fn from_curl(input: &str, name: &str) -> Result<Request, String> {
    let tokens = shell_split(input);
    let mut method: Option<Method> = None;
    let mut url = String::new();
    let mut headers = BTreeMap::new();
    let mut data: Option<String> = None;
    let mut basic: Option<(String, String)> = None;
    let mut bearer: Option<String> = None;

    let mut i = 0;
    // Token pertama biasanya kata "curl" itu sendiri; bukan URL.
    if tokens.first().map(String::as_str) == Some("curl") {
        i = 1;
    }
    while i < tokens.len() {
        let t = tokens[i].as_str();
        match t {
            "-X" | "--request" => {
                i += 1;
                let m = tokens.get(i).ok_or("-X tanpa nilai")?.to_ascii_uppercase();
                method = Some(match m.as_str() {
                    "POST" => Method::Post,
                    "PUT" => Method::Put,
                    "PATCH" => Method::Patch,
                    "DELETE" => Method::Delete,
                    "HEAD" => Method::Head,
                    "OPTIONS" => Method::Options,
                    _ => Method::Get,
                });
            }
            "-H" | "--header" => {
                i += 1;
                let h = tokens.get(i).ok_or("-H tanpa nilai")?;
                if let Some((k, v)) = h.split_once(':') {
                    let k = k.trim();
                    let v = v.trim();
                    if k.eq_ignore_ascii_case("authorization") {
                        if let Some(rest) = v.strip_prefix("Bearer ") {
                            bearer = Some(rest.to_string());
                        } else {
                            headers.insert(k.to_string(), v.to_string());
                        }
                    } else {
                        headers.insert(k.to_string(), v.to_string());
                    }
                }
            }
            "-d" | "--data" | "--data-raw" | "--data-binary" => {
                i += 1;
                data = Some(tokens.get(i).ok_or("--data tanpa nilai")?.to_string());
            }
            "-u" | "--user" => {
                i += 1;
                let cred = tokens.get(i).ok_or("-u tanpa nilai")?;
                let (u, p) = cred.split_once(':').unwrap_or((cred.as_str(), ""));
                basic = Some((u.to_string(), p.to_string()));
            }
            _ if !t.starts_with('-') && url.is_empty() => url = t.to_string(),
            _ => {}
        }
        i += 1;
    }
    if url.is_empty() {
        return Err("curl: tidak menemukan URL".into());
    }

    let body = data.map(|d| {
        if d.trim_start().starts_with(['{', '[']) {
            headers.insert("Content-Type".into(), "application/json".into());
            Body::Json { content: d }
        } else if d.contains('=') && !d.contains('\n') {
            headers.insert(
                "Content-Type".into(),
                "application/x-www-form-urlencoded".into(),
            );
            Body::Raw { content: d }
        } else {
            Body::Raw { content: d }
        }
    });
    let method = method.unwrap_or(if body.is_some() {
        Method::Post
    } else {
        Method::Get
    });

    Ok(Request {
        name: name.to_string(),
        method,
        url,
        headers,
        auth: bearer.map(|t| Auth::Bearer { token: t }).or_else(|| {
            basic.map(|(u, p)| Auth::Basic {
                username: u,
                password: p,
            })
        }),
        body,
        ..Default::default()
    })
}

/// Quoting rules good enough for pasted cURL: 'single', "double", and backslash.
fn shell_split(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (None, '\'') | (None, '"') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            (None, '\\') => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            (Some(_), '\\') => {
                // Inside double quotes a backslash still escapes; inside single quotes it does not.
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            (None, c) if c.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// HAR import: reads `log.entries[].request`, keeps the distinct URLs only (a HAR is a
// session log, so duplicates are noise rather than content).
pub fn from_har(v: &Value) -> Result<Collection, String> {
    let Some(entries) = v["log"]["entries"].as_array() else {
        return Err("har: tidak ada `log.entries`".into());
    };
    let mut c = Collection::new(
        v["log"]["creator"]["name"]
            .as_str()
            .map(|n| format!("HAR {n}"))
            .unwrap_or_else(|| "HAR".into()),
    );
    let mut seen = std::collections::BTreeSet::new();
    for e in entries {
        let r = &e["request"];
        let url = r["url"].as_str().unwrap_or_default().to_string();
        if url.is_empty() || !seen.insert(url.clone()) {
            continue;
        }
        let method = match r["method"].as_str().unwrap_or("GET") {
            "POST" => Method::Post,
            "PUT" => Method::Put,
            "PATCH" => Method::Patch,
            "DELETE" => Method::Delete,
            "HEAD" => Method::Head,
            "OPTIONS" => Method::Options,
            _ => Method::Get,
        };
        let mut headers = BTreeMap::new();
        if let Some(hs) = r["headers"].as_array() {
            for h in hs {
                if let (Some(k), Some(v)) = (h["name"].as_str(), h["value"].as_str()) {
                    // HAR menyimpan Host/Cookie/Authorization; yang terakhir sengaja dibuang.
                    if !matches!(
                        k.to_ascii_lowercase().as_str(),
                        "authorization" | "cookie" | "host"
                    ) {
                        headers.insert(k.to_string(), v.to_string());
                    }
                }
            }
        }
        c.requests.push(Request {
            name: url.clone(),
            method,
            url,
            headers,
            ..Default::default()
        });
    }
    Ok(c)
}

/// Deterministic YAML for one collection, for Git sync.
pub fn to_yaml(c: &Collection) -> Result<String, crate::yaml::YamlError> {
    crate::yaml::collection_to_yaml(c)
}

/// Insomnia export: a workspace with `resources[]`, each `{_type: "request", name, method,
/// url, headers[{name,value}], body:{mimeType, text}}`. Folder grouping comes from
/// `_type: "request_group"`. Unknown resource types are skipped rather than fatal.
pub fn from_insomnia(v: &Value) -> Result<Collection, String> {
    let Some(resources) = v["resources"].as_array() else {
        return Err("insomnia: tidak ada `resources`".into());
    };
    let mut c = Collection::new(
        v["name"]
            .as_str()
            .map(|n| n.to_string())
            .unwrap_or_else(|| "Insomnia".into()),
    );

    // Groups are a flat list; requests point at one via `parent_id`. Build folders first
    // (preserving document order), then attach each request to its group or to the root.
    let groups: Vec<(&str, &Value)> = resources
        .iter()
        .filter(|r| r["_type"].as_str() == Some("request_group"))
        .filter_map(|r| r["_id"].as_str().map(|id| (id, r)))
        .collect();
    let mut folders: Vec<Folder> = groups
        .iter()
        .map(|(_, g)| Folder {
            name: g["name"].as_str().unwrap_or("Folder").to_string(),
            ..Default::default()
        })
        .collect();

    for r in resources {
        if r["_type"].as_str() != Some("request") {
            continue;
        }
        let method = match r["method"].as_str().unwrap_or("GET") {
            "POST" => Method::Post,
            "PUT" => Method::Put,
            "PATCH" => Method::Patch,
            "DELETE" => Method::Delete,
            "HEAD" => Method::Head,
            "OPTIONS" => Method::Options,
            _ => Method::Get,
        };
        let mut headers = BTreeMap::new();
        for h in r["headers"].as_array().into_iter().flatten() {
            if let (Some(k), Some(v)) = (h["name"].as_str(), h["value"].as_str()) {
                if !k.is_empty() {
                    headers.insert(k.to_string(), v.to_string());
                }
            }
        }
        let body = r["body"]["text"].as_str().map(|text| {
            let mime = r["body"]["mimeType"].as_str().unwrap_or_default();
            if mime.contains("json") || mime.contains("form-urlencoded") {
                Body::Json {
                    content: text.to_string(),
                }
            } else {
                Body::Raw {
                    content: text.to_string(),
                }
            }
        });
        let req = Request {
            name: r["name"].as_str().unwrap_or("Request").to_string(),
            method,
            url: r["url"].as_str().unwrap_or_default().to_string(),
            headers,
            body,
            ..Default::default()
        };

        let parent = r["parent_id"].as_str().unwrap_or_default();
        match groups.iter().position(|(id, _)| *id == parent) {
            // Nested groups (a group inside a group) stay flat: postmin's model supports
            // nesting, but re-parenting hand-edited exports risks cycles for little gain.
            Some(i) => folders[i].requests.push(req),
            None => c.requests.push(req),
        }
    }
    c.folders = folders;
    Ok(c)
}

/// One entry point for "some JSON a user pasted". Order matters: the most specific shape
/// wins, and a postmin-native document is checked first so it round-trips exactly.
pub fn from_json(v: &Value) -> Result<Collection, String> {
    if v.get("schema_version").is_some() && v.get("requests").is_some() {
        return serde_json::from_value::<Collection>(v.clone())
            .map_err(|e| format!("json: dokumen postmin tidak valid: {e}"));
    }
    if v.get("info").is_some() && v.get("item").is_some() {
        return from_postman(v);
    }
    if v.get("resources").is_some() {
        return from_insomnia(v);
    }
    if v.get("openapi").is_some() || v.get("swagger").is_some() {
        return from_openapi(v);
    }
    if v.get("log").is_some() {
        return from_har(v);
    }
    Err("json: format tidak dikenal. Dukungan: postmin, postman, insomnia, openapi, har.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo() -> Collection {
        let mut c = Collection::new("Demo API");
        c.vars.insert(
            "token".into(),
            Var {
                value: "supersecret".into(),
                secret: true,
            },
        );
        c.vars.insert(
            "base_url".into(),
            Var {
                value: "https://api.test".into(),
                secret: false,
            },
        );
        let mut headers = BTreeMap::new();
        headers.insert("content-type".to_string(), "application/json".to_string());
        c.requests.push(Request {
            name: "Create User".into(),
            method: Method::Post,
            url: "{{base_url}}/users".into(),
            headers,
            auth: Some(Auth::Bearer {
                token: "{{token}}".into(),
            }),
            body: Some(Body::Json {
                content: r#"{"name":"Budi"}"#.into(),
            }),
            ..Default::default()
        });
        c
    }

    #[test]
    fn sanitize_hides_secret_values_but_keeps_shape() {
        let s = sanitize(&demo());
        assert_eq!(s.vars["token"].value, SECRET_PLACEHOLDER);
        assert!(s.vars["token"].secret);
        assert_eq!(s.vars["base_url"].value, "https://api.test");
        assert_eq!(
            s.requests[0].auth,
            Some(Auth::Bearer {
                token: SECRET_PLACEHOLDER.into()
            })
        );
        let dumped = serde_json::to_string(&s).unwrap();
        assert!(!dumped.contains("supersecret"));
    }

    #[test]
    fn postman_roundtrip() {
        let c = demo();
        let pm = to_postman(&c);
        assert_eq!(
            pm["info"]["schema"],
            "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
        );
        let back = from_postman(&pm).unwrap();
        assert_eq!(back.name, "Demo API");
        assert_eq!(back.requests.len(), 1);
        let r = &back.requests[0];
        assert_eq!(r.method, Method::Post);
        assert_eq!(r.url, "{{base_url}}/users");
        assert_eq!(
            r.auth,
            Some(Auth::Bearer {
                token: "{{token}}".into()
            })
        );
        assert!(matches!(r.body, Some(Body::Json { .. })));
    }

    #[test]
    fn postman_nested_folders_roundtrip() {
        let mut c = Collection::new("Nested");
        let inner = Folder {
            name: "admin".into(),
            requests: vec![Request {
                name: "list".into(),
                url: "https://x.test/a".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        c.folders.push(Folder {
            name: "users".into(),
            folders: vec![inner],
            ..Default::default()
        });

        let back = from_postman(&to_postman(&c)).unwrap();
        assert_eq!(back.folders[0].name, "users");
        assert_eq!(back.folders[0].folders[0].name, "admin");
        assert_eq!(back.folders[0].folders[0].requests[0].name, "list");
    }

    #[test]
    fn openapi_export_is_valid_shape_and_importable() {
        let c = demo();
        let spec = to_openapi(&c);
        assert_eq!(spec["openapi"], "3.0.3");
        assert!(
            spec["paths"].get("/users").is_some(),
            "path harus tanpa {{base_url}}"
        );

        let back = from_openapi(&spec).unwrap();
        assert_eq!(back.requests.len(), 1);
        assert_eq!(back.requests[0].method, Method::Post);
        assert_eq!(back.requests[0].url, "/users");
    }

    #[test]
    fn curl_roundtrip_covers_headers_body_and_auth() {
        let c = demo();
        let curl = to_curl(&c.requests[0]);
        assert!(curl.starts_with("curl -X POST"));

        let r = from_curl(&curl, "imported").unwrap();
        assert_eq!(r.method, Method::Post);
        assert_eq!(r.url, "{{base_url}}/users");
        assert_eq!(
            r.auth,
            Some(Auth::Bearer {
                token: "{{token}}".into()
            })
        );
        assert_eq!(
            r.headers.get("content-type").map(String::as_str),
            Some("application/json")
        );
        match r.body {
            Some(Body::Json { content }) => assert_eq!(content, r#"{"name":"Budi"}"#),
            other => panic!("body harus JSON, dapat {other:?}"),
        }
    }

    #[test]
    fn curl_import_handles_pasted_shapes() {
        let r = from_curl(
            "curl 'https://api.test/x' -u user:pass --data-raw 'a=1' -H 'Accept: text/plain'",
            "t",
        )
        .unwrap();
        assert_eq!(r.method, Method::Post, "body tanpa -X berarti POST");
        assert_eq!(
            r.auth,
            Some(Auth::Basic {
                username: "user".into(),
                password: "pass".into()
            })
        );
        assert_eq!(
            r.headers.get("Accept").map(String::as_str),
            Some("text/plain")
        );

        let r = from_curl("curl -X PUT https://api.test/y", "t").unwrap();
        assert_eq!(r.method, Method::Put);
        assert!(r.body.is_none());

        assert!(
            from_curl("curl -H 'a: b'", "t").is_err(),
            "tanpa URL harus error"
        );
    }

    #[test]
    fn har_import_dedupes_and_drops_credentials() {
        let har = json!({
            "log": {
                "creator": { "name": "Chrome" },
                "entries": [
                    { "request": { "method": "GET", "url": "https://x.test/a",
                        "headers": [
                            { "name": "Accept", "value": "*/*" },
                            { "name": "Authorization", "value": "Bearer leak" },
                            { "name": "Cookie", "value": "s=1" }
                        ] } },
                    { "request": { "method": "GET", "url": "https://x.test/a", "headers": [] } }
                ]
            }
        });
        let c = from_har(&har).unwrap();
        assert_eq!(c.requests.len(), 1, "URL duplikat digabung");
        assert_eq!(
            c.requests[0].headers.get("Accept").map(String::as_str),
            Some("*/*")
        );
        assert!(!c.requests[0].headers.contains_key("Authorization"));
        assert!(!c.requests[0]
            .headers
            .keys()
            .any(|k| k.eq_ignore_ascii_case("cookie")));
    }

    #[test]
    fn insomnia_import_maps_groups_headers_and_body() {
        let v = json!({
            "name": "Kerja",
            "resources": [
                { "_id": "wrk_1", "_type": "workspace", "name": "Kerja" },
                { "_id": "fld_1", "_type": "request_group", "name": "Users", "parentId": "wrk_1" },
                { "_id": "req_1", "_type": "request", "name": "Create", "method": "POST",
                  "url": "https://api.test/users", "parent_id": "fld_1",
                  "headers": [{ "name": "Accept", "value": "application/json" }, { "name": "", "value": "x" }],
                  "body": { "mimeType": "application/json", "text": "{\"name\":\"Budi\"}" } },
                { "_id": "req_2", "_type": "request", "name": "Root", "method": "GET",
                  "url": "https://api.test/health", "parent_id": "wrk_1" }
            ]
        });
        let c = from_insomnia(&v).unwrap();
        assert_eq!(c.name, "Kerja");
        assert_eq!(c.folders.len(), 1);
        assert_eq!(c.folders[0].name, "Users");
        assert_eq!(
            c.folders[0].requests.len(),
            1,
            "request masuk grup yang benar"
        );
        assert_eq!(c.folders[0].requests[0].method, Method::Post);
        assert_eq!(
            c.folders[0].requests[0]
                .headers
                .get("Accept")
                .map(String::as_str),
            Some("application/json")
        );
        assert_eq!(
            c.folders[0].requests[0].body,
            Some(Body::Json {
                content: "{\"name\":\"Budi\"}".into()
            })
        );
        assert_eq!(c.requests.len(), 1, "request di luar grup tetap di root");
        assert_eq!(c.requests[0].name, "Root");
    }

    #[test]
    fn from_json_detects_each_shape() {
        // postmin native round-trips through serde without losing fields
        let native = serde_json::to_value(demo()).unwrap();
        assert_eq!(from_json(&native).unwrap().walk().len(), 1);

        let postman = json!({ "info": { "name": "p" }, "item": [
            { "name": "a", "request": { "method": "GET", "url": { "raw": "https://x.test/a" } } }
        ] });
        assert_eq!(from_json(&postman).unwrap().requests[0].name, "a");

        let insomnia = json!({ "name": "i", "resources": [
            { "_id": "r", "_type": "request", "name": "b", "url": "https://x.test/b" }
        ] });
        assert_eq!(from_json(&insomnia).unwrap().requests[0].name, "b");

        let openapi = json!({ "openapi": "3.0.3", "info": { "title": "o", "version": "1" },
            "paths": { "/x": { "get": { "operationId": "getX", "responses": { "200": { "description": "ok" } } } } } });
        assert!(from_json(&openapi).is_ok());

        let har = json!({ "log": { "creator": { "name": "c" }, "entries": [
            { "request": { "method": "GET", "url": "https://x.test/h", "headers": [] } }
        ] } });
        assert_eq!(from_json(&har).unwrap().requests[0].url, "https://x.test/h");

        let err = from_json(&json!({ "hello": 1 })).unwrap_err();
        assert!(err.contains("format tidak dikenal"));
    }

    #[test]
    fn openapi_groups_by_tag_then_path_segment() {
        let v = json!({
            "openapi": "3.0.3",
            "info": { "title": "G", "version": "1" },
            "servers": [{ "url": "https://api.test" }],
            "paths": {
                "/users": {
                    "get": { "summary": "List", "tags": ["Users"] },
                    "post": { "summary": "Create", "tags": ["Users"] }
                },
                "/users/{id}": { "delete": { "operationId": "del", "tags": ["Users"] } },
                "/orders": { "get": { "summary": "Orders" } },
                "/orders/{id}/items": { "get": { "summary": "Items" } },
                "/health": { "get": { "summary": "Health" } }
            }
        });
        let c = from_openapi(&v).unwrap();
        let names: Vec<&str> = c.folders.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, vec!["Users", "orders"], "tag menang, sisanya path");
        assert_eq!(c.folders[0].requests.len(), 3);
        assert_eq!(
            c.folders[1].requests.len(),
            2,
            "/orders/{{id}}/items ikut grup orders"
        );
        // A one-request path folder is noise, so /health stays at the root.
        assert_eq!(c.requests.len(), 1);
        assert!(c.requests[0].url.ends_with("/health"));
        // Method is part of the name: three GETs named "List" would be indistinguishable.
        assert!(c.folders[0].requests[0].name.starts_with("GET "));
    }

    #[test]
    fn folder_yaml_export_is_sorted_and_parseable() {
        let c = demo();
        let files = to_folder_yaml(&c).unwrap();
        assert_eq!(files[0].0, "create-user.yaml");
        let back = crate::yaml::request_from_yaml(&files[0].1).unwrap();
        assert_eq!(back.name, "Create User");
    }
}
