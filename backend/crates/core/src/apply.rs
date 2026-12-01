//! Turn a stored `Request` + variables into concrete wire parts.
//! Shared by the API (server-side resolution, so secrets never reach the browser) and the CLI.

use crate::model::{Auth, Body, Defaults, Request, Var};
use crate::resolver::{resolve, Ctx};
use std::collections::BTreeMap;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Rendered {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    /// Variable names referenced but undefined anywhere in scope.
    pub missing: Vec<String>,
}

pub fn render(req: &Request, scopes: &[&BTreeMap<String, Var>]) -> Rendered {
    render_with(req, scopes, false)
}

/// Seperti [`render`], tapi dengan header + auth warisan dari koleksi.
pub fn render_with_defaults(
    req: &Request,
    scopes: &[&BTreeMap<String, Var>],
    defaults: Option<&Defaults>,
) -> Rendered {
    render_full(req, scopes, false, defaults)
}

/// Same as [`render`] but replaces secret values with a mask. Use this for anything the
/// browser or a log will see: masking at the resolver means the real value never leaves
/// the process, even if it lands in a URL query or an odd header.
pub fn render_masked(req: &Request, scopes: &[&BTreeMap<String, Var>]) -> Rendered {
    render_with(req, scopes, true)
}

fn render_with(req: &Request, scopes: &[&BTreeMap<String, Var>], mask: bool) -> Rendered {
    render_full(req, scopes, mask, None)
}

fn render_full(
    req: &Request,
    scopes: &[&BTreeMap<String, Var>],
    mask: bool,
    defaults: Option<&Defaults>,
) -> Rendered {
    let mut ctx = Ctx::new(scopes.to_vec());
    ctx.mask_secrets = mask;
    let mut out = Rendered::default();

    let r = resolve(&req.url, &ctx);
    out.url = r.text;
    merge(&mut out.missing, r.missing);

    // Header koleksi dulu, header request menimpa per nama (case-insensitive). Urutan ini
    // penting: nama dan casing yang dipakai pengguna di request harus menang.
    if let Some(d) = defaults {
        for (k, v) in &d.headers {
            // Request boleh mematikan header warisan tertentu tanpa menghapusnya dari koleksi.
            if req
                .disabled_headers
                .iter()
                .any(|d| d.eq_ignore_ascii_case(k))
            {
                continue;
            }
            let r = resolve(v, &ctx);
            merge(&mut out.missing, r.missing);
            out.headers.push((k.clone(), r.text));
        }
    }
    for (k, v) in &req.headers {
        let r = resolve(v, &ctx);
        merge(&mut out.missing, r.missing);
        override_header(&mut out.headers, k, &r.text);
    }

    if let Some(body) = &req.body {
        apply_body(body, &ctx, &mut out);
    }
    // `Inherit` means "pakai auth koleksi"; `None` mematikan auth koleksi untuk request ini.
    let auth = match req.auth.as_ref() {
        Some(Auth::Inherit) | None => defaults.map(|d| &d.auth).unwrap_or(&Auth::None),
        Some(other) => other,
    };
    apply_auth(auth, &ctx, &mut out);
    out
}

#[cfg(test)]
mod defaults_tests {
    use super::*;
    use crate::model::{Collection, Folder, Method};

    fn vars(pairs: &[(&str, &str)]) -> BTreeMap<String, Var> {
        pairs
            .iter()
            .map(|(k, v)| {
                (
                    k.to_string(),
                    Var {
                        value: v.to_string(),
                        secret: false,
                    },
                )
            })
            .collect()
    }

