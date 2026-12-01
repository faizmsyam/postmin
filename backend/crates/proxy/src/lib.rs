//! Outbound request execution with manual redirect following (each hop re-guarded)
//! and timing capture.

pub mod guard;
pub mod runner;

use guard::{check_url, GuardError};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, serde::Serialize)]
pub struct Timings {
    /// Our own pre-flight DNS lookup, in ms. 0 when the host is an IP literal.
    pub resolve_ms: u64,
    /// Request sent until response headers arrived.
    pub ttfb_ms: u64,
}

#[derive(Debug, Clone)]
pub struct Prepared {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    pub timeout: Duration,
    pub follow_redirects: bool,
    pub verify_tls: bool,
}

/// One outbound call. Logged by the API layer; never contains bodies or auth values.
#[derive(Debug, Clone, serde::Serialize)]
pub struct AuditEntry {
    pub method: String,
    pub host: String,
    pub status: u16,
    pub redirects: u8,
    pub elapsed_ms: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum SendError {
    #[error(transparent)]
    Guard(#[from] GuardError),
    #[error("invalid url: {0}")]
    Url(String),
    #[error("invalid method: {0}")]
    Method(String),
    #[error("invalid header name: {0}")]
    Header(String),
    #[error("request failed: {0}")]
    Transport(String),
    #[error("too many redirects")]
    TooManyRedirects,
}

pub struct Client {
    inner: reqwest::Client,
    /// Built lazily, only for requests that opt out of TLS verification.
    insecure: std::sync::OnceLock<reqwest::Client>,
    pub allow_private: bool,
    /// Permit loopback (`localhost`, 127.0.0.1) while private/LAN ranges stay blocked.
    pub allow_loopback: bool,
    /// Hostnames whose private address is acceptable, e.g. `host.docker.internal`.
    pub allow_hosts: std::sync::Arc<std::collections::BTreeSet<String>>,
}

impl Client {
    pub fn new(allow_private: bool) -> Result<Self, SendError> {
        Self::build(allow_private, allow_private, Default::default())
    }

    /// `allow_loopback` is separate from `allow_private`: a shared server may legitimately
    /// reach the user's own machine on localhost without opening every LAN address.
    pub fn with_loopback(allow_private: bool, allow_loopback: bool) -> Result<Self, SendError> {
        Self::build(allow_private, allow_loopback, Default::default())
    }

    /// Full control: plus an allowlist of hostnames whose private resolution is accepted.
    pub fn build(
        allow_private: bool,
        allow_loopback: bool,
        allow_hosts: std::collections::BTreeSet<String>,
    ) -> Result<Self, SendError> {
        Ok(Client {
            inner: build(
                allow_private,
                allow_loopback,
                std::sync::Arc::new(allow_hosts.clone()),
                true,
            )?,
            insecure: std::sync::OnceLock::new(),
            allow_private,
            allow_loopback,
            allow_hosts: std::sync::Arc::new(allow_hosts),
        })
    }

    fn pick(&self, verify_tls: bool) -> Result<&reqwest::Client, SendError> {
        if verify_tls {
            return Ok(&self.inner);
        }
        if !self.allow_private {
            // Insecure TLS is a local-agent/dev affordance; refuse it on a public server.
            return Err(SendError::Transport(
                "ssl verification cannot be disabled in server mode".into(),
            ));
        }
        if let Some(c) = self.insecure.get() {
            return Ok(c);
        }
        let built = build(
            self.allow_private,
            self.allow_loopback,
            self.allow_hosts.clone(),
            false,
        )?;
        Ok(self.insecure.get_or_init(|| built))
    }
}

fn build(
    allow_private: bool,
    allow_loopback: bool,
    allow_hosts: std::sync::Arc<std::collections::BTreeSet<String>>,
    verify_tls: bool,
) -> Result<reqwest::Client, SendError> {
    let mut b = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none()) // hops are followed by hand
        .connect_timeout(Duration::from_secs(10))
        .user_agent(concat!("postmin/", env!("CARGO_PKG_VERSION")))
        .dns_resolver(std::sync::Arc::new(guard::GuardedResolver {
            allow_private,
            allow_loopback,
            allow_hosts,
        }));
    if !verify_tls {
        b = b.danger_accept_invalid_certs(true);
    }
    b.build().map_err(|e| SendError::Transport(e.to_string()))
}

const MAX_REDIRECTS: u8 = 10;

/// Sends the request and hands back the final response **unread**, so callers stream it.
pub async fn send(
    client: &Client,
    p: &Prepared,
) -> Result<(reqwest::Response, Timings, Vec<AuditEntry>), SendError> {
    let http = client.pick(p.verify_tls)?;
    let started = Instant::now();
    let mut audit = Vec::new();

    let mut url = reqwest::Url::parse(&p.url).map_err(|e| SendError::Url(e.to_string()))?;
    let host = url.host_str().unwrap_or_default().to_string();
    let mut redirects = 0u8;
    let mut resolve_ms = 0u64;

    loop {
        let hop = Instant::now();
        check_url(
            &url,
            client.allow_private,
            client.allow_loopback,
            &client.allow_hosts,
        )?;
        resolve_ms += hop.elapsed().as_millis() as u64;

        let method = reqwest::Method::from_bytes(p.method.as_bytes())
            .map_err(|_| SendError::Method(p.method.clone()))?;
        let mut rb = http.request(method, url.clone()).timeout(p.timeout);
        for (k, v) in &p.headers {
            let name = reqwest::header::HeaderName::from_bytes(k.as_bytes())
                .map_err(|_| SendError::Header(k.clone()))?;
            let value = reqwest::header::HeaderValue::from_str(v)
                .map_err(|_| SendError::Header(k.clone()))?;
            rb = rb.header(name, value);
        }
        if let Some(body) = &p.body {
            rb = rb.body(body.clone());
        }

        let sent = Instant::now();
        let resp = rb.send().await.map_err(|e| {
            audit.push(AuditEntry {
                method: p.method.clone(),
                host: host.clone(),
                status: 0,
                redirects,
                elapsed_ms: started.elapsed().as_millis() as u64,
            });
            SendError::Transport(e.to_string())
        })?;
        let ttfb_ms = sent.elapsed().as_millis() as u64;

        let location = if p.follow_redirects && resp.status().is_redirection() {
            resp.headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
        } else {
            None
        };

        if let Some(loc) = location {
            if redirects >= MAX_REDIRECTS {
                return Err(SendError::TooManyRedirects);
            }
            url = url.join(&loc).map_err(|e| SendError::Url(e.to_string()))?;
            redirects += 1;
            continue;
        }

        audit.push(AuditEntry {
            method: p.method.clone(),
            host,
            status: resp.status().as_u16(),
            redirects,
            elapsed_ms: started.elapsed().as_millis() as u64,
        });
        return Ok((
            resp,
            Timings {
                resolve_ms,
                ttfb_ms,
            },
            audit,
        ));
    }
}
