# Fase 1: core + proxy

Status: selesai, bisa dijalankan, 15 test lulus.

    cd backend
    cargo run -p postmin-api          # http://127.0.0.1:8080
    cargo test --workspace

## (a) Struktur folder

    postmin/
    ├── readme.md                 spec proyek
    ├── docker-compose.yml
    ├── docs/PHASE1.md            dokumen ini
    └── backend/
        ├── Cargo.toml            workspace: profile release opt-level=z + lto + strip
        ├── Cargo.lock
        ├── Dockerfile            multi-stage (rust:1-slim -> debian:bookworm-slim, non-root)
        └── crates/
            ├── core/             postmin-core  (dipakai backend + CLI nanti)
            │   └── src/{model,resolver,yaml}.rs
            ├── proxy/            postmin-proxy (reqwest + guard SSRF)
            │   └── src/{lib,guard}.rs
            └── api/              postmin-api   (axum)
                └── src/{main,lib,send,rate}.rs

`frontend/` dan `cli/` menyusul di fase 2 dan 5.

## (b) Skema database awal

Belum ada DB di fase 1 (semua state di memori). Skema target untuk fase 3:

```sql
CREATE TABLE users (
  id            BIGSERIAL PRIMARY KEY,
  email         CITEXT UNIQUE NOT NULL,
  password_hash TEXT,                       -- argon2id; NULL untuk user OAuth-only
  created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE oauth_accounts (
  provider    TEXT NOT NULL,                -- github | google
  subject     TEXT NOT NULL,
  user_id     BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  PRIMARY KEY (provider, subject)
);

CREATE TABLE workspaces (
  id         BIGSERIAL PRIMARY KEY,
  name       TEXT NOT NULL,
  personal   BOOLEAN NOT NULL DEFAULT false,
  owner_id   BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE workspace_members (
  workspace_id BIGINT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  user_id      BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  role         TEXT NOT NULL CHECK (role IN ('owner','editor','viewer')),
  PRIMARY KEY (workspace_id, user_id)
);

-- Collection disimpan sebagai dokumen YAML utuh (schema_version di dalamnya) agar
-- satu sumber kebenaran untuk export/Git sync; query per-request dilayani tabel anak.
CREATE TABLE collections (
  id               BIGSERIAL PRIMARY KEY,
  workspace_id     BIGINT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  name             TEXT NOT NULL,
  schema_version   INT NOT NULL DEFAULT 1,
  doc              JSONB NOT NULL DEFAULT '{}'::jsonb,
  version          BIGINT NOT NULL DEFAULT 1,   -- optimistic locking
  updated_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (workspace_id, name)
);
CREATE INDEX ON collections (workspace_id);

CREATE TABLE collection_versions (
  id            BIGSERIAL PRIMARY KEY,
  collection_id BIGINT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
  version       BIGINT NOT NULL,
  doc           JSONB NOT NULL,
  author_id     BIGINT REFERENCES users(id),
  created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (collection_id, version)
);

CREATE TABLE environments (
  id            BIGSERIAL PRIMARY KEY,
  workspace_id  BIGINT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  name          TEXT NOT NULL,
  -- nilai non-secret plaintext; secret disimpan di table secret_vars
  vars          JSONB NOT NULL DEFAULT '{}'::jsonb,
  UNIQUE (workspace_id, name)
);

-- Secret terenkripsi AES-GCM; key dari env server, nonce disimpan di samping ciphertext.
CREATE TABLE secret_vars (
  environment_id BIGINT NOT NULL REFERENCES environments(id) ON DELETE CASCADE,
  key            TEXT NOT NULL,
  nonce          BYTEA NOT NULL,
  ciphertext     BYTEA NOT NULL,
  PRIMARY KEY (environment_id, key)
);

CREATE TABLE public_links (
  id            BIGSERIAL PRIMARY KEY,
  collection_id BIGINT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
  token         TEXT UNIQUE NOT NULL,       -- 128-bit acak, bukan id sekuensial
  password_hash TEXT,
  expires_at    TIMESTAMPTZ,
  created_by    BIGINT REFERENCES users(id),
  created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE history (
  id            BIGSERIAL PRIMARY KEY,
  workspace_id  BIGINT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  user_id       BIGINT REFERENCES users(id),
  method        TEXT NOT NULL,
  url           TEXT NOT NULL,             -- sudah di-resolve, secret di-mask
  status        INT,
  duration_ms   INT,
  size_bytes    BIGINT,
  created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX ON history (workspace_id, created_at DESC);
```

## (c) Struct utama

Ada di `backend/crates/core/src/model.rs`:

