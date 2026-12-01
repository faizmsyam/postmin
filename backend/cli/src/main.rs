//! `postmin run`: run a collection in CI, exit non-zero on failure.
//!
//! Usage:
//!   postmin run collection.yaml [options]
//!
//! Options:
//!   --env FILE             environment YAML (name + vars)
//!   --var KEY=VALUE        extra variable; repeatable, wins over --env
//!   --data FILE            CSV or JSON rows (data-driven run)
//!   --json FILE            write the full report as JSON
//!   --junit FILE           write JUnit XML (for CI test reporting)
//!   --timeout MS           per-request timeout (default 30000)
//!   --allow-private        permit loopback/private targets (local or CI-only runs)
//!   --no-insecure-tls      keep TLS verification on even with --allow-private
//!   --no-scripts           skip pre-request and test scripts
//!   --quiet                only print the summary line
//!
//! Exit codes: 0 all requests passed, 1 some request failed, 2 usage/config error.
//!
//! `-` reads the collection from stdin.

use postmin_core::{csv, Environment, Var};
use postmin_proxy::runner::{self, Options};
use postmin_proxy::Client;
use std::collections::BTreeMap;
use std::process::ExitCode;
use std::time::Duration;

struct Args {
    file: String,
    env: Option<String>,
    vars: Vec<(String, String)>,
    data: Option<String>,
    json: Option<String>,
    junit: Option<String>,
    timeout_ms: u64,
    allow_private: bool,
    verify_tls: bool,
    scripts: bool,
    quiet: bool,
}

fn usage(msg: &str) -> ExitCode {
    eprintln!("postmin: {msg}");
    eprintln!(
        "usage: postmin run <collection.yaml|-> [--env FILE] [--var K=V]... [--data FILE] \
[--json FILE] [--junit FILE] [--timeout MS] [--allow-private] [--no-insecure-tls] \
[--no-scripts] [--quiet]"
    );
    ExitCode::from(2)
}

fn parse_args() -> Result<Args, String> {
    let mut it = std::env::args().skip(1);
    let cmd = it.next().ok_or("perintah tidak ada")?;
    if cmd != "run" {
        return Err(format!("perintah tidak dikenal: {cmd}"));
    }
    let mut a = Args {
        file: String::new(),
        env: None,
        vars: Vec::new(),
        data: None,
        json: None,
        junit: None,
        timeout_ms: 30_000,
        allow_private: false,
        verify_tls: true,
        scripts: true,
        quiet: false,
    };
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().ok_or(format!("{name} butuh nilai"));
        match arg.as_str() {
            "--env" => a.env = Some(value("--env")?),
            "--data" => a.data = Some(value("--data")?),
            "--json" => a.json = Some(value("--json")?),
            "--junit" => a.junit = Some(value("--junit")?),
            "--timeout" => {
                a.timeout_ms = value("--timeout")?
                    .parse()
                    .map_err(|_| "--timeout harus angka (ms)".to_string())?
            }
            "--allow-private" => a.allow_private = true,
            "--no-insecure-tls" => a.verify_tls = false,
            "--no-scripts" => a.scripts = false,
            "--quiet" => a.quiet = true,
            "--var" => {
                let kv = value("--var")?;
                let (k, v) = kv
                    .split_once('=')
                    .ok_or_else(|| "--var harus KEY=VALUE".to_string())?;
                a.vars.push((k.to_string(), v.to_string()));
            }
            other if other.starts_with('-') && other != "-" => {
                return Err(format!("opsi tidak dikenal: {other}"))
            }
            file => {
                if !a.file.is_empty() {
                    return Err("hanya boleh satu file koleksi".into());
                }
                a.file = file.to_string();
            }
        }
    }
    if a.file.is_empty() {
        return Err("file koleksi wajib".into());
    }
    // TLS verification can only be turned off together with the private-network guard, so
    // a stray flag can never nurse an insecure run against the public internet.
    a.verify_tls = a.verify_tls || !a.allow_private;
    Ok(a)
}

