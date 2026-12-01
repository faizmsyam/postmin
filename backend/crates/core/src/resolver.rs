//! `{{variable}}` resolution: scope chain (later scope wins), dynamic vars, missing tracking.

use crate::model::Var;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Ctx<'a> {
    /// Lowest priority first: global -> environment -> collection -> folder.
    pub scopes: Vec<&'a BTreeMap<String, Var>>,
    /// Replace secret values with a mask. Use for UI/export, never for a real send.
    pub mask_secrets: bool,
}

impl<'a> Ctx<'a> {
    pub fn new(scopes: Vec<&'a BTreeMap<String, Var>>) -> Self {
        Ctx {
            scopes,
            mask_secrets: false,
        }
    }

    fn lookup(&self, key: &str) -> Option<&Var> {
        self.scopes.iter().rev().find_map(|s| s.get(key))
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Resolved {
    pub text: String,
    /// Names referenced but undefined; resolved text keeps `{{name}}` verbatim.
    pub missing: Vec<String>,
}

pub fn resolve(input: &str, ctx: &Ctx<'_>) -> Resolved {
    let mut out = String::with_capacity(input.len());
    let mut missing = Vec::new();
    let mut rest = input;

    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            out.push_str(&rest[start..]);
            return Resolved { text: out, missing };
        };
        let name = after[..end].trim();
        let tail = &after[end + 2..];

        if let Some(dyn_name) = name.strip_prefix('$') {
            match dynamic(dyn_name) {
                Some(v) => out.push_str(&v),
                None => {
                    missing.push(name.to_string());
                    out.push_str(&rest[start..start + 2 + end + 2]);
                }
            }
        } else if let Some(var) = ctx.lookup(name) {
            if var.secret && ctx.mask_secrets {
                out.push_str("••••");
            } else {
                out.push_str(&var.value);
            }
        } else {
            if !missing.iter().any(|m| m == name) {
                missing.push(name.to_string());
            }
            out.push_str(&rest[start..start + 2 + end + 2]);
        }
        rest = tail;
    }
    out.push_str(rest);
    Resolved { text: out, missing }
}

fn dynamic(name: &str) -> Option<String> {
    match name {
        "uuid" | "randomUUID" => Some(uuid_v4()),
        "timestamp" => Some(now().as_secs().to_string()),
        "randomInt" => Some((next_rand() % 1000).to_string()),
        "isoTimestamp" => Some(iso8601(now().as_secs())),
        _ => None,
    }
}

fn now() -> std::time::Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

/// ponytail: xorshift over nanos + counter, not cryptographic. Swap for `getrandom`
/// when scripted auth signing needs unpredictable values.
fn next_rand() -> u64 {
    static C: AtomicU64 = AtomicU64::new(0x9E3779B97F4A7C15);
    let mut x = now().subsec_nanos() as u64 ^ C.fetch_add(0x9E3779B97F4A7C15, Ordering::Relaxed);
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    x
}

fn uuid_v4() -> String {
    let a = next_rand();
    let b = next_rand();
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&a.to_le_bytes());
    bytes[8..].copy_from_slice(&b.to_le_bytes());
    bytes[6] = (bytes[6] & 0x0f) | 0x40; // version 4
    bytes[8] = (bytes[8] & 0x3f) | 0x80; // variant rfc4122
    let h: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

/// Civil-from-days (Howard Hinnant) so we avoid a chrono dependency for one format.
fn iso8601(unix: u64) -> String {
    let days = (unix / 86_400) as i64;
    let secs = unix % 86_400;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn later_scope_wins_and_missing_is_reported() {
        let global = vars(&[("base_url", "http://global"), ("token", "g")]);
        let env = vars(&[("base_url", "https://api.test")]);
        let ctx = Ctx::new(vec![&global, &env]);
        let r = resolve("{{base_url}}/users?t={{token}}&x={{nope}}", &ctx);
        assert_eq!(r.text, "https://api.test/users?t=g&x={{nope}}");
        assert_eq!(r.missing, vec!["nope".to_string()]);
    }

    #[test]
    fn secrets_are_masked_only_on_request() {
        let mut scope = BTreeMap::new();
        scope.insert(
            "key".to_string(),
            Var {
                value: "s3cr3t".into(),
                secret: true,
            },
        );
        let mut ctx = Ctx::new(vec![&scope]);
        assert_eq!(resolve("{{key}}", &ctx).text, "s3cr3t");
        ctx.mask_secrets = true;
        assert_eq!(resolve("{{key}}", &ctx).text, "••••");
    }

    #[test]
    fn dynamic_vars_are_well_formed() {
        let ctx = Ctx::new(vec![]);
        let u = resolve("{{$uuid}}", &ctx).text;
        assert_eq!(u.len(), 36);
        assert_eq!(&u[14..15], "4");
        let ts = resolve("{{$isoTimestamp}}", &ctx).text;
        assert!(ts.ends_with('Z') && ts.len() == 20, "{ts}");
    }

    #[test]
    fn unclosed_brace_is_left_alone() {
        let ctx = Ctx::new(vec![]);
        assert_eq!(resolve("{{oops", &ctx).text, "{{oops");
    }
}