    #[test]
    fn folder_chain_overrides_collection_and_child_can_disable() {
        let mut c = Collection::new("c");
        c.headers.insert("x-team".into(), "root".into());
        c.headers.insert("x-lang".into(), "rust".into());
        c.auth = Auth::Bearer {
            token: "root".into(),
        };

        // Folder pertama: menimpa x-team, menambah x-folder, tidak menyentuh auth.
        let mut inner = Folder {
            name: "inner".into(),
            ..Default::default()
        };
        inner.headers.insert("X-Team".into(), "folder".into());
        inner.headers.insert("x-folder".into(), "yes".into());

        let mut outer = Folder {
            name: "outer".into(),
            ..Default::default()
        };
        outer.headers.insert("x-outer".into(), "1".into());
        outer.folders.push(inner);
        let inner = outer.folders[0].clone();
        let outer_headers = outer.headers.clone();
        c.folders.push(outer);

        let defaults = c
            .defaults()
            .push(&outer_headers, true, &Auth::Inherit, true)
            .push(
                &inner.headers,
                inner.headers_enabled,
                &inner.auth,
                inner.auth_enabled,
            );
        assert_eq!(defaults.headers["X-Team"], "folder", "folder menang");
        assert_eq!(defaults.headers["x-lang"], "rust", "root tetap terwarisi");
        assert_eq!(defaults.headers["x-outer"], "1");
        assert_eq!(
            defaults.auth,
            Auth::Bearer {
                token: "root".into()
            },
            "folder Inherit tidak mengubah auth"
        );

        // Folder dengan header dimatikan tidak menyumbang apa pun.
        let off = c
            .defaults()
            .push(&outer_headers, false, &Auth::Inherit, true);
        assert!(!off.headers.contains_key("x-outer"));
        assert_eq!(off.headers["x-team"], "root");
    }

    #[test]
    fn collection_headers_are_inherited_and_request_overrides_by_name() {
        let mut c = Collection::new("c");
        c.headers.insert("x-team".into(), "one".into());
        c.headers.insert("x-lang".into(), "rust".into());
        let req = Request {
            name: "r".into(),
            method: Method::Get,
            url: "https://x.test".into(),
            headers: BTreeMap::from([("X-LANG".into(), "go".into())]),
            ..Default::default()
        };
        let r = render_with_defaults(&req, &[&vars(&[])], Some(&c.defaults()));
        assert!(r.headers.iter().any(|(k, v)| k == "x-team" && v == "one"));
        // Request menang dengan casing miliknya, header koleksi tidak digandakan.
        let lang: Vec<_> = r
            .headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("x-lang"))
            .collect();
        assert_eq!(lang.len(), 1);
        assert_eq!(lang[0], &("X-LANG".to_string(), "go".to_string()));
    }

    #[test]
    fn inherit_uses_collection_auth_and_none_turns_it_off() {
        let mut c = Collection::new("c");
        c.auth = Auth::Bearer {
            token: "{{tok}}".into(),
        };
        let env = vars(&[("tok", "abc")]);

        let inherit = Request {
            name: "r".into(),
            url: "https://x.test".into(),
            auth: Some(Auth::Inherit),
            ..Default::default()
        };
        let r = render_with_defaults(&inherit, &[&env], Some(&c.defaults()));
        assert!(r
            .headers
            .iter()
            .any(|(k, v)| k == "authorization" && v == "Bearer abc"));

        let off = Request {
            name: "r".into(),
            url: "https://x.test".into(),
            auth: Some(Auth::None),
            ..Default::default()
        };
        let r = render_with_defaults(&off, &[&env], Some(&c.defaults()));
        assert!(!r.headers.iter().any(|(k, _)| k == "authorization"));

        // Tanpa defaults sama sekali (mis. import lama), inherit tidak error.
        let r = render(&inherit, &[&env]);
        assert!(r.headers.is_empty());
    }

    #[test]
    fn disabled_headers_drop_inherited_ones_only() {
        let mut c = Collection::new("c");
        c.headers.insert("x-team".into(), "one".into());
        c.headers.insert("x-lang".into(), "rust".into());
        let req = Request {
            name: "r".into(),
            url: "https://x.test".into(),
            headers: BTreeMap::from([("x-local".into(), "yes".into())]),
            disabled_headers: vec!["X-TEAM".into()],
            ..Default::default()
        };
        let r = render_with_defaults(&req, &[&vars(&[])], Some(&c.defaults()));
        assert!(!r.headers.iter().any(|(k, _)| k == "x-team"));
        assert!(r.headers.iter().any(|(k, v)| k == "x-lang" && v == "rust"));
        assert!(r.headers.iter().any(|(k, v)| k == "x-local" && v == "yes"));
    }

    #[test]
    fn collection_headers_resolve_variables() {
        let mut c = Collection::new("c");
        c.headers.insert("x-token".into(), "{{tok}}".into());
        let env = vars(&[("tok", "abc")]);
        let req = Request {
            name: "r".into(),
            url: "https://x.test".into(),
            ..Default::default()
        };
        let r = render_with_defaults(&req, &[&env], Some(&c.defaults()));
        assert!(r.headers.iter().any(|(k, v)| k == "x-token" && v == "abc"));
    }
}