```rust
pub struct Collection { schema_version: u32, name: String, vars: BTreeMap<String, Var>,
                        folders: Vec<Folder>, requests: Vec<Request> }
pub struct Folder     { name: String, vars: BTreeMap<String, Var>,
                        folders: Vec<Folder>, requests: Vec<Request> }
pub struct Request    { name, method, url, headers: BTreeMap<String,String>,
                        auth: Option<Auth>, body: Option<Body>,
                        pre_request_script: String, tests: String }
pub enum   Auth       { None, Bearer{token}, Basic{username,password},
                        ApiKey{name,value,location} }
pub enum   Body       { None, Json{content}, Raw{content},
                        Graphql{query,variables}, FormUrlencoded{fields} }
pub struct Var        { value: String, secret: bool }
pub struct Environment{ schema_version: u32, name: String, vars: BTreeMap<String, Var> }
```

Semua map memakai `BTreeMap`: urutan key deterministik supaya diff Git bersih.
`Var.secret` membuat nilai di-mask (`••••`) saat `Ctx.mask_secrets = true` dan tidak ikut export.

Resolver: `core::resolve(input, &Ctx)` mengembalikan `{ text, missing }`. Scope disusun
global -> environment -> collection -> folder; scope terakhir menang. Variabel dinamis:
`{{$uuid}}`, `{{$timestamp}}`, `{{$randomInt}}`, `{{$isoTimestamp}}`.

## (d) Endpoint `POST /api/proxy/send`

```
POST /api/proxy/send
{ "method":"GET", "url":"https://api.test/users",
  "headers":[["content-type","application/json"]],
  "body":"{\"name\":\"Budi\"}",        // opsional, sudah di-resolve klien
  "timeout_ms":30000, "follow_redirects":true, "verify_tls":true }
```

Respons: body target di-stream apa adanya (status + header diteruskan), metadata di header:

```
x-postmin-meta: {"status":200,"size":257,"size_limit":52428800,
                 "timings":{"resolve_ms":62,"ttfb_ms":1181}}
```

Error terstruktur `{"error":"blocked_target","message":"..."}`:
403 `blocked_target` (guard), 400 `bad_method`/`bad_url`, 429 `rate_limited`,
502 `upstream_error`.

### Mitigasi SSRF (berlapis)

1. **Skema & port**: hanya http/https, port dibatasi 80/443/8080/8443 di mode server.
2. **Klasifikasi IP** sebelum koneksi: loopback, RFC1918, link-local (termasuk
   169.254.169.254), CGNAT 100.64/10, `0.0.0.0/8`, 198.18/15, 240/4, `::1`, `fc00::/7`,
   `fe80::/10`, dan IPv4-mapped IPv6 yang menunjuk ke blok tersebut.
3. **Resolver yang di-guard**: `GuardedResolver` dipasang di reqwest, sehingga setiap
   koneksi (termasuk yang dibuka lazy oleh hyper dan hasil DNS kedua) difilter. Ini menutup
   celah DNS rebinding yang tidak tertolong oleh pre-flight check saja.
4. **Redirect manual per hop**: policy redirect dimatikan, Location di-join dan divalidasi
   ulang (skema, port, IP) sebelum hop berikutnya. Maksimum 10 hop.
5. **Batas ukuran**: body di-stream lewat `scan` dengan anggaran byte berjalan,
   `Content-Length` dari target tidak dipercaya. Lewat batas -> stream berhenti.
6. **Timeout**: klien per-request, di-clamp ke `POSTMIN_MAX_TIMEOUT_MS`.
7. **Mode server vs lokal**: `POSTMIN_ALLOW_PRIVATE=true` hanya untuk dev/local agent;
   di mode server `verify_tls=false` ditolak.
8. **Rate limit**: token bucket per IP (burst 60, refill 30/detik), ganti Redis saat scale.
9. **Audit log**: method, host, status, jumlah redirect, durasi. Tanpa body, tanpa header auth.

Diverifikasi dengan curl: metadata 169.254.169.254 -> 403, `127.0.0.1:8080` -> 403,
redirect ke `127.0.0.1` -> 403, redirect ke `example.com:6379` -> 403, 100 request paralel
-> 66 lolos / 34 kena 429.

## Docker

    docker compose up --build      # API di http://localhost:8085

Image `postmin-api:dev` = 5.3 MB: build musl statis di `rust:1-alpine`, runtime `scratch`
plus `ca-certificates.crt`. Container jalan sebagai uid 10001, root filesystem read-only,
`cap_drop: ALL`, `no-new-privileges`. Diverifikasi: health 200, SSRF 169.254.169.254 -> 403,
GET https://httpbin.org -> 200 lewat container.

## Yang belum ada di fase 1 (sengaja)

- DB, auth, workspace, sharing (fase 3-4).
- Timing per fase DNS/connect/TLS: reqwest hanya mengekspos TTFB dan total. Untuk
  breakdown lengkap perlu `hyper` + connector kustom; ditunda sampai ada yang butuh.
- `form-data` dengan upload file butuh multipart streaming; menyusul bersama UI body editor.
- Cache layer build Docker: `COPY crates` sebelum `cargo build` berarti setiap perubahan
  kode mengulang kompilasi penuh (sekitar 3 menit). Tambah `cargo-chef` saat waktu build
  mulai mengganggu (fase 2, saat CI jalan tiap commit).
