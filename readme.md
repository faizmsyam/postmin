# postmin

REST API client yang bisa di-host sendiri: kirim request HTTP, simpan koleksi,
jalankan test otomatis, dan bagikan koleksi ke tim. Alternatif ringan untuk
Postman/Bruno, dibungkus satu Docker image (~30 MB).

Isi repo ini adalah aplikasi yang sudah berjalan, bukan mockup. Semua fase di
`docs/PHASE1.md` sampai `docs/PHASE5.md` selesai dan punya test End-to-End.

## Fitur

**Request**

- Method GET, POST, PUT, PATCH, DELETE, HEAD, OPTIONS.
- Tab Params, Headers, Auth, Body, Scripts.
- Body: none, JSON, raw, GraphQL, `x-www-form-urlencoded` (dengan **Bulk edit**: tempel
  banyak field `key=value` sekaligus), dan `multipart/form-data` (field teks + unggah file).
  `{{var}}` di-resolve per field di semua tipe form.
- Auth: No Auth, Bearer, Basic, API Key (header atau query).
- Timeout, follow redirect, dan opsi verifikasi TLS.
- Multi-tab request, shortcut `Cmd/Ctrl+Enter` untuk kirim, `Cmd/Ctrl+S` untuk simpan.

**Response**

- Status, total waktu, TTFB, waktu DNS, ukuran body.
- Satu panel response: tab JSON (pretty), Tree (collapse/expand + filter), Raw, atau Headers,
  isinya berganti sesuai tab, tanpa kolom kedua.
- Copy dan save body.
- Panel response bisa ditarik ke atas/bawah (klik dua kali reset, panah atas/bawah dari
  keyboard); tingginya diingat antar sesi.
- Response besar di-stream dan dipotong di batas byte yang dikonfigurasi.

**Organisasi**

- Sidebar tree: workspace → collection → folder → request, dengan pencarian (`Cmd/Ctrl+K`) yang
  menampilkan header folder induk beserta aksinya, bukan hanya baris request.
  Klik dua kali pada folder atau request untuk mengganti namanya.
- Workspace personal atau tim (role owner/editor/viewer), dan tombol `＋` di sidebar untuk
  membuat koleksi kosong baru tanpa meninggalkan halaman.
- Header + auth bisa diset di koleksi dan di setiap folder, lalu diwarisi otomatis turun ke
  request di bawahnya. Tiap level bisa dimatikan, header warisan bisa di-uncheck satu per
  satu di request, dan auth request/folder punya opsi `Inherit`.
- Gabung koleksi: tombol `⇄` menambahkan folder dan request koleksi lain ke koleksi aktif,
  header digabung tanpa menimpa yang sudah ada, dan koleksi sumber tetap utuh.
- Ganti nama koleksi: klik judulnya di atas tree. Folder baru selalu muncul di paling atas
  daftarnya, jadi tidak perlu scroll untuk menemukannya.
- Pilih banyak request: `Shift+klik` menandai rentang, `Ctrl/Cmd+klik` menambah atau
  mencabut satu baris. Panel di bawah tree lalu menawarkan pindah ke folder atau hapus
  sekaligus.
- Environment dengan sintaks `{{var}}`, autocomplete, penanda variabel tak terdefinisi,
  dan variabel dinamis `{{$uuid}}`, `{{$timestamp}}`, `{{$isoTimestamp}}`, `{{$randomInt}}`.
- History request dan riwayat versi koleksi (lihat dan pulihkan).

**Scripting & testing**

- Pre-request dan post-response script berjalan di sandbox QuickJS
  (tanpa DOM, tanpa jaringan, batas 5 detik dan memori terbatas).
- API ala Postman: `pm.test`, `pm.expect`, `pm.environment.get/set/unset`,
  `pm.response.status/headers/body/json()`, `console.log`.
- Collection runner berbasis data CSV/JSON dengan laporan pass/fail dan export JUnit XML.
- CLI `postmin run` untuk CI/CD.

**Sharing**

- Undang anggota workspace, link publik read-only dengan password opsional dan masa
  berlaku wajib (1 jam sampai 1 tahun).
- Export: Postman v2.1, OpenAPI 3, cURL, YAML (satu file atau folder per request),
  JSON native.
- Import: Postman v2.1, Insomnia, OpenAPI 3, HAR, cURL, JSON dengan deteksi otomatis.
- Secret disimpan terenkripsi AES-GCM dan tidak ikut ke export atau link publik.

## Teknologi

