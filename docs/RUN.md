# Cara menjalankan

## Satu perintah (UI + API dalam satu image)

    docker compose up --build       # buka http://localhost:8085

Image akhir 30 MB (alpine:3 + libgcc), UI statis + API + CLI `postmin` dalam satu image.
Naik dari 5.8 MB karena sandbox skrip memakai QuickJS (kode C) dan runtime-nya tidak bisa
`scratch` lagi: Rust yang di-link dinamis butuh loader musl dan `libgcc_s`.
CLI ada di dalam image, panggil dengan `--entrypoint /postmin`.

## Mode dev (hot reload)

Terminal 1, API:

    cd backend
    export PATH="/opt/homebrew/opt/rust/bin:$PATH"   # Rust dari Homebrew
    cargo run -p postmin-api                          # :8080

Terminal 2, UI:

    cd frontend
    npm install
    npm run dev -- --port 5180                        # :5180

Vite meneruskan `/api` ke `http://127.0.0.1:8085`. Kalau API dev kamu di :8080,
ubah target proxy di `frontend/vite.config.ts`.

Catatan: dev server bind ke `::1`, jadi pakai `http://localhost:5180`, bukan `127.0.0.1`.

Butuh Node `^20.19 || ^22.12 || >=24` (persyaratan `vite-plugin-svelte` 7). Node 23 ganjil
masih jalan tapi memunculkan peringatan EBADENGINE; CI dan Docker memakai Node 22.

## Test

    cd backend  && cargo test --workspace        # 56 test: core, script, csv, runner, YAML, guard, SPA, auth, DB, rate
    cd backend  && node tests/secrets.mjs        # 12 assert: secret tidak bocor
    cd backend  && node tests/sharing.mjs        # 31 assert: Fase 4 (undangan, link, export, import)
    cd backend  && node tests/runner.mjs         # 27 assert: Fase 5 (script, runner, version)
    cd backend  && node tests/script_mask.mjs    # 4 assert: secret tidak bocor ke browser lewat header
    cd backend  && node tests/import_json.mjs    # 21 assert: import JSON auto-detect + export json
    cd backend  && node tests/body_limit.mjs     # 6 assert: batas body 10 MB, 413 ber-JSON
    cd backend  && node tests/group_delete.mjs   # 20 assert: grouping OpenAPI, hapus, localhost/port
    cd backend  && node tests/body_type.mjs      # 9 assert: Content-Type dari tipe body; untuk container pakai ECHO_HOST=host.docker.internal BASE=http://127.0.0.1:8085
    cd frontend && npm run check                 # svelte-check, 0 error
    cd frontend && npm run build                 # build produksi
    cd frontend && node e2e/smoke.mjs            # E2E Fase 2
    cd frontend && node e2e/phase3.mjs           # E2E Fase 3 (auth, env, JSON tree, persistence)
    cd frontend && node e2e/phase4.mjs           # E2E Fase 4 (sharing, halaman publik)
    cd frontend && node e2e/phase5.mjs           # E2E Fase 5 (scripts, tests, runner, versi)
    cd frontend && node e2e/import_json.mjs      # E2E import JSON (paste + unggah file)
    cd frontend && node e2e/rename_request.mjs   # E2E ganti nama request (inline, simpan, tab)
    cd frontend && node e2e/multipart.mjs        # E2E body form-data (field, file, variabel, persist)
    cd frontend && node e2e/body_bulk_edit.mjs    # E2E bulk edit x-www-form-urlencoded
    cd frontend && node e2e/scope_inherit.mjs     # E2E warisan header/auth koleksi → folder → request
    cd frontend && node e2e/merge_collection.mjs  # E2E gabung koleksi (folder, header, auth, sumber utuh)
    cd frontend && node e2e/rename_collection.mjs # E2E ganti nama koleksi (dialog, simpan, persist)
    cd frontend && node e2e/sidebar_padding.mjs   # E2E panel kiri: baris terakhir tidak terpotong
    cd frontend && node e2e/folder_order.mjs      # E2E folder baru muncul di paling atas
    cd frontend && node e2e/multi_select.mjs      # E2E shift/ctrl+klik: pindah & hapus massal
    cd frontend && node e2e/delete.mjs           # E2E hapus request + koleksi
    cd frontend && node e2e/search.mjs           # E2E pencarian di koleksi
    cd frontend && node e2e/search_parents.mjs   # E2E hasil cari: header folder + aksi ⚙ + × ⇢ tetap ada
    cd frontend && node e2e/collection_delete.mjs # E2E hapus koleksi (dialog, a11y, kontras)
    cd frontend && node e2e/create_collection.mjs # E2E tombol Koleksi baru (dialog, simpan, nama duplikat)
    cd frontend && node e2e/folders_tree.mjs      # E2E tree JSON kiri, tutup semua tab, folder & pindah request
    cd frontend && node e2e/response_tabs.mjs     # E2E tab response: JSON default, Tree, Raw, Headers
    cd frontend && node e2e/response_resize.mjs   # E2E panel response bisa ditarik, klem, reset, persist
    cd frontend && node e2e/response_single.mjs   # E2E panel response satu jendela (JSON/Tree/Raw/Headers)
    cd frontend && node e2e/lan_invite.mjs        # E2E akses via IP LAN + link undangan workspace
    cd frontend && node e2e/var_autocomplete.mjs  # E2E autocomplete variabel {{...}}
    cd frontend && node e2e/api_fallback.mjs      # E2E /api tak dikenal -> 404 JSON
    cd frontend && bash e2e/all.sh               # semua suite sekaligus
    # UI di container:  BASE=http://127.0.0.1:8085 TARGET=http://host.docker.internal:8085 \
    #                   ECHO_HOST=host.docker.internal bash e2e/all.sh
    # (BASE = alamat yang dibuka browser, TARGET = alamat yang dipanggil dari dalam API,
    #  ECHO_HOST = alamat yang dipakai API untuk memanggil balik echo server suite multipart)

    cd frontend && npm audit                      # 0 vulnerabilities