fn read(path: &str) -> Result<String, String> {
    if path == "-" {
        use std::io::Read;
        let mut s = String::new();
        std::io::stdin()
            .read_to_string(&mut s)
            .map_err(|e| format!("stdin: {e}"))?;
        return Ok(s);
    }
    std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))
}

#[tokio::main]
async fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => return usage(&e),
    };

    let text = match read(&args.file) {
        Ok(t) => t,
        Err(e) => return usage(&e),
    };
    // One format for collections: our YAML (which is also valid JSON, since YAML is a
    // superset). Nothing else to guess.
    let collection = match postmin_core::yaml::collection_from_yaml(&text) {
        Ok(c) => c,
        Err(e) => return usage(&format!("koleksi tidak valid: {e}")),
    };

    let mut vars: BTreeMap<String, Var> = BTreeMap::new();
    if let Some(env_path) = &args.env {
        match read(env_path)
            .and_then(|t| postmin_core::yaml::environment_from_yaml(&t).map_err(|e| e.to_string()))
        {
            Ok(Environment { vars: v, .. }) => vars = v,
            Err(e) => return usage(&format!("environment tidak valid: {e}")),
        }
    }
    for (k, v) in &args.vars {
        // CLI --var wins; keep the secret flag if the env defined one.
        let secret = vars.get(k).map(|x| x.secret).unwrap_or(false);
        vars.insert(
            k.clone(),
            Var {
                value: v.clone(),
                secret,
            },
        );
    }

    let rows = match &args.data {
        None => Vec::new(),
        Some(path) => match read(path) {
            Ok(text)
                if text.trim_start().starts_with('[') || text.trim_start().starts_with('{') =>
            {
                match csv::json_to_rows(&text) {
                    Ok(r) => r,
                    Err(e) => return usage(&e),
                }
            }
            Ok(text) => match csv::parse(&text) {
                Ok(t) => csv::rows_to_vars(&t),
                Err(e) => return usage(&e),
            },
            Err(e) => return usage(&e),
        },
    };

    let client = match Client::new(args.allow_private) {
        Ok(c) => c,
        Err(e) => return usage(&format!("client: {e}")),
    };
    let opts = Options {
        timeout: Duration::from_millis(args.timeout_ms),
        scripts: args.scripts,
        verify_tls: args.verify_tls,
        ..Options::default()
    };

    let report = runner::run_collection(&client, &collection, &vars, &rows, &opts).await;

    if let Some(path) = &args.json {
        match std::fs::write(
            path,
            serde_json::to_string_pretty(&report).unwrap_or_default(),
        ) {
            Ok(_) => {}
            Err(e) => eprintln!("postmin: gagal tulis {path}: {e}"),
        }
    }
    if let Some(path) = &args.junit {
        if let Err(e) = std::fs::write(path, runner::to_junit(&report)) {
            eprintln!("postmin: gagal tulis {path}: {e}");
        }
    }

    if !args.quiet {
        for row in &report.rows {
            for r in &row.requests {
                let status = r
                    .status
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "ERR".into());
                let mark = if r.passed() { "ok  " } else { "FAIL" };
                let where_ = if r.path.is_empty() {
                    r.name.clone()
                } else {
                    format!("{}/{}", r.path.join("/"), r.name)
                };
                println!("{mark} row {} · {where_} · {status} · {} ms", row.row, r.ms);
                for t in &r.tests {
                    println!(
                        "       {} {}",
                        if t.passed { "✓" } else { "✗" },
                        if t.passed {
                            t.name.clone()
                        } else {
                            format!("{} — {}", t.name, t.error)
                        }
                    );
                }
            }
        }
        for line in runner::failures(&report) {
            eprintln!("{line}");
        }
    }
    println!(
        "{} · {} request · {} lulus · {} gagal · {} ms",
        report.collection, report.total, report.passed, report.failed, report.duration_ms
    );

    if report.ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