fn apply_body(body: &Body, ctx: &Ctx<'_>, out: &mut Rendered) {
    match body {
        Body::None => {}
        Body::Json { content } => {
            let r = resolve(content, ctx);
            merge(&mut out.missing, r.missing);
            out.body = Some(r.text.into_bytes());
            set_header(&mut out.headers, "content-type", "application/json");
        }
        Body::Raw { content } => {
            let r = resolve(content, ctx);
            merge(&mut out.missing, r.missing);
            out.body = Some(r.text.into_bytes());
        }
        Body::Graphql { query, variables } => {
            let q = resolve(query, ctx);
            let v = resolve(variables, ctx);
            merge(&mut out.missing, q.missing);
            merge(&mut out.missing, v.missing);
            let vars: serde_json::Value = if v.text.trim().is_empty() {
                serde_json::json!({})
            } else {
                serde_json::from_str(&v.text)
                    .unwrap_or_else(|_| serde_json::json!({ "__raw": v.text }))
            };
            let payload = serde_json::json!({ "query": q.text, "variables": vars });
            out.body = Some(payload.to_string().into_bytes());
            set_header(&mut out.headers, "content-type", "application/json");
        }
        Body::FormUrlencoded { fields } => {
            let mut pairs = Vec::with_capacity(fields.len());
            for (k, v) in fields {
                let r = resolve(v, ctx);
                merge(&mut out.missing, r.missing);
                pairs.push(format!("{}={}", urlencode(k), urlencode(&r.text)));
            }
            out.body = Some(pairs.join("&").into_bytes());
            set_header(
                &mut out.headers,
                "content-type",
                "application/x-www-form-urlencoded",
            );
        }
        Body::Multipart { fields } => {
            let mut parts = Vec::with_capacity(fields.len());
            for f in fields {
                if f.name.trim().is_empty() {
                    continue;
                }
                match &f.file {
                    Some(file) => {
                        let bytes = base64_decode(&file.data).unwrap_or_default();
                        let ct = if file.content_type.trim().is_empty() {
                            "application/octet-stream"
                        } else {
                            file.content_type.trim()
                        };
                        parts.push(crate::multipart::Part::file(
                            f.name.clone(),
                            file.file_name.clone(),
                            ct.to_string(),
                            bytes,
                        ));
                    }
                    None => {
                        // Resolve per field, sebelum dibungkus: `{{token}}` harus jadi nilai
                        // environment, bukan teks literal.
                        let r = resolve(&f.value, ctx);
                        merge(&mut out.missing, r.missing);
                        parts.push(crate::multipart::Part::text(f.name.clone(), r.text));
                    }
                }
            }
            let (ct, body) = crate::multipart::build(&parts);
            out.body = Some(body);
            set_header(&mut out.headers, "content-type", &ct);
        }
    }
}

