//! Sandboxed JavaScript for pre-request / test scripts.
//!
//! QuickJS inside the process, one fresh runtime per run, memory cap and wall-clock
//! interrupt. No DOM, no `fetch`, no filesystem, no network: the only way out is the
//! handful of `__` host functions installed here, which touch nothing but the script's
//! own variable map and result list.

use crate::model::Var;
use rquickjs::{Context, Function, Object, Runtime, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

const PRELUDE: &str = include_str!("script_prelude.js");

pub const MEMORY_LIMIT: usize = 32 * 1024 * 1024;
pub const STACK_LIMIT: usize = 1024 * 1024;

#[derive(Debug, Clone, Default)]
pub struct Host {
    pub method: String,
    pub url: String,
    pub status: Option<u16>,
    pub headers: BTreeMap<String, String>,
    pub body: String,
    pub ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct TestResult {
    pub name: String,
    pub passed: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub error: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LogLine {
    pub level: String,
    pub message: String,
}

#[derive(Debug, Default, serde::Serialize)]
pub struct Outcome {
    /// Variables the script set. Values are plaintext: the caller decides on encryption.
    pub set: BTreeMap<String, String>,
    pub unset: Vec<String>,
    pub tests: Vec<TestResult>,
    pub logs: Vec<LogLine>,
    /// Script threw (syntax error, timeout, OOM, explicit throw).
    pub error: Option<String>,
}

impl Outcome {
    pub fn passed(&self) -> bool {
        self.error.is_none() && self.tests.iter().all(|t| t.passed)
    }

    /// Merge the script's writes over `vars`, keeping the secret flag of existing entries.
    pub fn apply_to(&self, vars: &mut BTreeMap<String, Var>) {
        for name in &self.unset {
            vars.remove(name);
        }
        for (name, value) in &self.set {
            let secret = vars.get(name).map(|v| v.secret).unwrap_or(false);
            vars.insert(
                name.clone(),
                Var {
                    value: value.clone(),
                    secret,
                },
            );
        }
    }
}

/// Runs `script` with a fresh runtime. Never panics: any engine failure comes back in
/// `Outcome::error`.
pub fn run(script: &str, host: &Host, vars: &BTreeMap<String, Var>, timeout: Duration) -> Outcome {
    let mut out = Outcome::default();
    if script.trim().is_empty() {
        return out;
    }
    let rt = match Runtime::new() {
        Ok(r) => r,
        Err(e) => {
            out.error = Some(format!("runtime: {e}"));
            return out;
        }
    };
    rt.set_memory_limit(MEMORY_LIMIT);
    rt.set_max_stack_size(STACK_LIMIT);
    let deadline = Instant::now() + timeout;
    rt.set_interrupt_handler(Some(Box::new(move || Instant::now() > deadline)));

    let ctx = match Context::full(&rt) {
        Ok(c) => c,
        Err(e) => {
            out.error = Some(format!("context: {e}"));
            return out;
        }
    };

    let set: Rc<RefCell<BTreeMap<String, String>>> = Rc::new(RefCell::new(BTreeMap::new()));
    let unset: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let tests: Rc<RefCell<Vec<TestResult>>> = Rc::new(RefCell::new(Vec::new()));
    let logs: Rc<RefCell<Vec<LogLine>>> = Rc::new(RefCell::new(Vec::new()));
    let initial: Rc<BTreeMap<String, Var>> = Rc::new(vars.clone());

    let result = ctx.with(|ctx| -> Result<(), String> {
        let globals = ctx.globals();

        let host_obj = Object::new(ctx.clone()).map_err(|e| e.to_string())?;
        host_obj.set("method", host.method.as_str()).ok();
        host_obj.set("url", host.url.as_str()).ok();
        host_obj.set("status", host.status).ok();
        host_obj.set("body", host.body.as_str()).ok();
        host_obj.set("ms", host.ms).ok();
        host_obj.set("has_response", host.status.is_some()).ok();
        let headers = Object::new(ctx.clone()).map_err(|e| e.to_string())?;
        for (k, v) in &host.headers {
            headers.set(k.as_str(), v.as_str()).ok();
        }
        host_obj.set("headers", headers).ok();
        globals.set("__ctx", host_obj).ok();

        {
            let cell = set.clone();
            let current = initial.clone();
            globals
                .set(
                    "__envGet",
                    Function::new(ctx.clone(), move |k: String| -> Option<String> {
                        // Script-set values shadow the starting environment.
                        if let Some(v) = cell.borrow().get(&k) {
                            return Some(v.clone());
                        }
                        current.get(&k).map(|v| v.value.clone())
                    })
                    .map_err(|e| e.to_string())?,
                )
                .ok();
        }
        {
            let cell = set.clone();
            let cleared = unset.clone();
            globals
                .set(
                    "__envSet",
                    Function::new(ctx.clone(), move |k: String, v: String| {
                        cleared.borrow_mut().retain(|n| n != &k);
                        cell.borrow_mut().insert(k, v);
                    })
                    .map_err(|e| e.to_string())?,
                )
                .ok();
        }
        {
            let cell = set.clone();
            let cleared = unset.clone();
            globals
                .set(
                    "__envUnset",
                    Function::new(ctx.clone(), move |k: String| {
                        cell.borrow_mut().remove(&k);
                        cleared.borrow_mut().push(k);
                    })
                    .map_err(|e| e.to_string())?,
                )
                .ok();
        }
        {
            let cell = tests.clone();
            globals
                .set(
                    "__test",
                    Function::new(
                        ctx.clone(),
                        move |name: String, passed: bool, error: String| {
                            let name = name.chars().take(200).collect::<String>();
                            cell.borrow_mut().push(TestResult {
                                name,
                                passed,
                                error: error.chars().take(400).collect(),
                            });
                        },
                    )
                    .map_err(|e| e.to_string())?,
                )
                .ok();
        }
        {
            let cell = logs.clone();
            globals
                .set(
                    "__log",
                    Function::new(ctx.clone(), move |level: String, message: String| {
                        let mut l = cell.borrow_mut();
                        if l.len() < 200 {
                            l.push(LogLine {
                                level,
                                message: message.chars().take(2000).collect(),
                            });
                        }
                    })
                    .map_err(|e| e.to_string())?,
                )
                .ok();
        }

        ctx.eval::<(), _>(PRELUDE)
            .map_err(|_| describe(&ctx, "prelude gagal dimuat"))?;
        ctx.eval::<(), _>(script)
            .map_err(|_| describe(&ctx, "script gagal dijalankan"))?;
        Ok(())
    });

    out.error = result.err();
    // The host closures still hold clones of these cells, so clone the contents instead
    // of unwrapping (which would silently yield empty results).
    out.set = set.borrow().clone();
    out.unset = unset.borrow().clone();
    out.tests = tests.borrow().clone();
    out.logs = logs.borrow().clone();
    out
}

/// Pull the thrown value out of the context and turn it into "{prefix}: message".
fn describe(ctx: &rquickjs::Ctx<'_>, prefix: &str) -> String {
    let v: Value = ctx.catch();
    let msg = v
        .as_object()
        .and_then(|o| o.get::<_, String>("message").ok())
        .or_else(|| v.as_string().map(|s| s.to_string().unwrap_or_default()))
        .unwrap_or_else(|| "exception".into());
    let msg = msg.chars().take(500).collect::<String>();
    format!("{prefix}: {msg}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(pairs: &[(&str, &str, bool)]) -> BTreeMap<String, Var> {
        pairs
            .iter()
            .map(|(k, v, s)| {
                (
                    k.to_string(),
                    Var {
                        value: v.to_string(),
                        secret: *s,
                    },
                )
            })
            .collect()
    }

    fn host() -> Host {
        Host {
            method: "GET".into(),
            url: "https://x.test/a".into(),
            status: Some(200),
            headers: BTreeMap::from([("content-type".to_string(), "application/json".to_string())]),
            body: r#"{"id":7,"name":"Budi"}"#.into(),
            ms: 12,
        }
    }

    #[test]
    fn tests_pass_and_fail_are_recorded() {
        let script = r#"
            pm.test('status 200', () => pm.expect(pm.response.status).toBe(200));
            pm.test('id is 7', () => pm.expect(pm.response.json().id).toBe(7));
            pm.test('deliberately wrong', () => pm.expect(1).toBe(2));
        "#;
        let out = run(script, &host(), &BTreeMap::new(), Duration::from_secs(2));
        assert_eq!(out.error, None);
        assert_eq!(out.tests.len(), 3);
        assert!(out.tests[0].passed && out.tests[1].passed);
        assert!(!out.tests[2].passed);
        assert!(!out.tests[2].error.is_empty());
        assert!(!out.passed());
    }

    #[test]
    fn env_writes_shadow_and_keep_secret_flag() {
        let initial = vars(&[("token", "old", true), ("base", "https://a", false)]);
        let script = r#"
            pm.environment.set('token', 'NEW-' + pm.environment.get('base').length);
            pm.environment.set('fresh', 'x');
            pm.variables.unset('base');
        "#;
        let out = run(script, &host(), &initial, Duration::from_secs(2));
        assert_eq!(out.error, None);
        let mut merged = initial.clone();
        out.apply_to(&mut merged);
        assert_eq!(merged["token"].value, "NEW-9");
        assert!(
            merged["token"].secret,
            "secret flag must survive a script write"
        );
        assert_eq!(merged["fresh"].value, "x");
        assert!(!merged.contains_key("base"));
    }

    #[test]
    fn thrown_error_is_reported_not_panicked() {
        let out = run(
            "throw new Error('boom')",
            &host(),
            &BTreeMap::new(),
            Duration::from_secs(2),
        );
        assert!(out.error.unwrap().contains("boom"));
        assert!(out.tests.is_empty());
    }

    #[test]
    fn infinite_loop_is_interrupted() {
        let started = Instant::now();
        let out = run(
            "while (true) {}",
            &host(),
            &BTreeMap::new(),
            Duration::from_millis(300),
        );
        assert!(out.error.is_some(), "loop must be interrupted");
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn no_network_or_filesystem_globals() {
        let out = run(
            "if (typeof fetch !== 'undefined' || typeof require !== 'undefined' || typeof XMLHttpRequest !== 'undefined') throw new Error('sandbox leak');",
            &host(),
            &BTreeMap::new(),
            Duration::from_secs(2),
        );
        assert_eq!(out.error, None);
    }

    #[test]
    fn console_is_captured_and_bounded() {
        let out = run(
            "console.log('halo', {a: 1}); console.error('x')",
            &host(),
            &BTreeMap::new(),
            Duration::from_secs(2),
        );
        assert_eq!(out.logs.len(), 2);
        assert_eq!(out.logs[0].message, "halo {\"a\":1}");
    }

    #[test]
    fn memory_hog_is_capped() {
        let out = run(
            "var s = 'x'; for (var i = 0; i < 40; i++) s = s + s;",
            &host(),
            &BTreeMap::new(),
            Duration::from_secs(3),
        );
        assert!(out.error.is_some(), "allocation past 32 MB must fail");
    }
}
