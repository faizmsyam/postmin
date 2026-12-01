Kamu adalah senior full-stack engineer. Bantu saya membangun aplikasi API client
berbasis WEB seperti Postman/Bruno bernama "WebAPI Client" (nama sementara) dengan prioritas:
1. Performa tinggi (halaman load < 1 detik, bundle awal < 300 KB gzip,
   UI tetap lancar dengan response 50 MB+)
2. Mudah di-share: collection bisa dibagikan lewat link, workspace tim, dan export file
3. Mudah di-deploy sendiri (self-host) dengan satu Docker image

## Tech Stack
Backend:
- Rust + Axum + tokio
- reqwest (rustls, HTTP/1.1 & HTTP/2, gzip/brotli) sebagai proxy pengirim request
- SQLx + PostgreSQL (SQLite untuk mode single-user/dev)
- WebSocket (axum) untuk realtime kolaborasi dan streaming response
- Auth: email+password (argon2) dan OAuth login (GitHub/Google), session cookie HttpOnly
Frontend:
- SvelteKit (atau SolidJS) + TypeScript + Tailwind
- CodeMirror 6 untuk editor body/script dan viewer response
- Virtual list/lazy rendering untuk JSON besar; parsing berat di Web Worker
- PWA + IndexedDB untuk cache offline (collection tetap bisa dibuka & diedit offline)
Monorepo:
  /backend   (Rust workspace: api, core, proxy)
  /frontend  (SvelteKit)
  /cli       (Rust, jalankan collection di CI/CD, output JUnit XML & JSON)
  docker-compose.yml, Dockerfile (multi-stage, image akhir < 50 MB)
Logika inti (variable resolver, runner, importer/exporter, assertion) berada di crate
`core` agar dipakai bersama oleh backend dan CLI.

## Arsitektur Pengiriman Request (PENTING)
Browser tidak bisa memanggil API sembarang karena CORS, jadi:
- Mode 1 (default): Frontend -> Backend proxy -> API target. Backend mengirim request,
  mengukur waktu (DNS/connect/TLS/TTFB/total), lalu meng-stream response ke frontend.
- Mode 2 (untuk localhost/jaringan privat): Browser Extension atau "Local Agent" kecil
  (binary Rust) yang dijalankan di komputer pengguna dan dipanggil frontend lewat
  localhost. Backend publik TIDAK boleh mengakses jaringan privat pengguna.
- Keamanan proxy (wajib): proteksi SSRF (blok IP privat/loopback/metadata cloud
  169.254.169.254 pada mode server, termasuk setelah redirect dan DNS rebinding),
  rate limit per user, batas ukuran request/response, timeout, dan log audit.

## Model Data & Sharing
Struktur: Workspace > Collection > Folder > Request, Environment, History.
- Workspace: personal atau tim, dengan role Owner / Editor / Viewer
- Share:
  a. Undang anggota via email
  b. Link publik read-only (opsional password & kedaluwarsa), tombol "Fork/Import ke workspace saya"
  c. Export/Import satu collection sebagai folder YAML (satu file per request, urutan key
     deterministik agar diff Git bersih) atau .zip; format Postman v2.1, Insomnia, OpenAPI 3,
     cURL, HAR
  d. Sinkronisasi dua arah dengan repo Git (GitHub/GitLab) lewat API: pull/push collection
     sebagai file YAML
- Secret (token, password, API key) disimpan terenkripsi (AES-GCM, key dari env server),
  TIDAK ikut ke export, link publik, atau Git. Variabel bertipe "secret" di-mask di UI
  dan diganti placeholder saat dibagikan.
- Version history per request dan collection (lihat perubahan, restore).
- Field `schema_version` di semua format untuk migrasi.

Contoh file request (YAML):
name: Create User
method: POST
url: "{{base_url}}/users"
headers: { Content-Type: application/json }
auth: { type: bearer, token: "{{token}}" }
body: { type: json, content: '{ "name": "Budi" }' }
pre_request_script: ""
tests: |
  expect(res.status).toBe(201)