fn apply_auth(auth: &Auth, ctx: &Ctx<'_>, out: &mut Rendered) {
    match auth {
        // `Inherit` sudah digabung sebelum sampai sini; kalau masih tersisa berarti tidak
        // ada auth koleksi, dan itu sama dengan tanpa auth.
        Auth::None | Auth::Inherit => {}
        Auth::Bearer { token } => {
            let r = resolve(token, ctx);
            merge(&mut out.missing, r.missing);
            set_header(
                &mut out.headers,
                "authorization",
                &format!("Bearer {}", r.text),
            );
        }
        Auth::Basic { username, password } => {
            let u = resolve(username, ctx);
            let p = resolve(password, ctx);
            merge(&mut out.missing, u.missing);
            merge(&mut out.missing, p.missing);
            let raw = format!("{}:{}", u.text, p.text);
            set_header(
                &mut out.headers,
                "authorization",
                &format!("Basic {}", base64_encode(raw.as_bytes())),
            );
        }
        Auth::ApiKey {
            name,
            value,
            location,
        } => {
            let v = resolve(value, ctx);
            merge(&mut out.missing, v.missing);
            match location {
                crate::model::ApiKeyLocation::Header => set_header(&mut out.headers, name, &v.text),
                crate::model::ApiKeyLocation::Query => {
                    let sep = if out.url.contains('?') { '&' } else { '?' };
                    out.url.push(sep);
                    out.url
                        .push_str(&format!("{}={}", urlencode(name), urlencode(&v.text)));
                }
            }
        }
    }
}

/// Case-insensitive; an explicit user header always wins over a derived one.
fn set_header(headers: &mut Vec<(String, String)>, name: &str, value: &str) {
    if headers.iter().any(|(k, _)| k.eq_ignore_ascii_case(name)) {
        return;
    }
    headers.push((name.to_string(), value.to_string()));
}

/// Sama seperti [`set_header`], tapi entri warisan koleksi yang cocok diganti seluruhnya:
/// header request menang termasuk casing yang diketik pengguna, dan tidak digandakan.
fn override_header(headers: &mut Vec<(String, String)>, name: &str, value: &str) {
    if let Some(entry) = headers
        .iter_mut()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
    {
        *entry = (name.to_string(), value.to_string());
        return;
    }
    headers.push((name.to_string(), value.to_string()));
}

fn merge(missing: &mut Vec<String>, add: Vec<String>) {
    for m in add {
        if !missing.contains(&m) {
            missing.push(m);
        }
    }
}

/// Minimal base64 decode. Returns None on invalid input (strict: no whitespace, padding
/// optional only at the end).
pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if !s.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    for chunk in s.as_bytes().chunks(4) {
        let mut vals = [0u8; 4];
        let mut pad = 0;
        for (i, &b) in chunk.iter().enumerate() {
            vals[i] = match b {
                b'A'..=b'Z' => b - b'A',
                b'a'..=b'z' => b - b'a' + 26,
                b'0'..=b'9' => b - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                b'=' => {
                    pad += 1;
                    0
                }
                _ => return None,
            };
        }
        if pad > 2 {
            return None;
        }
        let n = (vals[0] as u32) << 18
            | (vals[1] as u32) << 12
            | (vals[2] as u32) << 6
            | vals[3] as u32;
        out.push((n >> 16) as u8);
        if pad < 2 {
            out.push((n >> 8) as u8);
        }
        if pad < 1 {
            out.push(n as u8);
        }
    }
    Some(out)
}