| Bagian | Teknologi |
| --- | --- |
| Backend | Rust, axum 0.8, tokio, reqwest (rustls), tower-http |
| Database | SQLite lewat SQLx (`sqlx` + `migrations/`) |
| Sandbox skrip | QuickJS via `rquickjs` |
| Kriptografi | `aes-gcm` (secret at rest), `argon2` (password hash) |
| Frontend | SvelteKit 3 + Svelte 5 (runes), TypeScript, Tailwind CSS 4, Vite 8 |
| Font | Inter + JetBrains Mono, di-host sendiri di `frontend/static/fonts/` |
| Proxy keamanan | Guard SSRF berlapis: klasifikasi IP, resolver ter-guard, cek per redirect hop |
| Container | Multi-stage Docker, runtime Alpine, image ~30 MB |
| CI | GitHub Actions: fmt, clippy, test, build, publish image |

Struktur repo:

```
backend/            Rust workspace
  crates/core/      model data, resolver variabel, sandbox skrip, CSV, YAML, share
  crates/proxy/     client reqwest + guard SSRF + runner collection
  crates/api/       HTTP API axum + migrasi SQLite
  cli/              binary `postmin` untuk menjalankan koleksi
  tests/            test integrasi (node)
frontend/           SvelteKit SPA
  src/routes/       halaman utama + halaman link publik (/p/{token})
  src/lib/          state, api client, komponen
  e2e/              test Playwright
docs/               catatan per fase + RUN.md
docker-compose.yml  jalankan semuanya dengan satu perintah
```

## Instalasi

Repo: <https://github.com/misbachulmunir/postmin> (privat untuk sementara, jadi butuh akses
dari pemilik repo).

### 1. Docker (cara tercepat)

Butuh Docker + Docker Compose.

```bash
git clone https://github.com/misbachulmunir/postmin.git postmin
cd postmin
docker compose up --build
```

Repo masih privat: clone akan meminta kredensial GitHub. Pakai SSH bila sudah punya key
di akun itu, atau personal access token (scope `repo`) sebagai password HTTPS:

```bash
git clone git@github.com:misbachulmunir/postmin.git postmin
# atau
git clone https://USERNAME:TOKEN@github.com/misbachulmunir/postmin.git postmin
```

Sudah punya salinan repo (mis. hasil unduhan ZIP)? Cukup masuk ke foldernya, isi
`docker-compose.yml` tidak bergantung pada `.git`:

```bash
cd postmin && docker compose up --build
```

Buka **http://localhost:8085**, lalu daftar akun. Data tersimpan di volume
`postmin-data` (SQLite + key enkripsi secret).

Port host sengaja 8085, bukan 8080: banyak API dev memakai 8080. Di dalam
container aplikasi listen di 8090.

Berhenti: `docker compose down`. Hapus data juga: `docker compose down -v`.

Update ke versi terbaru: `git pull` lalu `docker compose up --build -d`. Volume
`postmin-data` tidak disentuh, jadi akun, koleksi, dan secret tetap ada.

### 2. Kolaborasi kantor (akses lewat IP di jaringan lokal)

Default-nya aplikasi hanya bind ke `localhost`. Untuk kerja bareng di kantor, buka ke
jaringan dan bagikan alamat IP mesin yang menjalankan container.

**Docker** (port sudah dipublikasikan ke `0.0.0.0`, jadi cukup cari IP-nya):

```bash
# macOS
ipconfig getifaddr en0
# Linux
hostname -I | awk '{print $1}'
```

Rekan di jaringan yang sama membuka `http://<IP-mesin>:8085`, lalu daftar akun sendiri.

**Dev mode / binary langsung**: `POSTMIN_ADDR` wajib `0.0.0.0`, bukan `127.0.0.1`:

```bash
POSTMIN_ADDR=0.0.0.0:8080 POSTMIN_ALLOW_PRIVATE=true cargo run -p postmin-api
```

**Mengundang rekan ke workspace**: buka **Bagikan → Undang**, isi email rekan, pilih role
(`viewer` baca saja, `editor` bisa mengubah). Token undangan tampil sekali; kirim link
`http://<IP-mesin>:8085/invite/<token>` lewat chat. Rekan membuka link, daftar/masuk dengan
email yang sama, dan undangan diterima otomatis. Token kedaluwarsa setelah 7 hari.

Catatan yang perlu diketahui sebelum membuka ke jaringan:

- **Akses lewat IP bukan secure context**, jadi HTTP saja. Jangan pakai untuk jaringan yang
  tidak kamu percaya; kalau perlu HTTPS, taruh reverse proxy (Caddy/nginx) di depannya.
- `POSTMIN_ALLOW_PRIVATE=true` (default di `docker-compose.yml`) mematikan guard SSRF, jadi
  proxy request bisa memanggil perangkat lain di LAN. Matikan bila mesin ini dipakai bersama
  orang yang tidak kamu percaya.
- Siapa pun yang bisa membuka halaman bisa mendaftar akun. Untuk membatasi, jangan ekspos
  port ke internet dan pakai firewall agar hanya subnet kantor yang boleh masuk.
- Data (SQLite + key enkripsi) ada di volume `postmin-data`; backup volume itu, bukan cuma
  file `.db`.