## Fitur Wajib
Request:
- Method GET, POST, PUT, PATCH, DELETE, HEAD, OPTIONS
- Tab: Params, Headers, Auth, Body, Scripts, Tests, Settings
- Body: JSON, form-data (upload file), x-www-form-urlencoded, raw, binary, GraphQL
- Auth: Bearer, Basic, API Key, OAuth2 (auth code + client credentials), Digest, AWS Sig v4
- Timeout, follow redirect, SSL verify, proxy, cancel request berjalan
Response:
- Status, waktu terperinci, ukuran, header, cookie
- Pretty/Raw/Preview (HTML, gambar, PDF), JSON tree collapse + search, copy/save, copy sebagai cURL
- Streaming untuk response besar, tanpa membekukan tab browser
Organisasi:
- Sidebar tree dengan drag & drop, tab multi-request, history, pencarian global (Ctrl+K)
- Environment (global/collection/folder), sintaks {{var}} dengan autocomplete dan
  highlight variabel yang belum terdefinisi, variabel dinamis {{$uuid}} {{$timestamp}}
Scripting & Testing:
- Pre-request & post-response script berjalan di SANDBOX (Web Worker + QuickJS WASM,
  tanpa akses DOM/jaringan langsung), API: get/set variabel, baca response, assert,
  request chaining
- Collection Runner (data-driven CSV/JSON), laporan pass/fail, jadwal run (monitor) opsional
Kolaborasi:
- Presence (siapa yang sedang membuka request), edit realtime dengan CRDT (Yjs) atau
  last-write-wins + deteksi konflik, komentar pada request
- Generate dokumentasi API (halaman publik) dan code snippet (cURL, Python, JS fetch,
  Go, Rust, PHP, Java)
Fase akhir: WebSocket client, Server-Sent Events, gRPC-Web.

## Aturan Kualitas
- Keamanan: CSRF protection, CSP ketat, validasi input, tidak ada secret di log,
  rate limiting, dependency audit (cargo audit, npm audit)
- Performa: pagination/virtualisasi, indeks DB, response besar di-stream (tidak di-buffer
  penuh), kompresi, code splitting per route
- API backend: REST + OpenAPI spec otomatis (utoipa), error terstruktur (thiserror)
- Test: unit (core), integration (API + DB), E2E (Playwright) untuk alur utama
- Aksesibilitas dasar dan responsif; tema dark/light
- CI GitHub Actions: lint, test, build, publish Docker image

## Cara Kerja
Kerjakan bertahap, JANGAN lompat fase. Tiap fase harus bisa dijalankan
(docker compose up) dan saya konfirmasi dulu sebelum lanjut.

Fase 1: Setup monorepo + Docker, crate core (model data, variable resolver, serializer YAML),
        backend endpoint /proxy/send dengan proteksi SSRF, test.
Fase 2: Frontend dasar: sidebar tree, tab request, kirim request lewat proxy, tampilkan response.
Fase 3: Auth user, workspace, simpan collection ke database, environment, auth types,
        body types, history, JSON viewer efisien.
Fase 4: Sharing: undang anggota & role, link publik, export/import (YAML, zip, Postman,
        OpenAPI, cURL), secret terenkripsi.
Fase 5: Scripting sandbox, tests, collection runner, CLI, version history.  [selesai: docs/PHASE5.md]
Fase 6: Realtime kolaborasi, sync Git, dokumentasi publik, Local Agent/extension,
        PWA offline, polishing dan dokumentasi deploy.

Mulai dari Fase 1. Sebelum menulis kode, tampilkan:
(a) struktur folder proyek,
(b) skema database awal,
(c) definisi struct/type utama (Collection, Request, Environment),
(d) desain endpoint /proxy/send beserta mitigasi SSRF.
Tanyakan maksimal 3 hal jika ada keputusan desain yang ambigu.