fn urlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Minimal base64 (RFC 4648). Exposed because the API needs it for CSP hashes.
pub fn base64_encode(input: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Strip values of secret-looking query params so history/logs stay clean.
pub fn mask_url(url: &str) -> String {
    let Some((base, query)) = url.split_once('?') else {
        return url.to_string();
    };
    const KEYS: &[&str] = &[
        "token",
        "api_key",
        "apikey",
        "key",
        "password",
        "secret",
        "access_token",
    ];
    let masked: Vec<String> = query
        .split('&')
        .map(|kv| match kv.split_once('=') {
            Some((k, _)) if KEYS.iter().any(|s| k.eq_ignore_ascii_case(s)) => {
                format!("{k}=••••")
            }
            _ => kv.to_string(),
        })
        .collect();
    format!("{base}?{}", masked.join("&"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ApiKeyLocation, Method};

    fn vars(pairs: &[(&str, &str)]) -> BTreeMap<String, Var> {
        pairs
            .iter()
            .map(|(k, v)| {
                (
                    k.to_string(),
                    Var {
                        value: v.to_string(),
                        secret: false,
                    },
                )
            })
            .collect()
    }

    #[test]
    fn resolves_url_headers_and_body() {
        let env = vars(&[("base_url", "https://api.test"), ("name", "Budi")]);
        let req = Request {
            url: "{{base_url}}/users".into(),
            headers: BTreeMap::from([("x-lang".to_string(), "{{$missingish}}".to_string())]),
            body: Some(Body::Json {
                content: r#"{"name":"{{name}}"}"#.into(),
            }),
            ..Default::default()
        };
        let r = render(&req, &[&env]);
        assert_eq!(r.url, "https://api.test/users");
        assert_eq!(r.body.unwrap(), br#"{"name":"Budi"}"#);
        assert!(r
            .headers
            .iter()
            .any(|(k, v)| k == "content-type" && v == "application/json"));
        assert_eq!(r.missing, vec!["$missingish".to_string()]);
    }

    #[test]
    fn bearer_and_basic_auth() {
        let env = vars(&[("tok", "abc123")]);
        let bearer = Request {
            auth: Some(Auth::Bearer {
                token: "{{tok}}".into(),
            }),
            ..Default::default()
        };
        let r = render(&bearer, &[&env]);
        assert!(r
            .headers
            .iter()
            .any(|(k, v)| k == "authorization" && v == "Bearer abc123"));

        let basic = Request {
            auth: Some(Auth::Basic {
                username: "u".into(),
                password: "p".into(),
            }),
            ..Default::default()
        };
        let r = render(&basic, &[&env]);
        // base64("u:p") = dTpw
        assert!(r
            .headers
            .iter()
            .any(|(k, v)| k == "authorization" && v == "Basic dTpw"));
    }

    #[test]
    fn api_key_query_is_appended_and_encoded() {
        let req = Request {
            url: "https://x.test/a".into(),
            auth: Some(Auth::ApiKey {
                name: "api key".into(),
                value: "a b".into(),
                location: ApiKeyLocation::Query,
            }),
            ..Default::default()
        };
        let r = render(&req, &[&vars(&[])]);
        assert_eq!(r.url, "https://x.test/a?api+key=a+b");
    }

    #[test]
    fn form_and_graphql_bodies() {
        let env = vars(&[("q", "k")]);
        let mut fields = BTreeMap::new();
        fields.insert("a b".to_string(), "{{q}}&".to_string());
        let req = Request {
            body: Some(Body::FormUrlencoded { fields }),
            ..Default::default()
        };
        let r = render(&req, &[&env]);
        assert_eq!(r.body.unwrap(), b"a+b=k%26");

        let gql = Request {
            body: Some(Body::Graphql {
                query: "{ me }".into(),
                variables: r#"{"x":1}"#.into(),
            }),
            ..Default::default()
        };
        let r = render(&gql, &[&vars(&[])]);
        let json: serde_json::Value = serde_json::from_slice(&r.body.unwrap()).unwrap();
        assert_eq!(json["query"], "{ me }");
        assert_eq!(json["variables"]["x"], 1);
    }

    #[test]
    fn method_default_is_get_and_url_masking_hides_secrets() {
        assert_eq!(Method::default(), Method::Get);
        assert_eq!(
            mask_url("https://x.test/a?token=abc&page=2&api_key=zzz"),
            "https://x.test/a?token=••••&page=2&api_key=••••"
        );
        assert_eq!(mask_url("https://x.test/a"), "https://x.test/a");
    }
}