### 3. Mode dev (hot reload)

Butuh Rust (stable), Node `^20.19 || ^22.12 || >=24`, dan `g++`/`make` karena
QuickJS dikompilasi dari source.

Terminal 1, API:

```bash
cd backend
cargo run -p postmin-api          # http://127.0.0.1:8080
```

Terminal 2, UI:

```bash
cd frontend
npm install
npm run dev -- --port 5180        # http://localhost:5180
```

Vite meneruskan `/api` ke `http://127.0.0.1:8085`. Kalau API dev-mu di 8080,
ubah target proxy di `frontend/vite.config.ts`.

> Dev server bind ke `::1`: pakai `http://localhost:5180`, bukan `127.0.0.1`.

### 4. CLI

```bash
cd backend
cargo build -p postmin-cli

./target/debug/postmin run collection.yaml --env env.yaml
./target/debug/postmin run collection.yaml --data data.csv \
    --junit junit.xml --json report.json
```

Opsi lain: `--var K=V` (boleh berulang), `--timeout MS`, `--allow-private`,
`--no-scripts`, `--quiet`, dan `-` untuk membaca koleksi dari stdin.

Exit code: `0` semua lulus, `1` ada yang gagal, `2` salah pakai.

## Konfigurasi

Semua lewat environment variable, tidak ada file config. `.env.example` adalah
daftar nama variabel untuk disalin ke `docker-compose.yml`, shell, atau CI;
aplikasi tidak membaca file `.env` sendiri.

| Variabel | Default | Arti |
| --- | --- | --- |
| `POSTMIN_ADDR` | `0.0.0.0:8080` | alamat bind |
| `POSTMIN_STATIC_DIR` | (kosong) | direktori SPA; kosong = API saja |
| `POSTMIN_DB` | `sqlite://postmin.db` | URL database |
| `POSTMIN_SECRET_KEY` | (kosong) | key enkripsi secret, base64 32 byte |
| `POSTMIN_SECRET_KEY_FILE` | `<db>.key` | lokasi file key enkripsi secret |
| `POSTMIN_ALLOW_PRIVATE` | `false` | izinkan target privat/LAN (dev & jaringan lokal) |
| `POSTMIN_ALLOW_LOOPBACK` | `true` | izinkan localhost tanpa membuka LAN |
| `POSTMIN_ALLOW_HOSTS` | `host.docker.internal,host.containers.internal` | nama host yang boleh resolve ke IP privat |
| `POSTMIN_MAX_RESPONSE_BYTES` | `52428800` | batas byte body yang di-stream |
| `POSTMIN_MAX_BODY_BYTES` | `10485760` | batas body request masuk |
| `POSTMIN_TIMEOUT_MS` | `30000` | timeout default |
| `POSTMIN_MAX_TIMEOUT_MS` | `120000` | timeout maksimum yang boleh diminta klien |
| `RUST_LOG` | `info` | filter tracing |

Urutan pemilihan key enkripsi: `POSTMIN_SECRET_KEY` → `POSTMIN_SECRET_KEY_FILE` →
`<db>.key` (dibuat otomatis, mode 0600). **Kehilangan key berarti kehilangan semua
secret**, bukan kehilangan aplikasi: backup key terpisah dari database.

**Catatan keamanan.** Proxy ini mengirim request dari sisi server, jadi guard SSRF
memblokir loopback, IP privat, link-local/metadata cloud, dan memeriksa ulang setiap
redirect. `POSTMIN_ALLOW_PRIVATE=true` mematikan proteksi itu: hanya pakai untuk
pemakaian lokal, jangan diekspos ke internet. Detail lengkap di `docs/RUN.md`.

## Test

```bash
cd backend  && cargo test --workspace     # unit + integrasi Rust
cd backend  && node tests/body_type.mjs   # Content-Type dari tipe body
cd frontend && npm run check              # svelte-check
cd frontend && npm run build              # build produksi
cd frontend && bash e2e/all.sh            # semua suite Playwright
```

`e2e/all.sh` butuh API yang hidup. Untuk UI di container:

```bash
cd frontend
BASE=http://127.0.0.1:8085 TARGET=http://host.docker.internal:8085 bash e2e/all.sh
```

`BASE` adalah alamat yang dibuka browser, `TARGET` alamat yang dipanggil dari dalam API.

## Dokumentasi

- `docs/RUN.md` untuk cara jalan, daftar env, endpoint, dan contoh payload.
- `docs/PHASE1.md` sampai `docs/PHASE5.md` untuk catatan implementasi per fase:
  skema database, desain guard SSRF, sandbox skrip, dan bukti test.
- `GET /api/openapi.json` menyajikan spec OpenAPI 3 dari server yang berjalan.

## Lisensi

MIT, sesuai `backend/Cargo.toml`.