E2E bisa diarahkan ke container: `BASE=http://127.0.0.1:8085 node e2e/smoke.mjs`.
Butuh `playwright` (dipakai dari /tmp/node_modules) dan Chrome lokal.
`tests/runner.mjs` butuh echo server: `python3 -c "..."` lihat `docs/PHASE5.md`, dan
API harus jalan dengan `POSTMIN_ALLOW_PRIVATE=1` bila targetnya localhost.

## CLI (`postmin`)

    cd backend && cargo build -p postmin-cli
    ./target/debug/postmin run collection.yaml --env env.yaml
    ./target/debug/postmin run collection.yaml --data data.csv --junit junit.xml --json report.json
    ./target/debug/postmin run collection.yaml --allow-private --quiet

Exit 0 semua lulus, 1 ada yang gagal, 2 salah pakai. `--var K=V` (boleh berulang) menimpa
environment. `--no-scripts` melewati skrip. `-` membaca koleksi dari stdin.

## Env

| Nama | Default | Arti |
| ---- | ------- | ---- |
| POSTMIN_ADDR | 0.0.0.0:8080 | alamat bind |
| POSTMIN_STATIC_DIR | (kosong) | direktori SPA; kosong = API saja |
| POSTMIN_DB | sqlite://postmin.db | URL database (SQLite untuk dev/single-user) |
| POSTMIN_ALLOW_PRIVATE | false | izinkan target loopback/privat (dev & local agent saja) |
| POSTMIN_ALLOW_LOOPBACK | true | izinkan localhost/127.0.0.1 tanpa membuka LAN |
| POSTMIN_ALLOW_HOSTS | host.docker.internal,host.containers.internal | nama host yang boleh resolve ke IP privat (hanya relevan bila ALLOW_PRIVATE=false) |
| POSTMIN_MAX_RESPONSE_BYTES | 52428800 | batas byte body yang di-stream |
| POSTMIN_MAX_BODY_BYTES | 10485760 | batas body request masuk (import/collection); 413 bila lewat |
| POSTMIN_TIMEOUT_MS | 30000 | timeout default |
| POSTMIN_MAX_TIMEOUT_MS | 120000 | timeout maksimum yang boleh diminta klien |
| RUST_LOG | info | filter tracing |

## Endpoint

| Method | Path | Keterangan |
| ------ | ---- | ---------- |
| GET | /api/health | liveness |
| GET | /api/openapi.json | spec OpenAPI 3 |
| POST | /api/proxy/send | kirim request lewat proxy, response di-stream |
| POST | /api/render | resolve `{{var}}` tanpa mengirim, selalu masked |
| POST | /api/auth/register · /login · /logout | session cookie HttpOnly, SameSite=Strict |
| GET | /api/auth/me | user aktif |
| GET/POST | /api/workspaces | daftar / buat workspace |
| GET/POST | /api/workspaces/{id}/collections | daftar / buat koleksi |
| GET/PUT | /api/collections/{id} | baca / tulis, optimistic version (409 saat konflik) |
| GET/POST | /api/workspaces/{id}/environments | environment per workspace |
| GET | /api/workspaces/{id}/history | 200 request terakhir |
| POST | /api/script/run | jalankan skrip test pada response di browser |
| POST | /api/collections/{id}/run | mulai collection run (202 + run_id) |
| GET | /api/runs/{run_id} | hasil run; 202 selama masih jalan, `?format=junit` untuk XML |
| GET/POST | /api/collections/{id}/versions | daftar snapshot / pulihkan versi |
| GET | /* | SPA (kalau POSTMIN_STATIC_DIR diisi) |

`POST /api/proxy/send`:

```json
{ "method":"GET", "url":"https://api.test/users",
  "headers":[["content-type","application/json"]],
  "body":"{\"name\":\"Budi\"}",
  "body_type":"json",
  "timeout_ms":30000, "follow_redirects":true, "verify_tls":true }
```

`body_type` (`none`/`json`/`raw`/`graphql`/`form_urlencoded`/`multipart`) hanya dipakai untuk menurunkan
Content-Type bila header itu tidak dikirim eksplisit; header manual selalu menang, dan `raw`
tidak menambah apa pun. Untuk form, kirim `"body_fields":{"user":"{{user}}","pass":"x"}` mentah:
server me-resolve `{{var}}` per field lalu meng-encode, sehingga nilai dari environment benar
sampai ke target (kalau di-encode di browser, placeholder jadi `%7B%7B...%7D%7D`).

Body target dikembalikan apa adanya (status + header diteruskan), metadata di
`x-postmin-meta`: `{"status":200,"size":257,"size_limit":52428800,"timings":{"resolve_ms":62,"ttfb_ms":1181}}`.

Error: `{"error":"blocked_target","message":"..."}` dengan 403 (guard), 400
`bad_method`/`bad_url`, 429 `rate_limited`, 502 `upstream_error`.
